//! Answers the MCP server from this account's archive and connection.
//!
//! Locked chats do not exist here: naming one fails as an unknown id does.
//! Nothing is marked read and no receipt is sent.

use std::collections::HashMap;

use super::Worker;
use crate::archive::mcp::{Filter, Position};
use crate::mcp::protocol::{
    ChatEntry, ChatInfo, ChatList, GetChat, GetMessage, GroupLink, GroupPermissions, Identity,
    InviteLink, LabelEntry, LabelList, ListChats, MemberEntry, MessageEntry, MessagePage,
    MessageState, Prepare, Prepared, ReadMessages, Reply, Request, SearchHit, SearchMessages,
    SearchResults, SendMessage, SentAfter, SentMessage,
};
use crate::model::{Chat, Content, Delivery, Message, ReplyTarget};
use crate::util::search_key;

const DEFAULT_LIMIT: u32 = 50;
/// Chats are asked for to find one or to see what is new: fewer do.
const DEFAULT_CHATS: u32 = 20;
/// What the chat list calls a message this computer never received.
const PHONE_ONLY: &str = "Message on your phone";
const PHONE_ONLY_CLEAR: &str = "[not synced to this computer: only on the phone]";
const MAX_LIMIT: u32 = 200;

impl Worker {
    pub(super) fn answer_mcp(&mut self, request: Request) {
        match request {
            Request::Identity(reply) => answer(reply, || Ok(self.mcp_identity())),
            Request::ListChats(query, reply) => answer(reply, || self.mcp_chats(&query)),
            Request::ReadMessages(query, reply) => answer(reply, || self.mcp_messages(&query)),
            Request::SearchMessages(query, reply) => answer(reply, || self.mcp_search(&query)),
            Request::SendMessage(message, reply) => answer(reply, || self.mcp_send(message)),
            Request::Message(query, reply) => answer(reply, || self.mcp_state(&query)),
            Request::Prepare(query, reply) => answer(reply, || self.mcp_prepare(&query)),
            Request::SentAfter(query, reply) => answer(reply, || self.mcp_sent_after(&query)),
            Request::ChatInfo(query, reply) => answer(reply, || self.mcp_chat_info(&query)),
            Request::Labels(reply) => answer(reply, || self.mcp_labels()),
            Request::InviteLink(query, reply) => self.mcp_invite_link(&query, reply),
        }
    }

    fn mcp_identity(&self) -> Identity {
        let phone = || crate::model::phone_of(&self.me()).map(crate::util::phone);
        Identity {
            name: self
                .me_name
                .clone()
                .filter(|name| !name.is_empty())
                .or_else(phone),
            connected: self.connected_client().is_some(),
        }
    }

    /// Refuses while the locks are not known yet, as the window is refused.
    fn mcp_private_content(&self) -> Result<(), String> {
        if self.privacy_ready {
            Ok(())
        } else {
            Err("ZapFast is still learning which chats are locked, which needs a linked and connected account. Try again shortly.".to_owned())
        }
    }

    /// The unlocked chat `named` by its id, a phone number, or its name or
    /// part of it when that fits one chat only.
    fn mcp_chat(&self, named: &str) -> Result<Chat, String> {
        self.mcp_private_content()?;
        let named = named.trim();
        let by_id = |id: &str| -> Result<Option<Chat>, String> {
            Ok(self
                .archive
                .chat(&self.canonical_str(id))
                .map_err(unreadable)?
                .filter(|chat| !chat.locked))
        };
        if let Some(chat) = by_id(named)? {
            return Ok(chat);
        }
        let digits: String = named.chars().filter(char::is_ascii_digit).collect();
        if digits.len() >= 7
            && named
                .chars()
                .all(|c| c.is_ascii_digit() || "+-() .".contains(c))
            && let Some(chat) = by_id(&format!("{digits}@s.whatsapp.net"))?
        {
            return Ok(chat);
        }
        let key = search_key(&plain(named));
        let mut found: Vec<Chat> = Vec::new();
        if !key.is_empty() {
            let chats = self.archive.chats().map_err(unreadable)?;
            let listed = |chat: &Chat| !chat.locked && !chat.is_parent_group;
            found = chats
                .iter()
                .filter(|chat| listed(chat) && search_key(&plain(&chat.name)) == key)
                .cloned()
                .collect();
            if found.is_empty() {
                found = chats
                    .into_iter()
                    .filter(|chat| listed(chat) && search_key(&plain(&chat.name)).contains(&key))
                    .collect();
            }
        }
        match found.len() {
            0 => Err("No chat has this id or name. Use list_chats to find it.".to_owned()),
            1 => Ok(found.remove(0)),
            count => {
                let some: Vec<String> = found
                    .iter()
                    .take(8)
                    .map(|chat| format!("{} ({})", plain(&chat.name), chat.id))
                    .collect();
                Err(format!(
                    "{count} chats fit this name. Pass the id of one: {}.",
                    some.join(", ")
                ))
            }
        }
    }

