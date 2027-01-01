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
    Message(GetMessage, Reply<MessageState>),
    Prepare(Prepare, Reply<Prepared>),
    SentAfter(SentAfter, Reply<Option<MessageEntry>>),
    ChatInfo(GetChat, Reply<ChatInfo>),
    Labels(Reply<LabelList>),
    InviteLink(GroupLink, Reply<InviteLink>),
}

/// Who an account is, as its worker knows it.
#[derive(Debug)]
pub struct Identity {
    pub name: Option<String>,
    pub connected: bool,
}

/// One message as it is now, for a tool waiting on its delivery or file.
#[derive(Debug)]
pub struct MessageState {
    pub chat_id: String,
    pub message: MessageEntry,
    /// Whether it carries a file WhatsApp can be asked for.
    pub has_media: bool,
    /// Whether that file is being fetched now.
    pub downloading: bool,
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
    /// The chat: its id from list_chats, its name or part of it, or a phone
    /// number.
    pub chat: String,
    /// How many messages to return, 50 by default and 200 at most.
    pub limit: Option<u32>,
    /// Return the messages just before this message id, to page backwards.
    pub before: Option<String>,
    /// Only messages from this moment on: a date (2026-11-20) or a date and
    /// time (2026-11-20T14:30), in this computer's local time unless it
    /// carries an offset.
    pub since: Option<String>,
    /// Only messages before this moment, written as `since`. A date alone
    /// includes that whole day.
    pub until: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchMessages {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// Words to look for, in any order, ignoring case and accents. Leave it
    /// out to list messages by the other filters alone.
    pub query: Option<String>,
    /// To search one chat only: its id, its name or part of it, or a phone
    /// number.
    pub chat: Option<String>,
    /// true for only the messages the user sent, false for only those
    /// received.
    pub from_me: Option<bool>,
    /// Only messages from this moment on: a date (2026-11-20) or a date and
    /// time (2026-11-20T14:30), in this computer's local time unless it
    /// carries an offset.
    pub since: Option<String>,
    /// Only messages before this moment, written as `since`. A date alone
    /// includes that whole day.
    pub until: Option<String>,
    /// How many messages to return, 50 by default and 200 at most.
    pub limit: Option<u32>,
    /// `next_cursor` of the previous answer, to continue with older results.
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id from list_chats, its name or part of it, or a phone
    /// number.
    pub chat: String,
    /// The message, with WhatsApp's own formatting marks if any.
    pub text: String,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id from list_chats, its name or part of it, or a phone
    /// number.
    pub chat: String,
    /// The message's id, from read_messages or search_messages.
    pub message: String,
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
    /// Who wrote the last message: "You", or the person's name.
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
    /// Where the message's picture, video, sound or document is on this
    /// computer, once downloaded. Without it, download_media fetches it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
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
    /// Newest first.
    pub results: Vec<SearchHit>,
    /// Pass as `cursor`, with the same filters, for older results. Absent
    /// when there are none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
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
    /// sent, delivered or read: WhatsApp has it, do not send it again.
    /// pending: ZapFast took it and is still sending; read_messages shows how
    /// it ends, do not send it again. failed: it did not go out.
    pub status: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MediaFile {
    pub chat_id: String,
    pub message_id: String,
    /// image, video, voice, audio, document, sticker, and so on.
    pub kind: String,
    /// The file's path on this computer.
    pub file: String,
}

/// Asks which chat a tool means before it acts on it.
#[derive(Debug)]
pub struct Prepare {
    pub chat: String,
    /// Whether the tool sends to the chat, which needs a connection and a
    /// chat that takes messages.
    pub sends: bool,
}

#[derive(Debug)]
pub struct Prepared {
    pub chat_id: String,
    pub chat_name: String,
    pub is_group: bool,
    /// The archive's last row, to find what the tool sends after it.
    pub last_row: i64,
}

/// Asks for our own message filed in a chat after a row.
#[derive(Debug)]
pub struct SentAfter {
    pub chat_id: String,
    pub row: i64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendFiles {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// Absolute paths of files on this computer. Pictures, videos and audio
    /// go as media, anything else as a document.
    pub paths: Vec<String>,
    /// Text shown with the first file.
    pub caption: Option<String>,
    /// Send every file as a document with its original bytes.
    #[serde(default)]
    pub as_document: bool,
    /// Send the one photo or video as a view-once message.
    #[serde(default)]
    pub view_once: bool,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendVoice {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// Absolute path of an audio file on this computer: OGG/Opus, MP3, M4A
    /// or WAV.
    pub path: String,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendLocation {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendContact {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat to send the card to: its id, its name or part of it, or a
    /// phone number.
    pub chat: String,
    /// Whose card: the person's chat id, name or phone number.
    pub contact: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreatePoll {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    pub question: String,
    /// Two to twelve answers.
    pub options: Vec<String>,
    /// Whether people may pick several answers.
    #[serde(default)]
    pub multiple: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct VotePoll {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// The poll's message id.
    pub message: String,
    /// The answers to pick, counted from 0 in the order read_messages lists
    /// them. Empty takes the vote back.
    pub options: Vec<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct React {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// The message's id.
    pub message: String,
    /// One emoji. Empty removes the user's reaction.
    pub emoji: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// Id of one of the user's own text messages.
    pub message: String,
    /// The new text.
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// The message's id.
    pub message: String,
    /// true deletes the user's own message for everyone in the chat; false
    /// removes it from the user's devices only.
    #[serde(default)]
    pub for_everyone: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ForwardMessages {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat the messages are in: its id, its name or part of it, or a
    /// phone number.
    pub chat: String,
    /// Ids of the messages to forward, which go oldest first.
    pub messages: Vec<String>,
    /// The chats to forward to, each named as `chat` is.
    pub to: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StarMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// The message's id.
    pub message: String,
    /// false takes the star off.
    pub starred: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PinMessage {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// The message's id.
    pub message: String,
    /// How long it stays pinned for everyone: "24h", "7d" or "always";
    /// "off" unpins it.
    pub duration: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MarkChat {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// true marks the chat as read, which may send read receipts; false
    /// marks it unread.
    pub read: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateChat {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// Archive the chat, or take it out of the archive.
    pub archived: Option<bool>,
    /// Pin the chat to the top of the list, or unpin it.
    pub pinned: Option<bool>,
    /// Mute the chat's notifications, or unmute it.
    pub muted: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StartChat {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The person's phone number with its country code, such as
    /// +1 555 000 1111.
    pub number: String,
    /// What to call the chat until WhatsApp names it.
    pub name: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Done {
    pub chat_id: String,
    pub chat_name: String,
    /// For something sent: sent, delivered or read once WhatsApp has it,
    /// pending while ZapFast is still sending it (do not send it again),
    /// failed when it did not go out. For anything else "requested":
    /// ZapFast took the request, and list_chats or read_messages shows its
    /// result.
    pub status: String,
    /// The new message's id, for something sent and filed already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetChat {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChatInfo {
    pub id: String,
    pub name: String,
    pub is_group: bool,
    pub archived: bool,
    pub pinned: bool,
    pub muted: bool,
    pub favorite: bool,
    pub unread_count: u32,
    /// Names of the labels the chat wears.
    pub labels: Vec<String>,
    /// The disappearing-message timer in seconds; 0 is off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disappearing_seconds: Option<u32>,
    /// A group's description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A group's members, once ZapFast has loaded them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<MemberEntry>,
    /// Whether the user is an admin of the group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub you_are_admin: Option<bool>,
    /// Whether the user left the group.
    pub left: bool,
    /// A group's permissions, once WhatsApp has said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<GroupPermissions>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MemberEntry {
    /// The person's chat id, which the group tools take as `member`.
    pub id: String,
    pub name: String,
    pub admin: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct GroupPermissions {
    pub only_admins_send_messages: bool,
    pub members_add_members: bool,
    pub admins_approve_new_members: bool,
    pub members_share_invite_link: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_admins_edit_info: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListLabels {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LabelList {
    pub labels: Vec<LabelEntry>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LabelEntry {
    pub id: String,
    pub name: String,
    /// #rrggbb.
    pub color: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SaveLabel {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The id or name of the label to change. Leave it out to create one.
    pub label: Option<String>,
    /// The label's name; needed to create one.
    pub name: Option<String>,
    /// #rrggbb.
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteLabel {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The label's id or name.
    pub label: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetChatLabels {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// Every label the chat should wear, by id or name. Empty takes all off.
    pub labels: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendSticker {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// Absolute path of a WebP sticker on this computer, such as the `file`
    /// of a sticker message.
    pub path: String,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendGif {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// https address of the GIF as an MP4 file, as GIPHY and Tenor offer.
    pub mp4_url: String,
    /// Id of a message in the same chat to quote.
    pub reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetTyping {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// true shows "typing…" to the chat, false stops it.
    pub typing: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetTimer {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// "off", "24h", "7d" or "90d".
    pub duration: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteChat {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// true removes the messages and keeps the chat in the list.
    #[serde(default)]
    pub keep_chat: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BlockContact {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The person's chat: its id, its name or part of it, or a phone number.
    pub chat: String,
    /// false unblocks.
    pub blocked: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateGroup {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group's name.
    pub name: String,
    /// The people to add, each by chat id, name or phone number.
    pub members: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateGroup {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group: its id or its name or part of it.
    pub chat: String,
    /// A new name for the group.
    pub name: Option<String>,
    /// A new description; empty removes it.
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddGroupMembers {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group: its id or its name or part of it.
    pub chat: String,
    /// The people to add, each by chat id, name or phone number.
    pub members: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ChangeGroupMember {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group: its id or its name or part of it.
    pub chat: String,
    /// The member's id, from get_chat.
    pub member: String,
    /// "promote" makes them an admin, "demote" dismisses an admin, "remove"
    /// takes them out of the group.
    pub change: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetGroupPermission {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group: its id or its name or part of it.
    pub chat: String,
    /// "edit_info", "send_messages", "add_members" or "approve_members".
    pub permission: String,
    /// true lets every member do it (for approve_members: turns approval
    /// on); false keeps it to admins (turns approval off).
    pub members: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GroupLink {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group: its id or its name or part of it.
    pub chat: String,
    /// true revokes the current link and makes a new one, for admins.
    #[serde(default)]
    pub reset: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct InviteLink {
    /// Anyone with this link can join the group.
    pub link: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LeaveGroup {
    /// Account id from list_accounts. Only needed when several are linked.
    pub account: Option<String>,
    /// The group: its id or its name or part of it.
    pub chat: String,
    /// Also move the chat to Archived.
    #[serde(default)]
    pub archive: bool,
}
