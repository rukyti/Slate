//! Activity events (append-only log) mapped for display.
use rusqlite::{params_from_iter, types::Value, Row};

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::{ActivityEvent, EventKind, Id};
use crate::time::parse_utc;

/// SELECT list for `map_event`. Title: occurrence snapshot when the event belongs to an
/// occurrence, otherwise the task's current title.
pub(super) const EVENT_SELECT: &str = "SELECT e.id, e.task_id, e.occurrence_id, e.kind, e.at_utc,
    COALESCE(o.title_snapshot, t.title), e.payload
  FROM activity_events e
  JOIN tasks t ON t.id = e.task_id
  LEFT JOIN occurrences o ON o.id = e.occurrence_id";

/// Map one row of `EVENT_SELECT`. Returns `None` for event kinds this build does not know
/// (written by a newer version): they are skipped rather than failing the whole list.
fn map_event(r: &Row) -> rusqlite::Result<Option<ActivityEvent>> {
    let kind_s: String = r.get(3)?;
    let Some(kind) = EventKind::parse(&kind_s) else {
        return Ok(None);
    };
    let at_s: String = r.get(4)?;
    let at_utc = parse_utc(&at_s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let payload_s: Option<String> = r.get(6)?;
    let payload = payload_s
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    Ok(Some(ActivityEvent {
        id: r.get(0)?,
        task_id: r.get(1)?,
        occurrence_id: r.get(2)?,
        kind,
        at_utc,
        title: r.get(5)?,
        payload,
    }))
}

/// Run `EVENT_SELECT` + `tail` (WHERE/ORDER/LIMIT) with positional params.
pub(super) fn load(store: &Store, tail: &str, args: Vec<Value>) -> CoreResult<Vec<ActivityEvent>> {
    let sql = format!("{EVENT_SELECT} {tail}");
    let mut st = store.conn.prepare_cached(&sql)?;
    let rows = st.query_map(params_from_iter(args), map_event)?;
    let mut out = Vec::new();
    for r in rows {
        if let Some(e) = r? {
            out.push(e)
        }
    }
    Ok(out)
}

pub(super) fn recent(store: &Store, limit: u32) -> CoreResult<Vec<ActivityEvent>> {
    let limit = limit.clamp(1, 500) as i64;
    // idx_events_at serves the ORDER BY + LIMIT without sorting.
    load(
        store,
        "ORDER BY e.at_utc DESC, e.id DESC LIMIT ?1",
        vec![Value::Integer(limit)],
    )
}

pub(super) fn for_task(store: &Store, task_id: Id, limit: u32) -> CoreResult<Vec<ActivityEvent>> {
    load(
        store,
        "WHERE e.task_id = ?1 ORDER BY e.at_utc DESC, e.id DESC LIMIT ?2",
        vec![Value::Integer(task_id), Value::Integer(limit as i64)],
    )
}

#[cfg(test)]
mod tests {
    use super::super::test_support::Fx;
    use crate::models::EventKind;

    #[test]
    fn maps_titles_payload_and_order() {
        let fx = Fx::new();
        let t = fx.task("Gym");
        let o = fx.occ(t, fx.today).insert(&fx);
        fx.conn()
            .execute(
                "UPDATE tasks SET title = 'Gym (renamed)' WHERE id = ?1",
                [t],
            )
            .unwrap();
        fx.event(
            t,
            Some(o),
            "delayed",
            fx.now - chrono::Duration::hours(2),
            r#"{"note":"busy"}"#,
        );
        fx.event(
            t,
            None,
            "edited",
            fx.now - chrono::Duration::hours(1),
            "not json",
        );
        fx.event(
            t,
            None,
            "from_the_future",
            fx.now - chrono::Duration::hours(3),
            "{}",
        );
        let ev = fx.store.recent_events(20).unwrap();
        assert_eq!(ev.len(), 2, "unknown kinds are skipped");
        assert_eq!(ev[0].kind, EventKind::Edited);
        assert_eq!(
            ev[0].title, "Gym (renamed)",
            "task title when no occurrence"
        );
        assert_eq!(
            ev[0].payload,
            serde_json::json!({}),
            "bad payload falls back to {{}}"
        );
        assert_eq!(ev[1].kind, EventKind::Delayed);
        assert_eq!(ev[1].title, "Gym", "occurrence snapshot title");
        assert_eq!(ev[1].payload["note"], "busy");
        assert_eq!(fx.store.recent_events(1).unwrap().len(), 1);
    }
}