    fn mcp_chats(&self, query: &ListChats) -> Result<ChatList, String> {
        self.mcp_private_content()?;
        let needle = search_key(&plain(query.query.as_deref().unwrap_or_default()));
        let chats = self
            .archive
            .chats()
            .map_err(unreadable)?
            .into_iter()
            .filter(|chat| {
                !chat.locked
                    && !chat.is_parent_group
                    // As the chat list: an empty row under a privacy id
                    // stands for a chat listed under its number.
                    && (chat.last.is_some() || self.canonical_str(&chat.id) == chat.id)
                    && (!query.unread_only || chat.unread > 0 || chat.marked_unread)
                    && (needle.is_empty() || search_key(&plain(&chat.name)).contains(&needle))
            })
            .take(limit(query.limit.or(Some(DEFAULT_CHATS))))
            .map(|chat| {
                let is_group = chat.is_group();
                let last = chat.last.as_ref();
                ChatEntry {
                    is_group,
                    last_message_at: (chat.last_activity > 0).then(|| iso(chat.last_activity)),
                    last_message: last.and_then(|last| self.mcp_preview(last)),
                    last_message_from_me: last.map(|last| last.from_me),
                    last_message_sender: last.map(|last| {
                        if last.from_me {
                            "You".to_owned()
                        } else if is_group {
                            self.mcp_sender(&last.sender, last.sender_name.clone())
                        } else {
                            plain(&chat.name)
                        }
                    }),
                    name: plain(&chat.name),
                    id: chat.id,
                    archived: chat.archived,
                    unread_count: chat.unread,
                    marked_unread: chat.marked_unread,
                }
            })
            .collect();
        Ok(ChatList { chats })
    }

    /// The chat list's preview with its mentions named and its label set
    /// apart from the text, or nothing for an empty one.
    fn mcp_preview(&self, last: &crate::model::LastMessage) -> Option<String> {
        let summary = self.pn_tokens(last.summary.trim());
        if summary.is_empty() {
            return None;
        }
        if summary == PHONE_ONLY {
            return Some(PHONE_ONLY_CLEAR.to_owned());
        }
        let names: Vec<(String, String)> = self
            .mention_tokens(&summary)
            .into_iter()
            .filter_map(|mention| {
                let name = self.name_for(&mention.id)?;
                Some((mention.user, name))
            })
            .collect();
        let text = crate::mentions::spell_out(&summary, &names);
        Some(if last.labelled {
            match text.split_once(": ") {
                Some((label, rest)) => format!("[{label}] {rest}"),
                None => format!("[{text}]"),
            }
        } else {
            text
        })
    }

    /// The name of who sent a message that is not ours.
    fn mcp_sender(&self, sender: &str, pushed: Option<String>) -> String {
        let sender = self.canonical_str(sender);
        plain(
            &self
                .contact_name(&sender)
                .or(pushed)
                .or_else(|| self.name_for(&sender))
                .unwrap_or_else(|| "Unknown".to_owned()),
        )
    }

    fn mcp_messages(&self, query: &ReadMessages) -> Result<MessagePage, String> {
        let chat = self.mcp_chat(&query.chat)?;
        let since = query
            .since
            .as_deref()
            .map(|at| when(at, false))
            .transpose()?;
        let until = query
            .until
            .as_deref()
            .map(|at| when(at, true))
            .transpose()?;
        let limit = limit(query.limit);
        let no_such = "No message in this chat has the id given as `before`.";
        let mut messages = if since.is_none() && until.is_none() {
            let before = match &query.before {
                Some(id) => Some(
                    self.archive
                        .message(&chat.id, id)
                        .map_err(unreadable)?
                        .ok_or(no_such)?,
                ),
                None => None,
            };
            self.archive
                .messages(
                    &chat.id,
                    before
                        .as_ref()
                        .map(|message| (message.timestamp, message.id.as_str())),
                    limit + 1,
                )
                .map_err(unreadable)?
        } else {
            let older_than = match &query.before {
                Some(id) => Some(
                    self.archive
                        .message_position(&chat.id, id)
                        .map_err(unreadable)?
                        .ok_or(no_such)?,
                ),
                None => None,
            };
            let filter = Filter {
                chat: Some(&chat.id),
                since,
                until,
                older_than,
                ..Filter::default()
            };
            let mut rows: Vec<Message> = self
                .archive
                .filtered_messages(&filter, limit + 1)
                .map_err(unreadable)?
                .into_iter()
                .map(|(_, message)| message)
                .collect();
            rows.reverse();
            rows
        };
        let has_more = messages.len() > limit;
        if has_more {
            messages.remove(0);
        }
        Ok(MessagePage {
            messages: messages
                .into_iter()
                .map(|message| self.mcp_message(message))
                .collect(),
            chat_name: plain(&chat.name),
            chat_id: chat.id,
            has_more,
        })
    }

