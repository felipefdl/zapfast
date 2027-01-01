//! Queries only the MCP server makes.

use rusqlite::{OptionalExtension as _, Result, params};

use super::{Archive, SEARCH_COLUMNS, SEARCHED_TEXT, search_words, searched_message};
use crate::model::Message;

/// Which messages the MCP server asks for. Locked chats never match.
#[derive(Default)]
pub struct Filter<'a> {
    /// One chat, or every listed one.
    pub chat: Option<&'a str>,
    /// Words the message must hold, in any order.
    pub words: Option<&'a str>,
    pub from_me: Option<bool>,
    /// From this Unix second on.
    pub since: Option<i64>,
    /// Before this Unix second.
    pub until: Option<i64>,
    /// Older than this position, from [`Archive::message_position`] or an
    /// earlier row.
    pub older_than: Option<Position>,
}

/// Where a message sits, newest first: its time, then its row.
pub type Position = (i64, i64);

impl Archive {
    /// Up to `limit` messages `filter` keeps, newest first, each with its
    /// position.
    pub fn filtered_messages(
        &self,
        filter: &Filter<'_>,
        limit: usize,
    ) -> Result<Vec<(Position, Message)>> {
        let sql = format!(
            "SELECT {SEARCH_COLUMNS}, rowid
             FROM messages
             WHERE chat IN (SELECT id FROM chats WHERE locked = 0 AND (?1 IS NULL OR id = ?1))
             AND timestamp >= ?2 AND timestamp < ?3
             AND (timestamp < ?4 OR (timestamp = ?4 AND rowid < ?5))
             AND (?6 IS NULL OR from_me = ?6)
             AND json_valid(content)
             AND json_extract(content, '$.kind') != 'disappearing_timer'
             AND (?7 IS NULL OR holds_words({SEARCHED_TEXT}, ?7))
             ORDER BY timestamp DESC, rowid DESC
             LIMIT ?8"
        );
        let (older_time, older_row) = filter.older_than.unwrap_or((i64::MAX, i64::MAX));
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(
            params![
                filter.chat,
                filter.since.unwrap_or(i64::MIN),
                filter.until.unwrap_or(i64::MAX),
                older_time,
                older_row,
                filter.from_me,
                filter.words.and_then(search_words),
                limit as i64
            ],
            |row| {
                let message = searched_message(row)?;
                Ok(((message.timestamp, row.get(17)?), message))
            },
        )?;
        rows.collect()
    }

    /// Where the message `id` of `chat` sits.
    pub fn message_position(&self, chat: &str, id: &str) -> Result<Option<Position>> {
        self.connection
            .query_row(
                "SELECT timestamp, rowid FROM messages WHERE chat = ?1 AND id = ?2",
                params![chat, id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
    }

    /// The row number of the message stored last.
    pub fn last_message_row(&self) -> Result<i64> {
        self.connection
            .query_row("SELECT COALESCE(MAX(rowid), 0) FROM messages", [], |row| {
                row.get(0)
            })
    }

    /// The id of our own message stored in `chat` after row `after`.
    pub fn own_message_after(&self, chat: &str, after: i64) -> Result<Option<String>> {
        self.connection
            .query_row(
                "SELECT id FROM messages WHERE rowid > ?2 AND +chat = ?1 AND from_me = 1
                 ORDER BY rowid DESC LIMIT 1",
                params![chat, after],
                |row| row.get(0),
            )
            .optional()
    }
}
