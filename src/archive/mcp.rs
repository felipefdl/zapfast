//! Queries only the MCP server makes.

use rusqlite::{OptionalExtension as _, Result, params};

use super::{
    Archive, SEARCH_COLUMNS, SEARCHED_TEXT, search_phrase, search_words, searched_message,
};
use crate::model::Message;

impl Archive {
    /// [`Self::search_messages`] over the chats that are listed and not
    /// locked, so locked ones cannot use up the limit.
    pub fn search_unlocked_messages(&self, needle: &str, limit: usize) -> Result<Vec<Message>> {
        let sql = format!(
            "SELECT {SEARCH_COLUMNS}
             FROM messages
             WHERE chat IN (SELECT id FROM chats WHERE locked = 0)
             AND json_valid(content) AND holds_words({SEARCHED_TEXT}, ?1)
             ORDER BY CASE WHEN ?3 IS NULL THEN 0 ELSE holds_words({SEARCHED_TEXT}, ?3) END DESC,
                 timestamp DESC, COALESCE(history_order, 9223372036854775807) DESC, rowid DESC
             LIMIT ?2"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(
            params![search_words(needle), limit as i64, search_phrase(needle)],
            searched_message,
        )?;
        rows.collect()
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