    fn mcp_search(&self, query: &SearchMessages) -> Result<SearchResults, String> {
        self.mcp_private_content()?;
        let chat = query
            .chat
            .as_deref()
            .map(|chat| self.mcp_chat(chat))
            .transpose()?;
        let older_than = query.cursor.as_deref().map(position).transpose()?;
        let filter = Filter {
            chat: chat.as_ref().map(|chat| chat.id.as_str()),
            words: query.query.as_deref(),
            from_me: query.from_me,
            since: query
                .since
                .as_deref()
                .map(|at| when(at, false))
                .transpose()?,
            until: query
                .until
                .as_deref()
                .map(|at| when(at, true))
                .transpose()?,
            older_than,
        };
        let limit = limit(query.limit);
        let mut rows = self
            .archive
            .filtered_messages(&filter, limit + 1)
            .map_err(unreadable)?;
        let more = rows.len() > limit;
        rows.truncate(limit);
        let next_cursor = rows
            .last()
            .filter(|_| more)
            .map(|((time, row), _)| format!("{time}:{row}"));
        let mut names = HashMap::new();
        let results = rows
            .into_iter()
            .map(|(_, message)| SearchHit {
                chat_id: message.chat.clone(),
                chat_name: names
                    .entry(message.chat.clone())
                    .or_insert_with(|| {
                        let chat = self.archive.chat(&message.chat).ok().flatten();
                        chat.map(|chat| plain(&chat.name)).unwrap_or_default()
                    })
                    .clone(),
                message: self.mcp_message(message),
            })
            .collect();
        Ok(SearchResults {
            results,
            next_cursor,
        })
    }

    /// The chat a tool is about to act on, which must take messages when
    /// the tool sends some.
    fn mcp_prepare(&self, query: &Prepare) -> Result<Prepared, String> {
        let chat = self.mcp_chat(&query.chat)?;
        if query.sends {
            if self.connected_client().is_none() {
                return Err(
                    "The account is not connected to WhatsApp. Nothing was sent.".to_owned(),
                );
            }
            if !self.destination_writable(&chat.id) {
                return Err(
                    "This chat takes no messages: it is read-only or blocked. Nothing was sent."
                        .to_owned(),
                );
            }
        }
        Ok(Prepared {
            last_row: self.archive.last_message_row().map_err(unreadable)?,
            is_group: chat.is_group(),
            chat_name: plain(&chat.name),
            chat_id: chat.id,
        })
    }

    /// Our own message filed in the chat since a tool prepared to send.
    fn mcp_sent_after(&self, query: &SentAfter) -> Result<Option<MessageEntry>, String> {
        let id = self
            .archive
            .own_message_after(&query.chat_id, query.row)
            .map_err(unreadable)?;
        let message = match id {
            Some(id) => self
                .archive
                .message(&query.chat_id, &id)
                .map_err(unreadable)?,
            None => None,
        };
        Ok(message.map(|message| self.mcp_message(message)))
    }

    /// Everything a tool may say about one chat.
    fn mcp_chat_info(&self, query: &GetChat) -> Result<ChatInfo, String> {
        let chat = self.mcp_chat(&query.chat)?;
        let known = self.archive.labels().map_err(unreadable)?;
        let labels = self
            .archive
            .chat_labels(&chat.id)
            .map_err(unreadable)?
            .iter()
            .filter_map(|id| known.iter().find(|label| &label.id == id))
            .map(|label| label.name.clone())
            .collect();
        let is_group = chat.is_group();
        let settings = chat.group_settings.as_ref();
        let members = chat
            .participants
            .iter()
            .map(|id| MemberEntry {
                name: self.mcp_sender(id, None),
                admin: settings.is_some_and(|settings| settings.admins.contains(id)),
                id: id.clone(),
            })
            .collect();
        Ok(ChatInfo {
            labels,
            members,
            is_group,
            permissions: settings.map(|settings| GroupPermissions {
                only_admins_send_messages: settings.announce,
                members_add_members: settings.members_add,
                admins_approve_new_members: settings.approval,
                members_share_invite_link: settings.members_share_link,
                only_admins_edit_info: chat.info_locked,
            }),
            you_are_admin: is_group.then_some(chat.admin),
            description: chat.group_description.filter(|text| !text.is_empty()),
            disappearing_seconds: chat.ephemeral_expiration,
            name: plain(&chat.name),
            id: chat.id,
            archived: chat.archived,
            pinned: chat.pinned,
            muted: chat.muted_until.is_some(),
            favorite: chat.favorite,
            unread_count: chat.unread,
            left: chat.left,
        })
    }

    fn mcp_labels(&self) -> Result<LabelList, String> {
        let labels = self
            .archive
            .labels()
            .map_err(unreadable)?
            .into_iter()
            .map(|label| LabelEntry {
                id: label.id,
                name: label.name,
                color: label.color_hex,
            })
            .collect();
        Ok(LabelList { labels })
    }

