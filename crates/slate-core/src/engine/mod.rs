//! Task definitions, schedule revisions, the recurring-occurrence engine and occurrence actions.
//! Public signatures below are the API used by the Tauri layer.
mod actions;
mod common;
mod notify;
mod reconcile;
pub mod recurrence;
pub mod rows;
mod tasks;
pub(crate) mod widget;

pub use notify::PendingNotification;
pub use reconcile::ReconcileReport;

#[cfg(test)]
mod tests;
