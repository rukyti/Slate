//! slate-core: everything in Slate that does not need a GUI.
//!
//! The Tauri shell (`src-tauri`) holds one `Store` behind a mutex and is the only writer.
pub mod data;
pub mod db;
pub mod engine;
pub mod error;
pub mod models;
pub mod notes;
pub mod queries;
pub mod schedule;
pub mod settings;
pub mod time;

pub use db::{Store, WindowPosition, DB_FILE_NAME};
pub use error::{CoreError, CoreResult, ErrorPayload};