    /// Asks WhatsApp for a group's invite link and answers the tool with it.
    /// The link is a secret: it is neither logged nor kept.
    fn mcp_invite_link(&self, query: &GroupLink, reply: Reply<InviteLink>) {
        let reset = query.reset;
        let ready = self.mcp_chat(&query.chat).and_then(|chat| {
            let allowed = if reset {
                chat.can_manage_group()
            } else {
                chat.can_share_invite_link()
            };
            if !chat.is_group() || !allowed {
                return Err("The user may not do this in this chat: it takes a group, and for the link its admins' leave.".to_owned());
            }
            let client = self
                .client
                .clone()
                .ok_or("The account is not connected to WhatsApp.")?;
            let jid = Self::jid_of(&chat.id).ok_or("This chat has no invite link.")?;
            Ok((client, jid))
        });
        match ready {
            Err(error) => {
                let _ = reply.send(Err(error));
            }
            Ok((client, jid)) => {
                tokio::spawn(async move {
                    let link = client
                        .groups()
                        .get_invite_link(jid, reset)
                        .await
                        .map(|link| InviteLink { link })
                        .map_err(|_| "WhatsApp did not give the link.".to_owned());
                    let _ = reply.send(link);
                });
            }
        }
    }

    /// One message as it is now, for a tool waiting on its delivery or file.
    fn mcp_state(&self, query: &GetMessage) -> Result<MessageState, String> {
        let chat = self.mcp_chat(&query.chat)?;
        let message = self
            .archive
            .message(&chat.id, &query.message)
            .map_err(unreadable)?
            .ok_or("No message in this chat has this id.")?;
        Ok(MessageState {
            has_media: media(&message.content).is_some(),
            downloading: self
                .downloads
                .contains(&(chat.id.clone(), message.id.clone(), None)),
            chat_id: chat.id,
            message: self.mcp_message(message),
        })
    }

    /// Sends through [`Worker::send_text`], as the composer does. Everything
    /// it would refuse is refused here first: its refusal goes to the window,
    /// which would put the text in the person's composer.
    fn mcp_send(&mut self, message: SendMessage) -> Result<SentMessage, String> {
        let chat = self.mcp_chat(&message.chat)?.id;
        let text = message.text.trim();
        if text.is_empty() {
            return Err("`text` is empty.".to_owned());
        }
        if self.connected_client().is_none() {
            return Err("The account is not connected to WhatsApp. Nothing was sent.".to_owned());
        }
        if !self.destination_writable(&chat) {
            return Err(
                "This chat takes no messages: it is read-only or blocked. Nothing was sent."
                    .to_owned(),
            );
        }
        let quoting = message.reply_to.map(ReplyTarget::from);
        if self.quote_target(&chat, quoting.as_ref()).is_err() {
            return Err(
                "The message in `reply_to` cannot be quoted in this chat. Nothing was sent."
                    .to_owned(),
            );
        }
        let last = self.archive.last_message_row();
        self.send_text(chat.clone(), text.to_owned(), quoting, Vec::new(), None);
        let message_id = last
            .and_then(|last| self.archive.own_message_after(&chat, last))
            .ok()
            .flatten();
        Ok(SentMessage {
            chat_id: chat,
            message_id,
            status: "pending".to_owned(),
        })
    }

    fn mcp_message(&self, mut message: Message) -> MessageEntry {
        self.polish(&mut message);
        let names: Vec<(String, String)> = message
            .mentions
            .iter()
            .filter_map(|mention| Some((mention.user.clone(), self.name_for(&mention.id)?)))
            .collect();
        MessageEntry {
            sent_at: iso(message.timestamp),
            sender: if message.from_me {
                "You".to_owned()
            } else {
                self.mcp_sender(&message.sender, message.sender_name)
            },
            from_me: message.from_me,
            kind: kind(&message.content).to_owned(),
            text: crate::mentions::spell_out(&described(&message.content), &names),
            reply_to: message.quoted.map(|quoted| quoted.id),
            file: media(&message.content)
                .and_then(|media| media.path.as_ref())
                .map(|path| path.display().to_string()),
            status: delivery(message.status).map(str::to_owned),
            edited: message.edited,
            id: message.id,
        }
    }
}

/// Answers `reply`, unless its tool gave up waiting: a message it was told
/// had not been sent must not go out later.
fn answer<T>(reply: Reply<T>, result: impl FnOnce() -> Result<T, String>) {
    if !reply.is_closed() {
        let _ = reply.send(result());
    }
}

fn limit(asked: Option<u32>) -> usize {
    asked.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize
}

fn unreadable(error: rusqlite::Error) -> String {
    log::warn!("could not read the archive for the MCP server: {error}");
    "ZapFast could not read its message archive.".to_owned()
}

