//! The window's hold on the MCP server: the settings and accounts it runs
//! with, and the MCP page's actions.

use super::App;
use crate::mcp::PageAction;
use crate::model::Page;

impl App {
    /// Starts, stops or updates the server to match the settings and the
    /// accounts. Called every frame, drawn or not.
    pub(super) fn sync_mcp(&mut self) {
        if self.page != Page::Mcp {
            self.mcp.token_shown = false;
        }
        // A demo has no accounts to reach.
        if self
            .accounts
            .iter()
            .all(|account| account.backend.is_offline())
        {
            return;
        }
        if self.mcp.sync(&mut self.settings.mcp, &self.accounts) {
            self.mark_settings_dirty();
        }
    }

    pub(super) fn apply_mcp(&mut self, action: PageAction) {
        match action {
            PageAction::ShowToken(shown) => self.mcp.token_shown = shown,
            PageAction::RegenerateToken => match self.settings.mcp.regenerate_token() {
                Ok(()) => {
                    self.mark_settings_dirty();
                    // The old token stops working now, not next frame.
                    self.sync_mcp();
                }
                Err(error) => self.toast_error(format!("Could not create a token: {error}")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Backend, Waker};
    use crate::mcp::{Config, Status};
    use crate::paths::AppDirs;
    use crate::settings::Settings;

    fn app(root: &std::path::Path, port: u16) -> App {
        let settings = Settings {
            mcp: Config {
                port,
                ..Config::default()
            },
            ..Settings::default()
        };
        let (backend, _commands) = Backend::recording();
        App::with_backend(AppDirs::under(root), settings, backend, Waker::default())
    }

    #[test]
    fn the_mcp_server_follows_its_switch_and_keeps_its_token() {
        let root = tempfile::tempdir().unwrap();
        let mut app = app(root.path(), 0);
        app.sync_mcp();
        assert_eq!(app.mcp.status, Status::Stopped);
        assert!(app.settings.mcp.token.is_empty());

        app.settings.mcp.enabled = true;
        app.sync_mcp();
        assert_eq!(app.mcp.status, Status::Running);
        let token = app.settings.mcp.token.clone();
        assert_eq!(token.len(), 43, "32 bytes in base64url");

        app.settings.mcp.enabled = false;
        app.sync_mcp();
        assert_eq!(app.mcp.status, Status::Stopped);
        app.settings.mcp.enabled = true;
        app.sync_mcp();
        assert_eq!(app.settings.mcp.token, token);

        app.apply_mcp(PageAction::RegenerateToken);
        assert_ne!(app.settings.mcp.token, token);
        assert_eq!(app.mcp.status, Status::Running);
    }

    #[test]
    fn an_mcp_port_in_use_is_reported() {
        let root = tempfile::tempdir().unwrap();
        let taken = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut app = app(root.path(), taken.local_addr().unwrap().port());
        app.settings.mcp.enabled = true;
        app.sync_mcp();
        assert!(matches!(app.mcp.status, Status::Failed(_)));
    }
}
