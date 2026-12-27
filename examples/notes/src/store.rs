//! The notes in the database.

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use aratu::database::{Database, Error};
use aratu::{Signal, context};
use serde::Deserialize;

const MIGRATIONS: &[&str] = &["CREATE TABLE notes (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    edited INTEGER NOT NULL
)"];

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct Note {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) body: String,
}

pub(crate) struct Notes(Database);

impl Notes {
    pub(crate) fn open() -> Self {
        Self(Database::open("notes.db", MIGRATIONS))
    }

    pub(crate) fn of_app() -> Rc<Self> {
        context().expect("the notes that the root provides")
    }

    // Without the one that is empty: it is being written, or the app was closed over it.
    pub(crate) fn matching(&self, search: Signal<String>) -> Signal<Vec<Note>> {
        self.0.live(
            "SELECT id, title, body FROM notes
            WHERE (title LIKE '%' || ?1 || '%' OR body LIKE '%' || ?1 || '%')
                AND title || body <> ''
            ORDER BY edited DESC, id DESC",
            move || (search.get(),),
        )
    }

    pub(crate) fn find(&self, id: i64) -> Signal<Vec<Note>> {
        let sql = "SELECT id, title, body FROM notes WHERE id = ?1";
        self.0.live(sql, (id,))
    }

    pub(crate) async fn add(&self) -> Result<i64, Error> {
        let insert = "INSERT INTO notes (edited) VALUES (?1)";
        let changes = self.0.execute(insert, (now(),)).await?;
        Ok(changes.last_inserted_id)
    }

    pub(crate) fn edit(&self, note: Note) {
        let update = "UPDATE notes SET title = ?2, body = ?3, edited = ?4 WHERE id = ?1";
        self.0
            .execute(update, (note.id, note.title, note.body, now()));
    }

    pub(crate) fn delete(&self, id: i64) {
        self.0.execute("DELETE FROM notes WHERE id = ?1", (id,));
    }
}

fn now() -> i64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.unwrap_or_default().as_millis() as i64
}