/// `seconds` of Unix time as ISO 8601 in this computer's time zone, with
/// its offset.
fn iso(seconds: i64) -> String {
    iso_in(seconds, jiff::tz::TimeZone::system())
}

fn iso_in(seconds: i64, zone: jiff::tz::TimeZone) -> String {
    jiff::Timestamp::from_second(seconds)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(zone)
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// `name` without the invisible direction marks some names carry, which an
/// agent cannot see and would fail to match.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
            )
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The whole text, or what the chat list would say with the details a reader
/// without the picture needs.
fn described(content: &Content) -> String {
    let mut text = content.full_summary();
    if text == PHONE_ONLY {
        return PHONE_ONLY_CLEAR.to_owned();
    }
    match content {
        Content::Document {
            caption: Some(caption),
            ..
        }
        | Content::StickerPack {
            caption: Some(caption),
            ..
        } if !caption.trim().is_empty() => {
            text.push('\n');
            text.push_str(caption);
        }
        Content::Poll { options, .. } => {
            for option in options {
                text.push_str("\n- ");
                text.push_str(option);
            }
        }
        _ => {}
    }
    text
}

fn kind(content: &Content) -> &'static str {
    match content {
        Content::Text { .. } | Content::Interactive { .. } => "text",
        Content::Image { .. } => "image",
        Content::Video { gif: true, .. } => "gif",
        Content::Video { .. } => "video",
        Content::Audio {
            voice_note: true, ..
        } => "voice",
        Content::Audio { .. } => "audio",
        Content::Document { .. } => "document",
        Content::Sticker { .. } => "sticker",
        Content::StickerPack { .. } => "sticker_pack",
        Content::Location { .. } => "location",
        Content::LiveLocation { .. } => "live_location",
        Content::Contact { .. } => "contact",
        Content::Poll { .. } => "poll",
        Content::Revoked => "deleted",
        Content::DisappearingTimer { .. } => "notice",
        Content::GroupInvitation { .. } => "group_invitation",
        Content::PhoneOnly {
            view_once: true, ..
        } => "view_once",
        Content::PhoneOnly { .. } => "phone_only",
        Content::Call { .. } => "call",
        // Kinds upstream adds later included.
        _ => "unsupported",
    }
}

fn delivery(status: Delivery) -> Option<&'static str> {
    Some(match status {
        Delivery::None => return None,
        Delivery::Pending => "pending",
        Delivery::Sent => "sent",
        Delivery::Delivered => "delivered",
        Delivery::Read => "read",
        Delivery::Played => "played",
        Delivery::Failed => "failed",
    })
}

/// The file a message carries, if it is of a kind that has one.
fn media(content: &Content) -> Option<&crate::model::Media> {
    match content {
        Content::Image { media, .. }
        | Content::Video { media, .. }
        | Content::Audio { media, .. }
        | Content::Document { media, .. }
        | Content::Sticker { media, .. } => Some(media),
        _ => None,
    }
}

/// The Unix second a tool's `since` or `until` names: a moment with its
/// offset, or a local date and time, or a local date, whose `end` is the
/// start of the day after.
fn when(text: &str, end: bool) -> Result<i64, String> {
    when_in(text, end, jiff::tz::TimeZone::system())
}

fn when_in(text: &str, end: bool, zone: jiff::tz::TimeZone) -> Result<i64, String> {
    let text = text.trim();
    if let Ok(moment) = text.parse::<jiff::Timestamp>() {
        return Ok(moment.as_second());
    }
    let local = if text.len() > 10 {
        text.parse::<jiff::civil::DateTime>()
            .and_then(|at| at.to_zoned_datetime(zone))
    } else {
        text.parse::<jiff::civil::Date>()
            .and_then(|day| if end { day.tomorrow() } else { Ok(day) })
            .and_then(|day| day.to_zoned_datetime(zone))
    };
    local
        .map(|at| at.timestamp().as_second())
        .map_err(|_| format!("`{text}` is not a date such as 2026-11-20 or 2026-11-20T14:30."))
}

/// A search's `cursor`, as an earlier answer wrote it.
fn position(cursor: &str) -> Result<Position, String> {
    cursor
        .split_once(':')
        .and_then(|(time, row)| Some((time.parse().ok()?, row.parse().ok()?)))
        .ok_or_else(|| "`cursor` is not one search_messages returned.".to_owned())
}

#[cfg(test)]
mod tests {
    use tokio::sync::oneshot;

    use super::super::receipt_tests::worker;
    use super::*;
    use crate::archive::tests::message;

    const JORDAN: &str = "15550002222@s.whatsapp.net";
    const LOCKED: &str = "15550003333@s.whatsapp.net";

    fn ask<T>(worker: &mut Worker, request: impl FnOnce(Reply<T>) -> Request) -> Result<T, String> {
        let (reply, mut answer) = oneshot::channel();
        worker.answer_mcp(request(reply));
        answer.try_recv().expect("the worker answers at once")
    }

