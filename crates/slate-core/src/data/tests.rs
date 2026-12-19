//! Data-ownership tests. Fixtures are inserted with SQL so these tests do not depend on
//! the recurrence engine.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{Duration, TimeZone, Utc};
use rusqlite::params;

use super::backup::{file_name_for, parse_name};
use super::export_csv::encode_cell;
use super::restore::copy_database;
use super::*;
use crate::error::CoreError;
use crate::time::{Clock, FixedClock};

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    clock: Arc<FixedClock>,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        Self {
            _dir: dir,
            root,
            clock: Arc::new(FixedClock::new(
                Utc.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap(),
            )),
        }
    }
    fn store(&self, name: &str) -> Store {
        Store::open_with_clock(
            &self.root.join(name).join("slate.sqlite3"),
            self.clock.clone(),
        )
        .unwrap()
    }
    fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

fn count(s: &Store, table: &str) -> i64 {
    s.conn()
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// Insert `n` tasks, each with a revision, 3 occurrences (one completed with events, one
/// cancelled, one pending) and a task-level "created" event.
fn seed(s: &Store, n: usize, notes: &str) {
    let c = s.conn();
    c.execute("INSERT OR IGNORE INTO categories(name, color, created_utc) VALUES('Work', '#AABBCC', '2026-01-01T00:00:00Z')", []).unwrap();
    let cat: i64 = c
        .query_row("SELECT id FROM categories WHERE name = 'Work'", [], |r| {
            r.get(0)
        })
        .unwrap();
    for i in 0..n {
        let uuid = uuid::Uuid::new_v4().to_string();
        c.execute("INSERT INTO tasks(uuid, title, notes, section, priority, category_id, display_order, created_utc, updated_utc)
                   VALUES(?1, ?2, ?3, 'daily', ?4, ?5, ?6, '2026-12-01T08:00:00Z', '2026-12-01T08:00:00Z')",
            params![uuid, format!("Task {i}"), notes, (i % 4) as i64, if i % 2 == 0 { Some(cat) } else { None }, i as i64]).unwrap();
        let tid = c.last_insert_rowid();
        c.execute("INSERT INTO schedule_revisions(task_id, effective_from, frequency, start_date, due_time, title_snapshot, created_utc)
                   VALUES(?1, '2026-12-01', 'daily', '2026-12-01', '17:00', ?2, '2026-12-01T08:00:00Z')", params![tid, format!("Task {i}")]).unwrap();
        let rid = c.last_insert_rowid();
        for (d, outcome) in [
            ("2026-12-10", "completed"),
            ("2026-12-11", "cancelled"),
            ("2026-12-12", "pending"),
        ] {
            let completed = (outcome == "completed").then_some("2026-12-10T16:00:00Z");
            c.execute("INSERT INTO occurrences(uuid, task_id, revision_id, title_snapshot, section, frequency, period_start, period_end, scheduled_date,
                         timezone, original_deadline_utc, effective_deadline_utc, actionable_until_utc, deadline_day, outcome, completed_utc, completed_day, delay_count, created_utc)
                       VALUES(?1, ?2, ?3, ?4, 'daily', 'daily', ?5, date(?5, '+1 day'), ?5, 'Europe/London', ?5 || 'T17:00:00Z', ?5 || 'T17:00:00Z',
                         date(?5, '+1 day') || 'T00:00:00Z', ?5, ?6, ?7, CASE WHEN ?7 IS NULL THEN NULL ELSE ?5 END, ?8, '2026-12-01T08:00:00Z')",
                params![uuid::Uuid::new_v4().to_string(), tid, rid, format!("Task {i}"), d, outcome, completed, if outcome == "completed" { 1 } else { 0 }]).unwrap();
            let oid = c.last_insert_rowid();
            if outcome == "completed" {
                c.execute("INSERT INTO activity_events(task_id, occurrence_id, kind, at_utc, payload) VALUES(?1, ?2, 'delayed', '2026-12-10T10:00:00Z', '{\"from\":\"a\",\"to\":\"b\"}')", params![tid, oid]).unwrap();
                c.execute("INSERT INTO activity_events(task_id, occurrence_id, kind, at_utc) VALUES(?1, ?2, 'completed', '2026-12-10T16:00:00Z')", params![tid, oid]).unwrap();
            }
        }
        c.execute("INSERT INTO activity_events(task_id, kind, at_utc) VALUES(?1, 'created', '2026-12-01T08:00:00Z')", [tid]).unwrap();
    }
}

fn counts(s: &Store) -> [i64; 5] {
    [
        "categories",
        "tasks",
        "schedule_revisions",
        "occurrences",
        "activity_events",
    ]
    .map(|t| count(s, t))
}

fn no_temp_files(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .unwrap()
        .all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp"))
}

// ------------------------------------------------------------------ backups

#[test]
fn backup_creates_valid_self_contained_file() {
    let env = Env::new();
    let s = env.store("live");
    seed(&s, 3, "");
    let info = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    assert_eq!(info.file_name, "slate-manual-20261212-120000.sqlite3");
    assert_eq!(info.kind, BackupKind::Manual);
    assert_eq!(info.schema_version, Some(crate::db::CURRENT_SCHEMA_VERSION));
    assert!(info.size_bytes > 0);
    let checked = inspect_backup(Path::new(&info.path)).unwrap();
    assert_eq!(checked.kind, BackupKind::Manual);
    let b = rusqlite::Connection::open(&info.path).unwrap();
    let mode: String = b
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "delete");
    assert_eq!(
        b.query_row("SELECT count(*) FROM tasks", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    assert!(no_temp_files(&env.backups()));
}

#[test]
fn backup_names_do_not_collide_within_a_second() {
    let env = Env::new();
    let s = env.store("live");
    let a = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    let b = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    let c = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    assert_ne!(a.file_name, b.file_name);
    assert_eq!(b.file_name, "slate-manual-20261212-120000-2.sqlite3");
    let list = list_backups(&env.backups()).unwrap();
    assert_eq!(
        list.iter()
            .map(|i| i.file_name.as_str())
            .collect::<Vec<_>>(),
        vec![
            c.file_name.as_str(),
            b.file_name.as_str(),
            a.file_name.as_str()
        ]
    );
}

#[test]
fn name_parsing_round_trips_and_rejects_foreign_names() {
    let t = Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
    for kind in BackupKind::ALL {
        for seq in [1, 2, 17] {
            let n = parse_name(&file_name_for(*kind, t, seq)).unwrap();
            assert_eq!((n.kind, n.created, n.seq), (*kind, t, seq));
        }
    }
    for bad in [
        "slate.sqlite3",
        "slate-other-20260102-030405.sqlite3",
        "slate-auto-20260102-030405.db",
        "slate-auto-2026010-030405.sqlite3",
        "slate-auto-20260102-030405-1.sqlite3",
        "slate-auto-20260102-030405-x.sqlite3",
    ] {
        assert!(parse_name(bad).is_none(), "{bad}");
    }
}

#[test]
fn list_is_newest_first_ignores_foreign_files_and_tolerates_garbage() {
    let env = Env::new();
    let s = env.store("live");
    let dir = env.backups();
    s.backup_now(&dir, BackupKind::Manual).unwrap();
    env.clock.advance(Duration::hours(1));
    s.backup_now(&dir, BackupKind::Auto).unwrap();
    env.clock.advance(Duration::hours(1));
    s.backup_now(&dir, BackupKind::Safety).unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    std::fs::write(
        dir.join("slate-manual-20200101-000000.sqlite3"),
        b"garbage garbage garbage",
    )
    .unwrap();
    let list = list_backups(&dir).unwrap();
    let kinds: Vec<_> = list.iter().map(|b| b.kind).collect();
    assert_eq!(
        kinds,
        vec![
            BackupKind::Safety,
            BackupKind::Auto,
            BackupKind::Manual,
            BackupKind::Manual
        ]
    );
    assert_eq!(list[3].schema_version, None);
    assert_eq!(
        list[0].schema_version,
        Some(crate::db::CURRENT_SCHEMA_VERSION)
    );
    assert!(list_backups(&env.path("missing")).unwrap().is_empty());
}

#[test]
fn auto_backup_once_per_day_only_when_changed() {
    let env = Env::new();
    let s = env.store("live");
    let dir = env.backups();
    assert!(
        s.auto_backup_if_needed(&dir).unwrap().is_none(),
        "no data change recorded yet"
    );
    seed(&s, 1, "");
    s.mark_data_changed().unwrap();
    let first = s
        .auto_backup_if_needed(&dir)
        .unwrap()
        .expect("first backup");
    assert_eq!(first.kind, BackupKind::Auto);
    env.clock.advance(Duration::hours(1));
    s.mark_data_changed().unwrap();
    assert!(
        s.auto_backup_if_needed(&dir).unwrap().is_none(),
        "already backed up today"
    );
    env.clock.advance(Duration::days(1));
    assert!(
        s.auto_backup_if_needed(&dir).unwrap().is_some(),
        "new day, changed since last backup"
    );
    env.clock.advance(Duration::days(1));
    assert!(
        s.auto_backup_if_needed(&dir).unwrap().is_none(),
        "new day but nothing changed"
    );
    assert_eq!(list_backups(&dir).unwrap().len(), 2);
}

#[test]
fn auto_backup_respects_setting() {
    let env = Env::new();
    let mut s = env.store("live");
    let mut st = s.settings().clone();
    st.data.auto_backup = false;
    s.save_settings(st).unwrap();
    s.mark_data_changed().unwrap();
    assert!(s.auto_backup_if_needed(&env.backups()).unwrap().is_none());
}

#[test]
fn retention_prunes_only_auto_and_keeps_recent_safety() {
    let env = Env::new();
    let mut s = env.store("live");
    let mut st = s.settings().clone();
    st.data.backup_retention = 2;
    s.save_settings(st).unwrap();
    let dir = env.backups();
    s.backup_now(&dir, BackupKind::Manual).unwrap();
    for _ in 0..7 {
        s.backup_now(&dir, BackupKind::Safety).unwrap();
    }
    for _ in 0..4 {
        env.clock.advance(Duration::days(1));
        s.mark_data_changed().unwrap();
        s.auto_backup_if_needed(&dir).unwrap().unwrap();
    }
    let list = list_backups(&dir).unwrap();
    let n = |k| list.iter().filter(|b| b.kind == k).count();
    assert_eq!(n(BackupKind::Auto), 2);
    assert_eq!(n(BackupKind::Manual), 1);
    assert_eq!(n(BackupKind::Safety), 7); // all recent: none pruned
    let autos: Vec<_> = list
        .iter()
        .filter(|b| b.kind == BackupKind::Auto)
        .map(|b| b.created_utc)
        .collect();
    assert_eq!(autos[0], env.clock.now());
    env.clock
        .advance(Duration::days(super::backup::SAFETY_MIN_DAYS));
    s.backup_now(&dir, BackupKind::Safety).unwrap();
    let list = list_backups(&dir).unwrap();
    let n = |k| list.iter().filter(|b| b.kind == k).count();
    assert_eq!(n(BackupKind::Safety), super::backup::SAFETY_RETENTION);
}

#[test]
fn inspect_rejects_garbage_foreign_and_newer_files() {
    let env = Env::new();
    let garbage = env.path("garbage.sqlite3");
    std::fs::write(&garbage, vec![0x42u8; 8192]).unwrap();
    assert!(matches!(
        inspect_backup(&garbage),
        Err(CoreError::Format(_))
    ));

    let empty = env.path("empty.sqlite3");
    std::fs::write(&empty, b"").unwrap();
    assert!(matches!(inspect_backup(&empty), Err(CoreError::Format(_))));

    let foreign = env.path("foreign.sqlite3");
    rusqlite::Connection::open(&foreign)
        .unwrap()
        .execute_batch("CREATE TABLE x(a); PRAGMA user_version = 1;")
        .unwrap();
    assert!(matches!(
        inspect_backup(&foreign),
        Err(CoreError::Format(_))
    ));
    let unversioned = env.path("unversioned.sqlite3");
    rusqlite::Connection::open(&unversioned)
        .unwrap()
        .execute_batch("CREATE TABLE x(a);")
        .unwrap();
    assert!(matches!(
        inspect_backup(&unversioned),
        Err(CoreError::Format(_))
    ));

    let s = env.store("live");
    let b = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    rusqlite::Connection::open(&b.path)
        .unwrap()
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    assert!(matches!(
        inspect_backup(Path::new(&b.path)),
        Err(CoreError::Unavailable(_))
    ));

    // Corrupt a real backup in the middle: integrity check must fail.
    let b2 = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    let mut bytes = std::fs::read(&b2.path).unwrap();
    for x in bytes.iter_mut().skip(4096).take(4096 * 3) {
        *x = 0xFF;
    }
    std::fs::write(&b2.path, &bytes).unwrap();
    assert!(inspect_backup(Path::new(&b2.path)).is_err());
    assert!(inspect_backup(&env.path("nope.sqlite3")).is_err());
}

// ------------------------------------------------------------------ restore

#[test]
fn restore_round_trip_with_safety_backup() {
    let env = Env::new();
    let mut s = env.store("live");
    seed(&s, 3, "");
    let backup = s.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    let before = counts(&s);
    // Change data after the backup.
    s.conn()
        .execute(
            "DELETE FROM tasks WHERE id = (SELECT min(id) FROM tasks)",
            [],
        )
        .unwrap();
    seed(&s, 2, "after");
    let changed = counts(&s);
    assert_ne!(before, changed);
    env.clock.advance(Duration::minutes(5));

    let safety = s
        .restore_backup(Path::new(&backup.path), &env.backups())
        .unwrap();
    assert_eq!(safety.kind, BackupKind::Safety);
    assert_eq!(counts(&s), before);
    assert_eq!(
        s.meta_get("last_data_change_utc").unwrap().as_deref(),
        Some("2026-12-12T12:05:00Z")
    );
    let mode: String = s
        .conn()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    // The safety backup holds the pre-restore state.
    let sb = rusqlite::Connection::open(&safety.path).unwrap();
    assert_eq!(
        sb.query_row("SELECT count(*) FROM tasks", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        changed[1]
    );
    drop(sb);
    // Data survives reopening the live file.
    let p = s.path().unwrap().to_path_buf();
    drop(s);
    let s2 = Store::open_with_clock(&p, env.clock.clone()).unwrap();
    assert_eq!(counts(&s2), before);
}

#[test]
fn restore_of_invalid_file_leaves_live_data_intact() {
    let env = Env::new();
    let mut s = env.store("live");
    seed(&s, 2, "");
    let before = counts(&s);
    let bad = env.path("bad.sqlite3");
    std::fs::write(&bad, vec![7u8; 10_000]).unwrap();
    assert!(s.restore_backup(&bad, &env.backups()).is_err());
    let foreign = env.path("foreign.sqlite3");
    rusqlite::Connection::open(&foreign)
        .unwrap()
        .execute_batch("CREATE TABLE x(a); PRAGMA user_version = 1;")
        .unwrap();
    assert!(s.restore_backup(&foreign, &env.backups()).is_err());
    assert_eq!(counts(&s), before);
    assert!(
        list_backups(&env.backups()).unwrap().is_empty(),
        "validation happens before the safety backup"
    );
    // Restoring the live file onto itself is refused.
    let live = s.path().unwrap().to_path_buf();
    assert!(s.restore_backup(&live, &env.backups()).is_err());
}

#[test]
fn interrupted_restore_rolls_back() {
    let env = Env::new();
    let mut s = env.store("live");
    seed(&s, 2, "");
    let before = counts(&s);
    // A larger, different database as the source (many pages).
    let other = env.store("other");
    seed(&other, 50, &"x".repeat(5000));
    let backup = other
        .backup_now(&env.backups(), BackupKind::Manual)
        .unwrap();
    let pages: i64 = rusqlite::Connection::open(&backup.path)
        .unwrap()
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();
    assert!(pages > 20);
    let src = rusqlite::Connection::open_with_flags(
        &backup.path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    assert!(copy_database(&src, &mut s.conn, Some(5)).is_err());
    assert_eq!(counts(&s), before);
    crate::db::quick_check(s.conn()).unwrap();
    // The same store can still be restored normally afterwards.
    drop(src);
    s.restore_backup(Path::new(&backup.path), &env.backups())
        .unwrap();
    assert_eq!(count(&s, "tasks"), 50);
}

// ------------------------------------------------------------------ JSON export / import

fn export_value(s: &Store, path: &Path) -> serde_json::Value {
    s.export_json(path).unwrap();
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn json_export_import_round_trip_and_reimport_skips() {
    let env = Env::new();
    let a = env.store("a");
    seed(&a, 4, "line 1\nline \"2\"");
    let file = env.path("export.json");
    let res = a.export_json(&file).unwrap();
    assert_eq!(res.rows, 4);
    assert_eq!(res.bytes, std::fs::metadata(&file).unwrap().len());
    assert!(no_temp_files(&env.root));
    let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(doc["format"], "slate-export");
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["appVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        doc["tasks"][0]["occurrences"][0]["events"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        doc["tasks"][0]["occurrences"][0]["events"][0]["payload"]["from"],
        "a"
    );
    assert_eq!(doc["tasks"][0]["category"], "Work");

    let mut b = env.store("b");
    let r = b.import_json(&file, &env.backups()).unwrap();
    assert_eq!(
        (
            r.tasks_added,
            r.tasks_skipped,
            r.occurrences_added,
            r.events_added,
            r.categories_added
        ),
        (4, 0, 12, 4 * 3, 1)
    );
    assert!(r.warnings.iter().any(|w| w.contains("settings")));
    assert_eq!(counts(&b), counts(&a));
    assert_eq!(
        list_backups(&env.backups())
            .unwrap()
            .iter()
            .filter(|x| x.kind == BackupKind::Safety)
            .count(),
        1
    );
    assert!(b.meta_get("last_data_change_utc").unwrap().is_some());

    // Exporting the imported store reproduces the same tasks section.
    let again = export_value(&b, &env.path("export2.json"));
    assert_eq!(again["tasks"], doc["tasks"]);
    assert_eq!(again["categories"], doc["categories"]);

    let before = counts(&b);
    let r2 = b.import_json(&file, &env.backups()).unwrap();
    assert_eq!(
        (
            r2.tasks_added,
            r2.tasks_skipped,
            r2.occurrences_added,
            r2.categories_added
        ),
        (0, 4, 0, 0)
    );
    assert_eq!(counts(&b), before);
}

#[test]
fn import_matches_categories_case_insensitively_and_skips_clashing_occurrences() {
    let env = Env::new();
    let a = env.store("a");
    seed(&a, 1, "");
    let file = env.path("e.json");
    let mut doc = export_value(&a, &file);
    doc["categories"][0]["name"] = "WORK".into();
    doc["tasks"][0]["category"] = "work".into();
    // Second occurrence duplicates the first occurrence's uuid -> ignored with a warning.
    let dup = doc["tasks"][0]["occurrences"][0]["uuid"].clone();
    doc["tasks"][0]["occurrences"][1]["uuid"] = dup;
    std::fs::write(&file, serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut b = env.store("b");
    b.create_category("Work", None).unwrap();
    let r = b.import_json(&file, &env.backups()).unwrap();
    assert_eq!(r.categories_added, 0);
    assert_eq!(count(&b, "categories"), 1);
    assert_eq!(r.occurrences_added, 2);
    assert!(r.warnings.iter().any(|w| w.contains("occurrence")));
    let cat: Option<String> = b
        .conn()
        .query_row(
            "SELECT c.name FROM tasks t JOIN categories c ON c.id = t.category_id",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cat.as_deref(), Some("Work"));
}

#[test]
fn import_rejects_bad_files_without_writing() {
    let env = Env::new();
    let a = env.store("a");
    seed(&a, 2, "");
    let good = export_value(&a, &env.path("good.json"));
    let mut b = env.store("b");
    seed(&b, 1, "");
    let before = counts(&b);

    let mut cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "malformed",
            b"{\"format\":\"slate-export\",\"version\":1,".to_vec(),
        ),
        ("not json", b"hello".to_vec()),
        ("binary", vec![0xFF, 0xFE, 0x00, 0x01]),
    ];
    let mut variant = |name: &'static str, f: &dyn Fn(&mut serde_json::Value)| {
        let mut d = good.clone();
        f(&mut d);
        cases.push((name, serde_json::to_vec(&d).unwrap()));
    };
    variant("wrong format", &|d| d["format"] = "other".into());
    variant("future version", &|d| d["version"] = 2.into());
    variant("unknown top-level field", &|d| d["extra"] = 1.into());
    variant("unknown task field", &|d| {
        d["tasks"][0]["script"] = "x".into()
    });
    variant("bad section", &|d| {
        d["tasks"][1]["section"] = "yearly".into()
    });
    variant("bad outcome", &|d| {
        d["tasks"][1]["occurrences"][0]["outcome"] = "done".into()
    });
    variant("bad event kind", &|d| {
        d["tasks"][1]["events"][0]["kind"] = "hacked".into()
    });
    variant("bad date", &|d| {
        d["tasks"][1]["occurrences"][0]["scheduledDate"] = "2026-13-01".into()
    });
    variant("bad instant", &|d| {
        d["tasks"][1]["createdUtc"] = "yesterday".into()
    });
    variant("priority", &|d| d["tasks"][1]["priority"] = 5.into());
    variant("empty title", &|d| d["tasks"][1]["title"] = "".into());
    variant("long title", &|d| {
        d["tasks"][1]["title"] = "t".repeat(501).into()
    });
    variant("long notes", &|d| {
        d["tasks"][1]["notes"] = "n".repeat(10_001).into()
    });
    variant("bad uuid", &|d| {
        d["tasks"][1]["uuid"] = "1; DROP TABLE tasks".into()
    });
    variant("bad timezone", &|d| {
        d["tasks"][1]["occurrences"][0]["timezone"] = "Mars/Base".into()
    });
    variant("bad color", &|d| d["categories"][0]["color"] = "red".into());
    variant("dangling revision", &|d| {
        d["tasks"][1]["occurrences"][0]["revisionEffectiveFrom"] = "2020-01-01".into()
    });
    variant("no revisions", &|d| {
        d["tasks"][1]["revisions"] = serde_json::json!([])
    });
    variant("revision section mismatch", &|d| {
        d["tasks"][1]["revisions"][0]["frequency"] = "weekly".into()
    });
    variant("missing field", &|d| {
        d["tasks"][1].as_object_mut().unwrap().remove("title");
    });
    let sched = |templates: serde_json::Value, weeks: serde_json::Value| serde_json::json!({"templates": templates, "weeks": weeks});
    let tpl = |name: &str, weekday: i64, start: &str| {
        serde_json::json!({"name": name, "isDefault": false,
            "blocks": [{"weekday": weekday, "start": start, "end": "15:00", "label": "Work"}]})
    };
    let week = |monday: &str, date: &str| {
        serde_json::json!({"weekMonday": monday, "template": null,
            "blocks": [{"date": date, "start": "07:00", "end": "15:00", "label": "Work"}]})
    };
    variant("template weekday", &|d| {
        d["schedule"] = sched(
            serde_json::json!([tpl("A", 7, "07:00")]),
            serde_json::json!([]),
        )
    });
    variant("template time", &|d| {
        d["schedule"] = sched(
            serde_json::json!([tpl("A", 1, "7am")]),
            serde_json::json!([]),
        )
    });
    variant("duplicate template", &|d| {
        d["schedule"] = sched(
            serde_json::json!([tpl("A", 1, "07:00"), tpl("a", 2, "07:00")]),
            serde_json::json!([]),
        )
    });
    variant("two defaults", &|d| {
        let mut a = tpl("A", 1, "07:00");
        let mut b = tpl("B", 1, "07:00");
        a["isDefault"] = true.into();
        b["isDefault"] = true.into();
        d["schedule"] = sched(serde_json::json!([a, b]), serde_json::json!([]))
    });
    variant("week not monday", &|d| {
        d["schedule"] = sched(
            serde_json::json!([]),
            serde_json::json!([week("2026-12-08", "2026-12-08")]),
        )
    });
    variant("block outside week", &|d| {
        d["schedule"] = sched(
            serde_json::json!([]),
            serde_json::json!([week("2026-12-07", "2026-12-14")]),
        )
    });
    variant("unknown schedule field", &|d| {
        d["schedule"]["extra"] = 1.into()
    });

    for (name, bytes) in cases {
        let p = env.path("bad.json");
        std::fs::write(&p, bytes).unwrap();
        let err = b.import_json(&p, &env.backups()).expect_err(name);
        assert_eq!(err.code(), "format", "{name}: {err}");
        assert_eq!(counts(&b), before, "{name}");
    }
    assert!(
        list_backups(&env.backups()).unwrap().is_empty(),
        "no safety backup for rejected files"
    );

    // Oversized file (sparse) is rejected before reading.
    let big = env.path("big.json");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MAX_IMPORT_BYTES + 1)
        .unwrap();
    let err = b.import_json(&big, &env.backups()).unwrap_err();
    assert!(err.to_string().contains("too large"));
    assert_eq!(counts(&b), before);
}

#[test]
fn import_rolls_back_on_database_error() {
    let env = Env::new();
    let a = env.store("a");
    seed(&a, 3, "");
    let file = env.path("e.json");
    let mut doc = export_value(&a, &file);
    doc["tasks"][2]["occurrences"][2]["titleSnapshot"] = "boom".into();
    std::fs::write(&file, serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut b = env.store("b");
    b.conn().execute_batch("CREATE TEMP TRIGGER fail_import BEFORE INSERT ON main.occurrences WHEN NEW.title_snapshot = 'boom'
                            BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;").unwrap();
    let before = counts(&b);
    assert!(b.import_json(&file, &env.backups()).is_err());
    assert_eq!(
        counts(&b),
        before,
        "first two tasks must be rolled back too"
    );
}

#[test]
fn in_memory_import_makes_no_backup() {
    let env = Env::new();
    let a = env.store("a");
    seed(&a, 1, "");
    let file = env.path("e.json");
    a.export_json(&file).unwrap();
    let mut m = Store::open_in_memory(env.clock.clone()).unwrap();
    let r = m.import_json(&file, &env.backups()).unwrap();
    assert_eq!(r.tasks_added, 1);
    assert!(!env.backups().exists());
}

// ------------------------------------------------------------------ CSV

#[test]
fn csv_cell_quoting_and_formula_injection() {
    assert_eq!(encode_cell("plain"), "plain");
    assert_eq!(encode_cell("a,b"), "\"a,b\"");
    assert_eq!(encode_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(encode_cell("two\nlines"), "\"two\nlines\"");
    assert_eq!(encode_cell("=1+2"), "'=1+2");
    assert_eq!(encode_cell("+SUM(A1)"), "'+SUM(A1)");
    assert_eq!(encode_cell("-5"), "'-5");
    assert_eq!(encode_cell("@cmd"), "'@cmd");
    assert_eq!(encode_cell("\tx"), "'\tx");
    assert_eq!(encode_cell("\rx"), "\"'\rx\"");
    assert_eq!(
        encode_cell("=HYPERLINK(\"http://x\",\"a,b\")"),
        "\"'=HYPERLINK(\"\"http://x\"\",\"\"a,b\"\")\""
    );
    assert_eq!(encode_cell("a=b"), "a=b");
    assert_eq!(encode_cell(""), "");
}

#[test]
fn csv_export_rows_bom_and_escaping() {
    let env = Env::new();
    let s = env.store("live");
    seed(&s, 2, "=cmd|' /C calc'!A0");
    s.conn()
        .execute(
            "UPDATE occurrences SET title_snapshot = 'Buy milk, eggs' WHERE task_id = 1",
            [],
        )
        .unwrap();
    s.conn().execute("UPDATE occurrences SET skip_reason = '@ill \"really\"' WHERE task_id = 2 AND outcome = 'pending'", []).unwrap();
    let file = env.path("out.csv");
    let res = s.export_csv(&file).unwrap();
    assert_eq!(res.rows, 4, "cancelled occurrences are excluded");
    let raw = std::fs::read(&file).unwrap();
    assert_eq!(&raw[..3], &[0xEF, 0xBB, 0xBF]);
    let text = String::from_utf8(raw[3..].to_vec()).unwrap();
    let lines: Vec<&str> = text.split("\r\n").collect();
    assert_eq!(lines[0], "task,section,frequency,scheduled_date,deadline,status,completed_utc,completed_late,delay_count,skip_reason,priority,category,notes");
    assert_eq!(lines.len(), 6); // header + 4 rows + trailing empty
    assert!(lines[1].starts_with("\"Buy milk, eggs\",daily,daily,2026-12-10,2026-12-10T17:00:00+00:00,completed,2026-12-10T16:00:00Z,false,1,,low,Work,'=cmd|' /C calc'!A0"), "{}", lines[1]);
    assert!(text.contains(",\"'@ill \"\"really\"\"\","));
    assert!(!text.contains("cancelled"));
    assert!(no_temp_files(&env.root));
}

#[test]
fn failed_export_leaves_no_file_and_keeps_existing_target() {
    let env = Env::new();
    let s = env.store("live");
    seed(&s, 1, "");
    let missing = env.path("no-such-dir").join("out.json");
    let err = s.export_json(&missing).unwrap_err();
    assert_eq!(err.code(), "io");
    assert!(!missing.exists());
    // Target is a directory: rename fails, original stays, no temp file left behind.
    let target = env.path("adir");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep"), "k").unwrap();
    assert!(s.export_csv(&target).is_err());
    assert!(target.join("keep").exists());
    assert!(no_temp_files(&env.root));
}

#[test]
fn io_error_codes() {
    assert_eq!(
        CoreError::Io(std::io::Error::from(std::io::ErrorKind::StorageFull)).code(),
        "disk_full"
    );
    #[cfg(unix)]
    assert_eq!(
        CoreError::Io(std::io::Error::from_raw_os_error(28)).code(),
        "disk_full"
    );
    assert_eq!(
        CoreError::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied)).code(),
        "permission"
    );
}

#[test]
fn json_export_import_includes_schedule_and_merges() {
    use crate::models::{BlockInput, WeekSource};
    let blk = |weekday: u8, start: &str, end: &str, label: &str| BlockInput {
        weekday,
        start: start.into(),
        end: end.into(),
        label: label.into(),
        color: Default::default(),
    };
    let day = |s: &str| crate::time::parse_date(s).unwrap();
    let env = Env::new();
    let mut a = env.store("a");
    seed(&a, 1, "");
    let work = a
        .save_template(
            None,
            "Work".into(),
            vec![blk(4, "07:00", "15:00", "Work")],
            true,
        )
        .unwrap();
    a.save_template(
        None,
        "Nights".into(),
        vec![blk(4, "22:00", "06:00", "Night")],
        false,
    )
    .unwrap();
    a.apply_template_to_weeks(day("2026-12-14"), 2, work.id)
        .unwrap();
    a.set_week_blocks(day("2026-12-28"), vec![blk(0, "09:00", "12:00", "Uni")])
        .unwrap();
    let file = env.path("e.json");
    let doc = export_value(&a, &file);
    assert_eq!(doc["schedule"]["templates"].as_array().unwrap().len(), 2);
    assert_eq!(doc["schedule"]["templates"][1]["name"], "Work");
    assert_eq!(doc["schedule"]["templates"][1]["isDefault"], true);
    assert_eq!(doc["schedule"]["weeks"].as_array().unwrap().len(), 3);
    assert_eq!(doc["schedule"]["weeks"][0]["weekMonday"], "2026-12-14");
    assert_eq!(doc["schedule"]["weeks"][0]["template"], "Work");
    assert_eq!(
        doc["schedule"]["weeks"][0]["blocks"][0]["date"],
        "2026-12-18"
    );
    assert!(doc["schedule"]["weeks"][2]["template"].is_null());

    // Target already has a "work" template (kept), its own default and a customised week.
    let mut b = env.store("b");
    let local = b
        .save_template(
            None,
            "work".into(),
            vec![blk(0, "08:00", "09:00", "Mine")],
            true,
        )
        .unwrap();
    b.set_week_blocks(day("2026-12-21"), vec![]).unwrap();
    let r = b.import_json(&file, &env.backups()).unwrap();
    assert_eq!(r.tasks_added, 1);
    assert!(r.warnings.iter().any(|w| w.contains("template")));
    assert!(r.warnings.iter().any(|w| w.contains("week")));
    let ts = b.list_templates().unwrap();
    assert_eq!(ts.len(), 2);
    assert_eq!(ts[0].name, "Nights");
    assert!(!ts[0].is_default, "local default wins");
    assert_eq!(
        (ts[1].id, ts[1].is_default, ts[1].blocks[0].label.as_str()),
        (local.id, true, "Mine")
    );
    let w = b.week_schedule(day("2026-12-14")).unwrap();
    assert_eq!(
        (w.source, w.template_id),
        (WeekSource::Template, Some(local.id))
    );
    assert_eq!(w.blocks[0].label, "Work", "blocks come from the file");
    let kept = b.week_schedule(day("2026-12-21")).unwrap();
    assert_eq!((kept.source, kept.blocks.len()), (WeekSource::Custom, 0));
    let uni = b.week_schedule(day("2026-12-28")).unwrap();
    assert_eq!(
        (uni.source, uni.blocks[0].label.as_str()),
        (WeekSource::Custom, "Uni")
    );

    // Fresh store: the default template is imported as default.
    let mut c = env.store("c");
    c.import_json(&file, &env.backups()).unwrap();
    assert!(c
        .list_templates()
        .unwrap()
        .iter()
        .any(|t| t.name == "Work" && t.is_default));
    assert_eq!(
        export_value(&c, &env.path("c.json"))["schedule"],
        doc["schedule"]
    );

    // Exports written before the schedule existed (no "schedule" key) still import.
    let mut old = doc.clone();
    old.as_object_mut().unwrap().remove("schedule");
    old["schemaVersion"] = 1.into();
    let old_file = env.path("old.json");
    std::fs::write(&old_file, serde_json::to_vec(&old).unwrap()).unwrap();
    let mut d = env.store("d");
    let r = d.import_json(&old_file, &env.backups()).unwrap();
    assert_eq!(r.tasks_added, 1);
    assert!(d.list_templates().unwrap().is_empty());
}

#[test]
fn json_export_import_round_trips_one_off_events() {
    use crate::models::EventColor;
    let day = |s: &str| crate::time::parse_date(s).unwrap();
    let env = Env::new();
    let mut a = env.store("a");
    a.add_event(
        day("2026-12-16"),
        "09:00".into(),
        "12:00".into(),
        "Exam".into(),
        EventColor::Blue,
    )
    .unwrap();
    a.add_event(
        day("2026-12-20"),
        "22:00".into(),
        "02:00".into(),
        "Night out".into(),
        EventColor::Slate,
    )
    .unwrap();
    let file = env.path("e.json");
    let doc = export_value(&a, &file);
    let events = doc["schedule"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["date"], "2026-12-16");
    assert_eq!(events[0]["color"], "blue");

    let mut b = env.store("b");
    b.import_json(&file, &env.backups()).unwrap();
    // Importing the same file again does not double the events.
    b.import_json(&file, &env.backups()).unwrap();
    let got = b
        .commitments_between(day("2026-12-14"), day("2026-12-20"))
        .unwrap();
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|e| e.event_id.is_some()));
    assert_eq!(
        (got[0].label.as_str(), got[0].color),
        ("Exam", EventColor::Blue)
    );
    assert_eq!(
        export_value(&b, &env.path("b.json"))["schedule"]["events"],
        doc["schedule"]["events"]
    );

    // A schedule section without "events" (written before v5) still imports; a bad event is rejected.
    let mut old = doc.clone();
    old["schedule"].as_object_mut().unwrap().remove("events");
    let old_file = env.path("old.json");
    std::fs::write(&old_file, serde_json::to_vec(&old).unwrap()).unwrap();
    env.store("c")
        .import_json(&old_file, &env.backups())
        .unwrap();
    let mut broken = doc.clone();
    broken["schedule"]["events"][0]["date"] = "16/12/2026".into();
    let bad_file = env.path("bad.json");
    std::fs::write(&bad_file, serde_json::to_vec(&broken).unwrap()).unwrap();
    let err = env
        .store("d")
        .import_json(&bad_file, &env.backups())
        .unwrap_err();
    assert!(err.to_string().contains("schedule.events[0]"), "{err}");
}

#[test]
fn notes_are_backed_up_restored_exported_and_imported() {
    use crate::models::{NoteColor, NoteQuery};
    let env = Env::new();
    let mut a = env.store("a");
    let n1 = a.create_note(Some(NoteColor::Green), true).unwrap();
    a.save_note_content(n1.id, "<div>First <b>note</b></div>")
        .unwrap();
    a.set_note_always_on_top(n1.id, true).unwrap();
    let n2 = a.create_note(None, false).unwrap();
    a.save_note_content(n2.id, "archived one").unwrap();
    a.archive_note(n2.id).unwrap();

    // Backups (VACUUM INTO) carry the notes table; restore brings the notes back.
    let backup = a.backup_now(&env.backups(), BackupKind::Manual).unwrap();
    let n3 = a.create_note(None, true).unwrap();
    a.restore_backup(Path::new(&backup.path), &env.backups())
        .unwrap();
    assert_eq!(count(&a, "notes"), 2);
    assert_eq!(a.get_note(n3.id).unwrap_err().code(), "not_found");
    assert_eq!(a.get_note(n1.id).unwrap().content_text, "First note");

    // JSON export.
    let file = env.path("notes.json");
    let doc = export_value(&a, &file);
    let notes = doc["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0]["contentHtml"], "<div>First <b>note</b></div>");
    assert_eq!(notes[0]["color"], "green");
    assert_eq!(notes[0]["alwaysOnTop"], true);
    assert!(notes[0]["archivedUtc"].is_null());
    assert!(notes[1]["archivedUtc"].is_string());

    // Import into a fresh store: notes arrive closed, archive state kept.
    let mut b = env.store("b");
    b.import_json(&file, &env.backups()).unwrap();
    let active = b.list_notes(&NoteQuery::default()).unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].content_text, "First note");
    assert_eq!(active[0].title, "First note");
    assert!(active[0].always_on_top && !active[0].open);
    assert_eq!(active[0].color, NoteColor::Green);
    let archived = b
        .list_notes(&NoteQuery {
            search: None,
            archived: true,
        })
        .unwrap();
    assert_eq!(archived.len(), 1);
    // Importing the same file again skips the notes it already has.
    let r = b.import_json(&file, &env.backups()).unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("note")));
    assert_eq!(count(&b, "notes"), 2);

    // Content is re-sanitised on import; bad colours are rejected without writing.
    let mut evil = doc.clone();
    evil["notes"][0]["contentHtml"] = "<img src=x onerror=alert(1)><b>ok</b>".into();
    evil["notes"][0]["createdUtc"] = "2026-01-01T00:00:00Z".into();
    let evil_file = env.path("evil.json");
    std::fs::write(&evil_file, serde_json::to_vec(&evil).unwrap()).unwrap();
    let mut c = env.store("c");
    c.import_json(&evil_file, &env.backups()).unwrap();
    let html: Vec<String> = c
        .list_notes(&NoteQuery::default())
        .unwrap()
        .into_iter()
        .map(|n| n.content_html)
        .collect();
    assert_eq!(html, vec!["<b>ok</b>".to_string()]);

    let mut bad = doc.clone();
    bad["notes"][0]["color"] = "red".into();
    let bad_file = env.path("bad.json");
    std::fs::write(&bad_file, serde_json::to_vec(&bad).unwrap()).unwrap();
    let mut d = env.store("d");
    assert_eq!(
        d.import_json(&bad_file, &env.backups()).unwrap_err().code(),
        "format"
    );
    assert_eq!(count(&d, "notes"), 0);

    // Exports without a "notes" key (schema v2) still import.
    let mut old = doc.clone();
    old.as_object_mut().unwrap().remove("notes");
    let old_file = env.path("old-notes.json");
    std::fs::write(&old_file, serde_json::to_vec(&old).unwrap()).unwrap();
    let mut e = env.store("e");
    e.import_json(&old_file, &env.backups()).unwrap();
    assert_eq!(count(&e, "notes"), 0);
}
