//! The HTTP side: Streamable HTTP on the loopback interface, behind the
//! bearer token.

use std::convert::Infallible;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use http::{HeaderMap, Request, Response, StatusCode, header};
use http_body_util::{BodyExt as _, Full, combinators::BoxBody};
use hyper::body::{Bytes, Incoming};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use super::tools::Tools;
use super::{Registry, Token};

/// The MCP endpoint.
pub(super) const PATH: &str = "/mcp";

type Service = StreamableHttpService<Tools, NeverSessionManager>;

/// A running server. Dropping it stops it and frees the port.
pub(super) struct Server {
    /// The port it listens on: the one asked for, or the system's pick for 0.
    pub(super) port: u16,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    /// Takes the port at once, so the caller learns here when it is in use.
    pub(super) fn start(port: u16, token: Token, accounts: Registry) -> std::io::Result<Self> {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let listener = {
            let _context = runtime.enter();
            TcpListener::from_std(listener)?
        };
        let port = listener.local_addr()?.port();
        let (stop, stopped) = oneshot::channel();
        let thread = std::thread::Builder::new()
            .name("zapfast-mcp".into())
            .spawn(move || {
                runtime.block_on(async move {
                    tokio::select! {
                        _ = stopped => {}
                        () = serve(listener, port, token, accounts) => {}
                    }
                });
                runtime.shutdown_background();
            })?;
        Ok(Self {
            port,
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        // Nothing on that runtime blocks, so the wait is for one wake-up.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The MCP service. Without sessions every request stands alone, and a web
/// page's requests are refused by their `Origin` (DNS rebinding).
fn service(port: u16, accounts: Registry) -> Service {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_origins([
            format!("http://127.0.0.1:{port}"),
            format!("http://localhost:{port}"),
        ])
        .enforce_origin_validation();
    let tools = Tools::new(accounts);
    StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    )
}

async fn serve(listener: TcpListener, port: u16, token: Token, accounts: Registry) {
    let service = Arc::new(service(port, accounts));
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                log::warn!("the MCP server could not accept a connection: {error}");
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        let (service, token) = (service.clone(), token.clone());
        tokio::spawn(async move {
            let answer = hyper::service::service_fn(move |request: Request<Incoming>| {
                let (service, token) = (service.clone(), token.clone());
                async move { Ok::<_, Infallible>(respond(&service, &token, request).await) }
            });
            // A client that hangs up mid-answer is its own business.
            let _ = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .serve_connection(TokioIo::new(stream), answer)
                .await;
        });
    }
}

async fn respond(
    service: &Service,
    token: &Token,
    request: Request<Incoming>,
) -> Response<BoxBody<Bytes, Infallible>> {
    let authorized = bearer(request.headers()).is_some_and(|given| token.matches(given));
    if !authorized {
        let mut response = refusal(StatusCode::UNAUTHORIZED, "Unauthorized");
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            header::HeaderValue::from_static("Bearer"),
        );
        return response;
    }
    if request.uri().path() != PATH {
        return refusal(StatusCode::NOT_FOUND, "Not Found");
    }
    service.handle(request).await
}

/// The token in the `Authorization` header.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

fn refusal(status: StatusCode, text: &'static str) -> Response<BoxBody<Bytes, Infallible>> {
    let mut response = Response::new(Full::new(Bytes::from_static(text.as_bytes())).boxed());
    *response.status_mut() = status;
    response
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpStream;

    use serde_json::{Value, json};
    use tokio::sync::mpsc;

    use super::*;
    use crate::backend::Command;
    use crate::mcp::protocol::{Identity, Request as WorkerRequest};
    use crate::mcp::{Entry, tools};

    const TOKEN: &str = "fixture-token";

    /// A server on a free port, with one account whose worker knows only who
    /// it is.
    fn start() -> Server {
        let (commands, mut inbox) = mpsc::unbounded_channel();
        std::thread::spawn(move || {
            while let Some(command) = inbox.blocking_recv() {
                if let Command::Mcp(WorkerRequest::Identity(reply)) = command {
                    let _ = reply.send(Ok(Identity {
                        name: Some("Jordan Park".into()),
                        connected: false,
                    }));
                }
            }
        });
        let accounts = Registry::default();
        accounts.0.write().unwrap().push(Entry {
            id: "1".into(),
            commands,
        });
        let token = Token::default();
        token.update(TOKEN);
        Server::start(0, token, accounts).unwrap()
    }

    /// Posts `body` and returns the status and the body of the answer.
    fn post(server: &Server, path: &str, headers: &[(&str, &str)], body: &Value) -> (u16, String) {
        let body = body.to_string();
        let mut request = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n",
            server.port,
            body.len()
        );
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        stream
            .write_all(format!("{request}\r\n{body}").as_bytes())
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, body.to_owned())
    }

    fn result(answer: (u16, String)) -> Value {
        assert_eq!(answer.0, 200, "{}", answer.1);
        let mut answer: Value = serde_json::from_str(&answer.1).unwrap();
        answer["result"].take()
    }

    fn tool_names(result: &Value) -> Vec<&str> {
        let tools = result["tools"].as_array().unwrap();
        let mut names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        names
    }

    fn listed() -> Vec<&'static str> {
        let mut names = tools::SUMMARIES.map(|(name, _)| name).to_vec();
        names.sort_unstable();
        names
    }

    fn initialize() -> Value {
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "fixture", "version": "1" },
            }
        })
    }

    #[test]
    fn mcp_requests_need_the_token() {
        let server = start();
        for headers in [
            vec![],
            vec![("Authorization", "Bearer wrong-token")],
            vec![("Authorization", "Bearer ")],
            vec![("Authorization", "Basic fixture-token")],
        ] {
            let (status, body) = post(&server, PATH, &headers, &initialize());
            assert_eq!(status, 401, "{headers:?}");
            assert!(!body.contains("result"));
        }
    }

    #[test]
    fn mcp_refuses_web_pages_and_other_paths() {
        let server = start();
        let authorized = ("Authorization", "Bearer fixture-token");
        let page = [authorized, ("Origin", "https://attacker.example")];
        assert_eq!(post(&server, PATH, &page, &initialize()).0, 403);
        assert_eq!(post(&server, "/", &[authorized], &initialize()).0, 404);
        let own = format!("http://127.0.0.1:{}", server.port);
        let local = [authorized, ("Origin", own.as_str())];
        assert_eq!(post(&server, PATH, &local, &initialize()).0, 200);
    }

    /// Clients from before the 2026-07-28 revision open with `initialize`.
    #[test]
    fn mcp_serves_clients_that_initialize() {
        let server = start();
        let authorized = ("Authorization", "Bearer fixture-token");
        let hello = result(post(&server, PATH, &[authorized], &initialize()));
        assert_eq!(hello["protocolVersion"], "2025-11-25");
        assert_eq!(hello["serverInfo"]["name"], "zapfast");

        let headers = [authorized, ("MCP-Protocol-Version", "2025-11-25")];
        let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        let tools = result(post(&server, PATH, &headers, &list));
        assert_eq!(tool_names(&tools), listed());
        for tool in tools["tools"].as_array().unwrap() {
            let reads = [
                "list_accounts",
                "list_chats",
                "read_messages",
                "search_messages",
                "get_chat",
                "list_labels",
            ]
            .iter()
            .any(|name| tool["name"] == *name);
            assert_eq!(tool["annotations"]["readOnlyHint"], reads);
            assert_eq!(tool["outputSchema"]["type"], "object");
        }
    }

    /// The 2026-07-28 revision has no handshake: each request says it all.
    #[test]
    fn mcp_serves_the_latest_revision_without_a_handshake() {
        let server = start();
        let meta = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "fixture", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        let headers = |method| {
            vec![
                ("Authorization", "Bearer fixture-token"),
                ("MCP-Protocol-Version", "2026-07-28"),
                ("Mcp-Method", method),
            ]
        };
        let discover = json!({
            "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": { "_meta": meta }
        });
        let found = result(post(&server, PATH, &headers("server/discover"), &discover));
        let versions = found["supportedVersions"].as_array().unwrap();
        assert!(versions.contains(&json!("2026-07-28")), "{found}");

        let list = json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": { "_meta": meta }
        });
        let tools = result(post(&server, PATH, &headers("tools/list"), &list));
        assert_eq!(tool_names(&tools), listed());

        let call = json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "_meta": meta, "name": "list_accounts", "arguments": {} }
        });
        let mut headers = headers("tools/call");
        headers.push(("Mcp-Name", "list_accounts"));
        let answer = result(post(&server, PATH, &headers, &call));
        assert_eq!(
            answer["structuredContent"],
            json!({ "accounts": [{ "id": "1", "name": "Jordan Park", "connected": false }] })
        );
    }

    #[test]
    fn a_stopped_mcp_server_frees_its_port() {
        let server = start();
        let port = server.port;
        drop(server);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }
}