    fn list(worker: &mut Worker, query: Option<&str>, unread_only: bool) -> Vec<ChatEntry> {
        let query = ListChats {
            account: None,
            query: query.map(str::to_owned),
            unread_only,
            limit: None,
        };
        ask(worker, |reply| Request::ListChats(query, reply))
            .unwrap()
            .chats
    }

    fn read(
        worker: &mut Worker,
        chat: &str,
        limit: u32,
        before: Option<&str>,
    ) -> Result<MessagePage, String> {
        let query = ReadMessages {
            account: None,
            chat: chat.into(),
            limit: Some(limit),
            before: before.map(str::to_owned),
            since: None,
            until: None,
        };
        ask(worker, |reply| Request::ReadMessages(query, reply))
    }

    fn search(
        worker: &mut Worker,
        words: &str,
        chat: Option<&str>,
        limit: u32,
    ) -> Result<Vec<SearchHit>, String> {
        let query = SearchMessages {
            account: None,
            query: Some(words.into()),
            chat: chat.map(str::to_owned),
            limit: Some(limit),
            from_me: None,
            since: None,
            until: None,
            cursor: None,
        };
        ask(worker, |reply| Request::SearchMessages(query, reply)).map(|found| found.results)
    }

    fn send(worker: &mut Worker, chat: &str, text: &str) -> Result<SentMessage, String> {
        let message = SendMessage {
            account: None,
            chat: chat.into(),
            text: text.into(),
            reply_to: None,
        };
        ask(worker, |reply| Request::SendMessage(message, reply))
    }

    /// Jordan's chat with five messages, two unread, and Riley's locked one
    /// with newer messages than any of them.
    fn stocked() -> (Worker, std::sync::mpsc::Receiver<crate::backend::Event>) {
        let (worker, events, _, _) = worker();
        let archive = &worker.archive;
        archive.ensure_chat(JORDAN, "Jordan Park").unwrap();
        archive.ensure_chat(LOCKED, "Riley Brooks").unwrap();
        for n in 1..=5 {
            let row = message(JORDAN, &format!("m{n}"), 1_000 + n, n == 1);
            archive.insert_message(&row, None).unwrap();
        }
        archive.bump_unread(JORDAN).unwrap();
        archive.bump_unread(JORDAN).unwrap();
        for n in 1..=5 {
            let row = message(LOCKED, &format!("secret{n}"), 2_000 + n, false);
            archive.insert_message(&row, None).unwrap();
        }
        archive.set_locked(LOCKED, true).unwrap();
        (worker, events)
    }

    fn ids(page: &MessagePage) -> Vec<&str> {
        page.messages.iter().map(|row| row.id.as_str()).collect()
    }

