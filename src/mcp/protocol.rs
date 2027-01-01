//! What the tools take and return, and how they ask an account's worker.
//! The doc comments on parameters and results are the descriptions agents
//! read in the tools' schemas.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

/// Carries a worker's answer, or why there is none, back to the tool. One
/// whose tool gave up is closed, and its request is not carried out.
pub type Reply<T> = oneshot::Sender<Result<T, String>>;

/// A tool's request to one account's worker.
#[derive(Debug)]
pub enum Request {
    Identity(Reply<Identity>),
    ListChats(ListChats, Reply<ChatList>),
    ReadMessages(ReadMessages, Reply<MessagePage>),
    SearchMessages(SearchMessages, Reply<SearchResults>),
    SendMessage(SendMessage, Reply<SentMessage>),
}

/// Who an account is, as its worker knows it.
#[derive(Debug)]
pub struct Identity {
    pub name: Option<String>,
    pub connected: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListChats {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// Only chats whose name contains this, ignoring case and accents.
    pub query: Option<String>,
    /// Only chats with unread messages or marked as unread.
    #[serde(default)]
    pub unread_only: bool,
    /// How many chats to return, 20 by default and 200 at most.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadMessages {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// Chat id from list_chats.
    pub chat: String,
    /// How many messages to return, 50 by default and 200 at most.
    pub limit: Option<u32>,
    /// Return the messages just before this message id, to page backwards.
    pub before: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchMessages {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// Words to look for, in any order, ignoring case and accents.
    pub query: String,
    /// Chat id from list_chats, to search one chat only.
    pub chat: Option<String>,
    /// How many messages to return, 50 by default and 200 at most.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// Chat id from list_chats.
    pub chat: String,
    /// The message, with WhatsApp's own formatting marks if any.
    pub text: String,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AccountList {
    pub accounts: Vec<AccountEntry>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AccountEntry {
    /// What the other tools take as `account`.
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether the account is connected to WhatsApp now, which sending needs.
    pub connected: bool,
    /// Why the account could not be asked, when it could not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChatList {
    /// The most recently active chats first.
    pub chats: Vec<ChatEntry>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChatEntry {
    /// What the other tools take as `chat`.
    pub id: String,
    pub name: String,
    pub is_group: bool,
    pub archived: bool,
    pub unread_count: u32,
    /// Marked as unread by hand, whatever the count.
    pub marked_unread: bool,
    /// ISO 8601 in this computer's local time, with its UTC offset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_at: Option<String>,
    /// The first line of the last message. A leading [label] names what it
    /// is when it is not text, such as [Photo].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    /// Whether the account's own user wrote the last message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_from_me: Option<bool>,
    /// Who wrote the last message of a group, when it was someone else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_sender: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MessagePage {
    pub chat_id: String,
    pub chat_name: String,
    /// Oldest first.
    pub messages: Vec<MessageEntry>,
    /// Whether this computer holds older messages: pass the first message's
    /// id as `before` to read them.
    pub has_more: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MessageEntry {
    pub id: String,
    /// ISO 8601 in this computer's local time, with its UTC offset.
    pub sent_at: String,
    /// The sender's name, or "You".
    pub sender: String,
    pub from_me: bool,
    /// What the message is: text, image, video, voice, sticker, call, and so on.
    pub kind: String,
    /// The text, or a short description with the caption for other kinds.
    pub text: String,
    /// Id of the message it quotes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// How far our own message got: pending, sent, delivered, read, played or
    /// failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    pub edited: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchResults {
    /// Newest first; across all chats, those with the exact phrase come first.
    pub results: Vec<SearchHit>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchHit {
    pub chat_id: String,
    pub chat_name: String,
    pub message: MessageEntry,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SentMessage {
    pub chat_id: String,
    /// The new message's id, when it is known already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    /// Always "accepted": ZapFast took the message and is sending it.
    /// read_messages shows whether it was delivered.
    pub status: String,
}