    #[test]
    fn list_chats_filters_and_leaves_out_locked_chats() {
        let (mut worker, _events) = stocked();
        worker
            .archive
            .ensure_chat("15550004444@s.whatsapp.net", "Empty")
            .unwrap();
        let chats = list(&mut worker, Some("jordan"), true);
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].id, JORDAN);
        assert_eq!(chats[0].name, "Jordan Park");
        assert_eq!(chats[0].unread_count, 2);
        assert_eq!(
            chats[0].last_message_at.as_deref(),
            Some(iso(1_005).as_str())
        );
        assert_eq!(chats[0].last_message.as_deref(), Some("message m5"));
        assert!(list(&mut worker, Some("riley"), false).is_empty());
        assert_eq!(list(&mut worker, None, false).len(), 2);
        assert_eq!(list(&mut worker, None, true).len(), 1);
        let chats = list(&mut worker, Some("jordan"), true);
        assert_eq!(chats[0].last_message_from_me, Some(false));
        assert_eq!(chats[0].last_message_sender.as_deref(), Some("Jordan Park"));
    }

    #[test]
    fn times_are_local_with_their_offset() {
        let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(-5));
        // 02:46 UTC on January 1 is still December 31 there.
        assert_eq!(iso_in(1_798_771_560, zone), "2026-12-31T21:46:00-05:00");
    }

    #[test]
    fn invisible_marks_leave_names() {
        assert_eq!(
            plain("\u{200E}\u{202A}Jordan & Riley\u{202C} "),
            "Jordan & Riley"
        );
    }

    #[test]
    fn read_messages_pages_backwards_without_marking_read() {
        let (mut worker, events) = stocked();
        let newest = read(&mut worker, JORDAN, 2, None).unwrap();
        assert_eq!(ids(&newest), ["m4", "m5"]);
        assert!(newest.has_more);
        let middle = read(&mut worker, JORDAN, 2, Some("m4")).unwrap();
        assert_eq!(ids(&middle), ["m2", "m3"]);
        assert!(middle.has_more);
        let oldest = read(&mut worker, JORDAN, 2, Some("m2")).unwrap();
        assert_eq!(ids(&oldest), ["m1"]);
        assert!(!oldest.has_more);
        assert_eq!(oldest.messages[0].sender, "You");
        assert_eq!(oldest.messages[0].status.as_deref(), Some("pending"));
        assert_eq!(oldest.messages[0].kind, "text");
        assert!(read(&mut worker, JORDAN, 2, Some("missing")).is_err());
        let chat = worker.archive.chat(JORDAN).unwrap().unwrap();
        assert_eq!(chat.unread, 2, "still unread");
        assert!(events.try_recv().is_err(), "the window hears nothing");
    }

    #[test]
    fn locked_chats_read_as_unknown_ones_and_take_no_search_results() {
        let (mut worker, _events) = stocked();
        let unknown = read(&mut worker, "15550009999@s.whatsapp.net", 5, None).unwrap_err();
        assert_eq!(read(&mut worker, LOCKED, 5, None).unwrap_err(), unknown);
        assert_eq!(
            search(&mut worker, "message", Some(LOCKED), 5).unwrap_err(),
            unknown
        );
        assert_eq!(send(&mut worker, LOCKED, "Hello").unwrap_err(), unknown);
        // The locked chat's newer matches do not use up the limit.
        let hits = search(&mut worker, "message", None, 3).unwrap();
        let found: Vec<&str> = hits.iter().map(|hit| hit.message.id.as_str()).collect();
        assert_eq!(found, ["m5", "m4", "m3"]);
        assert!(hits.iter().all(|hit| hit.chat_name == "Jordan Park"));
        assert!(search(&mut worker, "secret", None, 5).unwrap().is_empty());
        let one = search(&mut worker, "m2", Some(JORDAN), 5).unwrap();
        assert_eq!(one.len(), 1);
    }

    #[test]
    fn nothing_is_answered_before_the_locks_are_known() {
        let (mut worker, _events) = stocked();
        worker.privacy_ready = false;
        let query = ListChats {
            account: None,
            query: None,
            unread_only: false,
            limit: None,
        };
        assert!(ask(&mut worker, |reply| Request::ListChats(query, reply)).is_err());
        assert!(read(&mut worker, JORDAN, 5, None).is_err());
        assert!(search(&mut worker, "message", None, 5).is_err());
        assert!(send(&mut worker, JORDAN, "Hello").is_err());
    }

    #[test]
    fn send_message_refuses_offline_without_touching_the_window() {
        let (mut worker, events) = stocked();
        let last = worker.archive.last_message_row().unwrap();
        let refusal = send(&mut worker, JORDAN, "Hello").unwrap_err();
        assert!(refusal.contains("not connected"), "{refusal}");
        assert_eq!(worker.archive.last_message_row().unwrap(), last);
        assert!(events.try_recv().is_err(), "nothing for the composer");
    }

    /// The id a send reports: the row stored since, ours, and in that chat.
    #[test]
    fn the_sent_id_is_the_row_stored_since() {
        let (worker, _events) = stocked();
        let archive = &worker.archive;
        let last = archive.last_message_row().unwrap();
        assert_eq!(archive.own_message_after(JORDAN, last).unwrap(), None);
        for row in [
            message(JORDAN, "sent", 900, true),
            message(JORDAN, "received", 3_000, false),
            message(LOCKED, "elsewhere", 3_000, true),
        ] {
            archive.insert_message(&row, None).unwrap();
        }
        assert_eq!(
            archive.own_message_after(JORDAN, last).unwrap().as_deref(),
            Some("sent")
        );
    }

    #[test]
    fn a_send_its_tool_gave_up_on_is_dropped() {
        let (reply, answer) = oneshot::channel::<Result<(), String>>();
        drop(answer);
        super::answer(reply, || panic!("carried out after giving up"));
    }

    fn found(worker: &mut Worker, query: SearchMessages) -> (Vec<String>, Option<String>) {
        let answer = ask(worker, |reply| Request::SearchMessages(query, reply)).unwrap();
        let ids = answer
            .results
            .into_iter()
            .map(|hit| hit.message.id)
            .collect();
        (ids, answer.next_cursor)
    }

    fn everything() -> SearchMessages {
        SearchMessages {
            account: None,
            query: None,
            chat: None,
            from_me: None,
            since: None,
            until: None,
            limit: None,
            cursor: None,
        }
    }

    #[test]
    fn a_chat_is_named_by_name_or_number_unless_locked() {
        let (mut worker, _events) = stocked();
        assert_eq!(
            read(&mut worker, "jordan", 1, None).unwrap().chat_id,
            JORDAN
        );
        assert_eq!(
            read(&mut worker, "+1 555 000 2222", 1, None)
                .unwrap()
                .chat_id,
            JORDAN
        );
        assert!(read(&mut worker, "Riley Brooks", 1, None).is_err());
        worker
            .archive
            .ensure_chat("15550005555@s.whatsapp.net", "Jordan Lee")
            .unwrap();
        let several = read(&mut worker, "jordan", 1, None).unwrap_err();
        assert!(several.contains("2 chats"), "{several}");
        assert_eq!(
            read(&mut worker, "Jordan Park", 1, None).unwrap().chat_id,
            JORDAN
        );
    }

    #[test]
    fn search_filters_by_sender_and_date_without_words() {
        let (mut worker, _events) = stocked();
        let mine = SearchMessages {
            from_me: Some(true),
            ..everything()
        };
        assert_eq!(found(&mut worker, mine).0, ["m1"]);
        let dated = SearchMessages {
            since: Some("1970-01-01T00:16:43Z".into()),
            until: Some("1970-01-01T00:16:45Z".into()),
            ..everything()
        };
        assert_eq!(found(&mut worker, dated).0, ["m4", "m3"]);
    }

    #[test]
    fn search_pages_with_its_cursor_and_never_reaches_locked_chats() {
        let (mut worker, _events) = stocked();
        let mut seen = Vec::new();
        let mut cursor = None;
        loop {
            let page = SearchMessages {
                limit: Some(2),
                cursor,
                ..everything()
            };
            let (ids, next) = found(&mut worker, page);
            seen.extend(ids);
            cursor = next;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(seen, ["m5", "m4", "m3", "m2", "m1"]);
    }

    #[test]
    fn read_messages_keeps_to_its_dates() {
        let (mut worker, _events) = stocked();
        let query = ReadMessages {
            account: None,
            chat: JORDAN.into(),
            limit: Some(2),
            before: None,
            since: Some("1970-01-01T00:16:42Z".into()),
            until: None,
        };
        let page = ask(&mut worker, |reply| Request::ReadMessages(query, reply)).unwrap();
        assert_eq!(ids(&page), ["m4", "m5"]);
        assert!(page.has_more);
    }

    fn prepare(worker: &mut Worker, chat: &str, sends: bool) -> Result<Prepared, String> {
        let query = Prepare {
            chat: chat.into(),
            sends,
        };
        ask(worker, |reply| Request::Prepare(query, reply))
    }

    #[test]
    fn a_tool_acts_on_unlocked_chats_and_sends_only_while_connected() {
        let (mut worker, _events) = stocked();
        assert_eq!(
            prepare(&mut worker, "jordan", false).unwrap().chat_id,
            JORDAN
        );
        assert!(prepare(&mut worker, LOCKED, false).is_err());
        let offline = prepare(&mut worker, JORDAN, true).unwrap_err();
        assert!(offline.contains("not connected"), "{offline}");
    }

    #[test]
    fn a_tool_finds_what_it_sent_after_preparing() {
        let (mut worker, _events) = stocked();
        let chat = prepare(&mut worker, JORDAN, false).unwrap();
        let after = |worker: &mut Worker| {
            let query = SentAfter {
                chat_id: JORDAN.into(),
                row: chat.last_row,
            };
            ask(worker, |reply| Request::SentAfter(query, reply)).unwrap()
        };
        assert!(after(&mut worker).is_none());
        let row = message(JORDAN, "photo", 2_000, true);
        worker.archive.insert_message(&row, None).unwrap();
        assert_eq!(after(&mut worker).unwrap().id, "photo");
    }

    #[test]
    fn a_chat_tells_its_labels_by_name() {
        let (mut worker, _events) = stocked();
        let label = worker
            .archive
            .create_label("Clients", "#3b82f6", 1)
            .unwrap()
            .unwrap();
        worker
            .archive
            .set_chat_labels(JORDAN, std::slice::from_ref(&label.id))
            .unwrap();
        let listed = ask(&mut worker, Request::Labels).unwrap().labels;
        assert_eq!(listed[0].id, label.id);
        let query = GetChat {
            account: None,
            chat: "Jordan Park".into(),
        };
        let chat = ask(&mut worker, |reply| Request::ChatInfo(query, reply)).unwrap();
        assert_eq!(chat.labels, ["Clients"]);
        assert!(!chat.is_group);
        assert_eq!(chat.you_are_admin, None);
        let locked = GetChat {
            account: None,
            chat: LOCKED.into(),
        };
        assert!(ask(&mut worker, |reply| Request::ChatInfo(locked, reply)).is_err());
    }

    #[test]
    fn dates_are_local_and_a_bare_until_takes_its_whole_day() {
        let zone = || jiff::tz::TimeZone::fixed(jiff::tz::offset(-5));
        assert_eq!(when_in("2026-12-31", false, zone()), Ok(1_798_693_200));
        assert_eq!(when_in("2026-12-31", true, zone()), Ok(1_798_779_600));
        assert_eq!(
            when_in("2026-12-31T21:46", false, zone()),
            Ok(1_798_771_560)
        );
        assert_eq!(
            when_in("2027-01-01T02:46:00Z", false, zone()),
            Ok(1_798_771_560)
        );
        assert!(when_in("yesterday", false, zone()).is_err());
    }
}
