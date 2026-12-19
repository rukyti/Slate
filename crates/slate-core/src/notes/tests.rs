//! Sticky-note tests: sanitiser (including XSS vectors), text/title derivation, CRUD,
//! search, archive/restore/delete rules, tasks from note text and the v2 -> v3 migration.
use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};

use super::sanitize::{decode_entities, sanitize, title_of};
use super::*;
use crate::db::{Store, CURRENT_SCHEMA_VERSION};
use crate::time::FixedClock;
use crate::WindowPosition;

fn at(h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 12, h, m, 0).unwrap()
}
fn setup() -> (Store, Arc<FixedClock>) {
    let clock = Arc::new(FixedClock::new(at(10, 0)));
    let mut s = Store::open_in_memory(clock.clone()).unwrap();
    s.set_timezone_override(Some(chrono_tz::Europe::London));
    (s, clock)
}
fn advance(clock: &FixedClock, mins: i64) {
    clock.advance(Duration::minutes(mins));
}
fn html(s: &str) -> String {
    sanitize(s).html
}
fn text(s: &str) -> String {
    sanitize(s).text
}

// ------------------------------------------------------------------ sanitiser

#[test]
fn allowed_tags_pass_through() {
    let src = "<div><b>a</b><strong>b</strong><i>c</i><em>d</em><u>e</u><s>f</s><strike>g</strike><span>h</span></div><p>p</p><ul><li>x</li></ul><ol><li>y</li></ol>a<br>b";
    assert_eq!(html(src), src);
}

#[test]
fn tag_names_are_case_insensitive_and_normalised() {
    assert_eq!(html("<B>x</B><DIV>y</Div>"), "<b>x</b><div>y</div>");
    assert_eq!(html("a<BR/>b<br />c"), "a<br>b<br>c");
}

#[test]
fn disallowed_tags_dropped_text_kept() {
    assert_eq!(html("<a href=\"https://x\">link</a>"), "link");
    assert_eq!(
        html("<h1>Title</h1><table><tr><td>c</td></tr></table>"),
        "Titlec"
    );
    assert_eq!(html("<font color=red>red</font>"), "red");
    assert_eq!(html("<custom-el>z</custom-el>"), "z");
}

#[test]
fn script_and_style_dropped_with_content() {
    assert_eq!(html("a<script>alert(1)</script>b"), "ab");
    assert_eq!(html("a<SCRIPT type='x'>if (a<b) {}</ScRiPt >b"), "ab");
    assert_eq!(html("a<style>body{color:red}</style>b"), "ab");
    assert_eq!(html("<script>never closed <b>bold</b>"), "");
    // A closing tag with a longer name does not end the script.
    assert_eq!(html("<script>x</scriptx>y</script>z"), "z");
    assert_eq!(html("<script/>alert(1)</script>ok"), "ok");
}

#[test]
fn xss_vectors_are_neutralised() {
    let cases = [
        "<img src=x onerror=alert(1)>",
        "<img src=\"x\" onerror=\"alert(1)\">",
        "<svg onload=alert(1)>",
        "<iframe src=\"javascript:alert(1)\"></iframe>",
        "<a href=\"javascript:alert(1)\">x</a>",
        "<a href=javascript:alert(1)>x</a>",
        "<body onload=alert(1)>",
        "<object data=\"x\"></object>",
        "<math><mtext><table><mglyph><style><img src=x onerror=alert(1)>",
        "<b onclick=\"alert(1)\">x</b>",
        "<div style=\"background:url(javascript:alert(1))\">x</div>",
        "<li data-checked=\"true\" onclick=alert(1)>x</li>",
        "<ul class=\"checklist\" onmouseover=alert(1)>",
        "<img src=x alt=\">\" onerror=alert(1)>",
        "<<script>script>alert(1)<</script>/script>",
        "<scr<script>ipt>alert(1)</script>",
        "<!--<img src=x onerror=alert(1)>-->",
        "<![CDATA[<img src=x onerror=alert(1)>]]>",
        "<?xml <img src=x onerror=alert(1)> ?>",
        "<p title=\"</p><img src=x onerror=alert(1)>\">x</p>",
        "<span/onmouseover=alert(1)>x</span>",
        "<div =\"x\" onclick=alert(1)>x</div>",
        "&lt;img src=x onerror=alert(1)&gt;",
        "&#60;script&#62;alert(1)&#60;/script&#62;",
    ];
    for c in cases {
        let out = html(c);
        let lower = out.to_ascii_lowercase();
        for bad in [
            "<img", "<svg", "<iframe", "<a ", "<script", "<style", "<object", "<body", "<math",
        ] {
            assert!(!lower.contains(bad), "{c:?} -> {out:?} contains {bad}");
        }
        for bad in [
            "onerror=",
            "onclick=",
            "onload=",
            "onmouseover=",
            "href=",
            "style=",
            "src=",
        ] {
            // Attributes may only survive as escaped text, never inside a tag.
            assert!(!in_tag(&lower, bad), "{c:?} -> {out:?} has attribute {bad}");
        }
        // Every '<' in the output starts an allowed tag.
        assert_only_allowed_tags(&out);
    }
}

/// Is `needle` inside a `<...>` tag of `s`?
fn in_tag(s: &str, needle: &str) -> bool {
    let mut inside = false;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '<' => {
                inside = true;
                cur.clear();
            }
            '>' => {
                if inside && cur.contains(needle) {
                    return true;
                }
                inside = false;
            }
            c if inside => cur.push(c),
            _ => {}
        }
    }
    false
}

fn assert_only_allowed_tags(s: &str) {
    let allowed = [
        "div", "p", "br", "b", "strong", "i", "em", "u", "s", "strike", "ul", "ol", "li", "span",
    ];
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        let tag_end = rest[i..].find('>').expect("unterminated tag in output") + i;
        let tag = &rest[i + 1..tag_end];
        let tag = tag.strip_prefix('/').unwrap_or(tag);
        let name = tag.split(' ').next().unwrap();
        assert!(allowed.contains(&name), "unexpected tag {name:?} in {s:?}");
        let attrs = tag[name.len()..].trim();
        assert!(
            attrs.is_empty()
                || attrs == "data-checked=\"true\""
                || attrs == "data-checked=\"false\""
                || attrs == "class=\"checklist\"",
            "unexpected attributes {attrs:?} in {s:?}"
        );
        rest = &rest[tag_end + 1..];
    }
}

#[test]
fn attributes_are_stripped_except_the_allowlist() {
    assert_eq!(
        html("<div class=\"x\" id=\"y\" style=\"color:red\">a</div>"),
        "<div>a</div>"
    );
    assert_eq!(
        html("<ul class=\"checklist\"><li data-checked=\"true\">a</li><li data-checked='false'>b</li><li data-checked=maybe>c</li></ul>"),
        "<ul class=\"checklist\"><li data-checked=\"true\">a</li><li data-checked=\"false\">b</li><li>c</li></ul>"
    );
    // Extra classes are dropped; class on other tags is dropped; data-checked only on li.
    assert_eq!(
        html("<ul class=\"foo checklist bar\"><li>a</li></ul>"),
        "<ul class=\"checklist\"><li>a</li></ul>"
    );
    assert_eq!(
        html("<ol class=\"checklist\"><li>a</li></ol>"),
        "<ol><li>a</li></ol>"
    );
    assert_eq!(
        html("<ul class=\"other\"><li>a</li></ul>"),
        "<ul><li>a</li></ul>"
    );
    assert_eq!(
        html("<span data-checked=\"true\">a</span>"),
        "<span>a</span>"
    );
    assert_eq!(
        html("<li DATA-CHECKED=\"TRUE\">a</li>"),
        "<li data-checked=\"true\">a</li>"
    );
    // Values cannot break out.
    assert_eq!(
        html("<li data-checked=\"true\\\" onclick=\\\"x\">a</li>"),
        "<li>a</li>"
    );
}

#[test]
fn nested_lists_and_balancing() {
    let src = "<ul><li>a<ul><li>b<ol><li>c</li></ol></li></ul></li><li>d</li></ul>";
    assert_eq!(html(src), src);
    // Unclosed tags are closed at the end, in order.
    assert_eq!(html("<b><i>x"), "<b><i>x</i></b>");
    // A mismatched end tag closes the inner elements first.
    assert_eq!(html("<b><i>x</b>y</i>"), "<b><i>x</i></b>y");
    // Stray end tags are dropped.
    assert_eq!(html("</div>a</li>"), "a");
    // End tags of dropped elements do not close allowed ones.
    assert_eq!(html("<b>a</a>b</b>"), "<b>ab</b>");
}

#[test]
fn deep_nesting_is_flattened() {
    let src = "<div>".repeat(500) + "x" + &"</div>".repeat(500);
    let out = html(&src);
    assert_eq!(out.matches("<div>").count(), 64);
    assert_eq!(out.matches("</div>").count(), 64);
    assert!(out.contains('x'));
}

#[test]
fn stray_markup_characters_are_escaped() {
    assert_eq!(html("a < b > c & d"), "a &lt; b &gt; c &amp; d");
    assert_eq!(html("1<2"), "1&lt;2");
    assert_eq!(html("<3 you"), "&lt;3 you");
    assert_eq!(html("x </ y"), "x &lt;/ y");
    // Unterminated tag at the end is dropped (browsers do the same).
    assert_eq!(html("ok<b class=\"x"), "ok");
    assert_eq!(html("ok<b"), "ok");
}

#[test]
fn entities_are_decoded_and_re_escaped() {
    assert_eq!(
        html("&amp; &lt; &gt; &quot; &#39; &apos; &nbsp;x"),
        "&amp; &lt; &gt; \" ' ' &nbsp;x"
    );
    assert_eq!(html("&#x41;&#66;&#x1F600;"), "AB\u{1F600}");
    // Unknown / malformed references are kept as literal text.
    assert_eq!(
        html("&copy; &bogus &#xZZ; &;"),
        "&amp;copy; &amp;bogus &amp;#xZZ; &amp;;"
    );
    assert_eq!(decode_entities("&#0;&#x110000;"), "\u{fffd}\u{fffd}");
    assert_eq!(decode_entities("a\0b"), "ab");
    // Multi-byte text right after '&' must not split a character.
    assert_eq!(decode_entities("&ééééééééé"), "&ééééééééé");
    // Idempotent.
    let once = html("<b>a &amp;&lt;x&gt;</b> &nbsp; <li data-checked=\"true\">t</li>");
    assert_eq!(html(&once), once);
}

#[test]
fn comments_and_doctypes_dropped() {
    assert_eq!(html("a<!-- hidden -->b<!DOCTYPE html>c<?php x ?>d"), "abcd");
    assert_eq!(html("a<!-- never closed"), "a");
}

#[test]
fn text_projection_uses_newlines_for_blocks() {
    assert_eq!(text("<div>one</div><div>two</div>"), "one\ntwo");
    assert_eq!(text("a<br>b<br><br>c"), "a\nb\n\nc");
    assert_eq!(text("<div>a</div><div><br></div><div>b</div>"), "a\n\nb");
    assert_eq!(text("<div>a<br></div>"), "a");
    assert_eq!(text("<p>x</p><p>y</p>"), "x\ny");
    assert_eq!(
        text("<ul class=\"checklist\"><li data-checked=\"true\">milk</li><li>eggs</li></ul>after"),
        "milk\neggs\nafter"
    );
    assert_eq!(text("<b>bold</b> and <i>it</i>"), "bold and it");
    assert_eq!(
        text("a&nbsp;&amp;&nbsp;b &lt;tag&gt; &quot;q&quot; &#39;s"),
        "a & b <tag> \"q\" 's"
    );
    assert_eq!(text("<script>x</script>   "), "");
    assert_eq!(text("<br><br><br>a<br><br><br><br>b"), "a\n\nb");
}

#[test]
fn title_is_first_non_empty_line_cut_to_80() {
    assert_eq!(title_of("\n  \n  Hello world  \nsecond", 80), "Hello world");
    assert_eq!(title_of("", 80), "");
    let long = "é".repeat(100);
    assert_eq!(title_of(&long, 80).chars().count(), 80);
}

#[test]
fn labels_round_trip() {
    assert_eq!(note_label(42), "note-42");
    assert_eq!(note_id_from_label("note-42"), Some(42));
    for bad in [
        "note-",
        "note-0",
        "note--1",
        "note-1a",
        "note-+1",
        "widget",
        "note-99999999999999999999",
    ] {
        assert_eq!(note_id_from_label(bad), None, "{bad}");
    }
}

// ------------------------------------------------------------------ store

#[test]
fn create_defaults_and_get() {
    let (mut s, _) = setup();
    let n = s.create_note(None, true).unwrap();
    // The note colour in Appearance settings.
    assert_eq!(n.color, NoteColor::Yellow);
    assert!(!n.tasks_open); // New notes start with their task section folded.
    assert!(n.open);
    assert!(!n.archived && n.archived_at.is_none() && !n.always_on_top);
    assert_eq!(
        (
            n.title.as_str(),
            n.content_html.as_str(),
            n.content_text.as_str()
        ),
        ("", "", "")
    );
    assert_eq!(n.created_at, "2026-12-12T10:00:00Z");
    let y = s.create_note(Some(NoteColor::Yellow), false).unwrap();
    assert_eq!(y.color, NoteColor::Yellow);
    assert!(!y.open);
    assert_eq!(s.get_note(n.id).unwrap().id, n.id);
    assert_eq!(s.get_note(9999).unwrap_err().code(), "not_found");
}

#[test]
fn save_content_sanitises_and_derives_text_and_title() {
    let (mut s, clock) = setup();
    let n = s.create_note(None, true).unwrap();
    advance(&clock, 5);
    let (saved, changed) = s
        .save_note_content(
            n.id,
            "<div>Shopping <b onclick=x>list</b></div><img src=x onerror=alert(1)><ul class=\"checklist\"><li data-checked=\"true\">milk &amp; eggs</li></ul><script>bad()</script>",
        )
        .unwrap();
    assert!(changed);
    assert_eq!(
        saved.content_html,
        "<div>Shopping <b>list</b></div><ul class=\"checklist\"><li data-checked=\"true\">milk &amp; eggs</li></ul>"
    );
    assert_eq!(saved.content_text, "Shopping list\nmilk & eggs");
    assert_eq!(saved.title, "Shopping list");
    assert_eq!(saved.updated_at, "2026-12-12T10:05:00Z");
    // Saving the same content again changes nothing (updated_at kept).
    advance(&clock, 5);
    let (again, changed) = s.save_note_content(n.id, &saved.content_html).unwrap();
    assert!(!changed);
    assert_eq!(again.updated_at, "2026-12-12T10:05:00Z");
    assert_eq!(s.get_note(n.id).unwrap().content_html, saved.content_html);
    assert_eq!(
        s.save_note_content(777, "x").unwrap_err().code(),
        "not_found"
    );
}

#[test]
fn long_title_is_cut() {
    let (mut s, _) = setup();
    let n = s.create_note(None, true).unwrap();
    let (saved, _) = s.save_note_content(n.id, &"x".repeat(300)).unwrap();
    assert_eq!(saved.title.chars().count(), MAX_NOTE_TITLE);
    assert_eq!(saved.content_text.len(), 300);
}

#[test]
fn content_size_limit() {
    let (mut s, _) = setup();
    let n = s.create_note(None, true).unwrap();
    let ok = "a".repeat(MAX_NOTE_HTML_BYTES);
    assert!(s.save_note_content(n.id, &ok).is_ok());
    let too_big = "a".repeat(MAX_NOTE_HTML_BYTES + 1);
    assert_eq!(
        s.save_note_content(n.id, &too_big).unwrap_err().code(),
        "invalid"
    );
    // Within the input limit but larger once escaped.
    let grows = "<".repeat(MAX_NOTE_HTML_BYTES / 2);
    assert_eq!(
        s.save_note_content(n.id, &grows).unwrap_err().code(),
        "invalid"
    );
    assert_eq!(
        s.get_note(n.id).unwrap().content_html.len(),
        MAX_NOTE_HTML_BYTES
    );
}

#[test]
fn colour_and_always_on_top() {
    let (mut s, clock) = setup();
    let n = s.create_note(None, true).unwrap();
    advance(&clock, 1);
    let c = s.set_note_color(n.id, NoteColor::Green).unwrap();
    assert_eq!(c.color, NoteColor::Green);
    assert_eq!(c.updated_at, "2026-12-12T10:01:00Z");
    advance(&clock, 1);
    // Same colour: not an edit.
    let same = s.set_note_color(n.id, NoteColor::Green).unwrap();
    assert_eq!(same.updated_at, "2026-12-12T10:01:00Z");
    let t = s.set_note_always_on_top(n.id, true).unwrap();
    assert!(t.always_on_top);
    assert_eq!(t.updated_at, "2026-12-12T10:01:00Z");
    assert!(!s.set_note_always_on_top(n.id, false).unwrap().always_on_top);
    assert_eq!(
        s.set_note_color(99, NoteColor::Blue).unwrap_err().code(),
        "not_found"
    );
    assert_eq!(
        s.set_note_always_on_top(99, true).unwrap_err().code(),
        "not_found"
    );
}

#[test]
fn list_orders_by_updated_and_filters_archive() {
    let (mut s, clock) = setup();
    let a = s.create_note(None, false).unwrap();
    advance(&clock, 1);
    let b = s.create_note(None, false).unwrap();
    advance(&clock, 1);
    let c = s.create_note(None, false).unwrap();
    advance(&clock, 1);
    s.save_note_content(a.id, "edited").unwrap();
    let ids: Vec<_> = s
        .list_notes(&NoteQuery::default())
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(ids, vec![a.id, c.id, b.id]);
    s.archive_note(c.id).unwrap();
    let active: Vec<_> = s
        .list_notes(&NoteQuery::default())
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(active, vec![a.id, b.id]);
    let archived = s
        .list_notes(&NoteQuery {
            search: None,
            archived: true,
        })
        .unwrap();
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].id, c.id);
    assert!(archived[0].archived);
}

#[test]
fn search_is_case_insensitive_substring_on_text() {
    let (mut s, _) = setup();
    let a = s.create_note(None, false).unwrap();
    s.save_note_content(a.id, "<b>Grocery</b> list: Äpfel")
        .unwrap();
    let b = s.create_note(None, false).unwrap();
    s.save_note_content(b.id, "<div>meeting notes</div>")
        .unwrap();
    let q = |t: &str| NoteQuery {
        search: Some(t.into()),
        archived: false,
    };
    let ids = |v: Vec<Note>| v.into_iter().map(|n| n.id).collect::<Vec<_>>();
    assert_eq!(ids(s.list_notes(&q("grocery")).unwrap()), vec![a.id]);
    assert_eq!(ids(s.list_notes(&q("LIST")).unwrap()), vec![a.id]);
    assert_eq!(ids(s.list_notes(&q("äPFEL")).unwrap()), vec![a.id]);
    assert_eq!(ids(s.list_notes(&q("  NOTES ")).unwrap()), vec![b.id]);
    // Markup is not searchable.
    assert!(s.list_notes(&q("<b>")).unwrap().is_empty());
    assert!(s.list_notes(&q("div")).unwrap().is_empty());
    // Blank search lists everything.
    assert_eq!(s.list_notes(&q("   ")).unwrap().len(), 2);
    // Archived notes only show in the archive search.
    s.archive_note(a.id).unwrap();
    assert!(s.list_notes(&q("grocery")).unwrap().is_empty());
    assert_eq!(
        ids(s
            .list_notes(&NoteQuery {
                search: Some("grocery".into()),
                archived: true
            })
            .unwrap()),
        vec![a.id]
    );
}

#[test]
fn open_close_and_reopen_list() {
    let (mut s, _) = setup();
    let a = s.create_note(None, true).unwrap();
    let b = s.create_note(None, false).unwrap();
    let c = s.create_note(None, true).unwrap();
    s.archive_note(c.id).unwrap();
    let reopen: Vec<_> = s
        .notes_to_reopen()
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(reopen, vec![a.id]);
    assert!(s.set_note_open(b.id, true).unwrap().open);
    assert!(!s.set_note_open(a.id, false).unwrap().open);
    let reopen: Vec<_> = s
        .notes_to_reopen()
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(reopen, vec![b.id]);
    // Archived notes cannot be opened; closing them is fine.
    assert_eq!(s.set_note_open(c.id, true).unwrap_err().code(), "invalid");
    assert!(!s.set_note_open(c.id, false).unwrap().open);
    assert_eq!(s.set_note_open(1234, true).unwrap_err().code(), "not_found");
}

#[test]
fn archive_restore_delete_rules() {
    let (mut s, clock) = setup();
    let n = s.create_note(Some(NoteColor::Pink), true).unwrap();
    s.save_note_content(n.id, "keep me").unwrap();
    let pos = WindowPosition {
        x: 10,
        y: 20,
        width: 300,
        height: 320,
        monitor_name: None,
        scale_factor: 1.0,
    };
    s.save_window_position(&note_label(n.id), &pos).unwrap();
    s.save_window_position("widget", &pos).unwrap();

    advance(&clock, 3);
    let a = s.archive_note(n.id).unwrap();
    assert!(a.archived && !a.open);
    assert_eq!(a.archived_at.as_deref(), Some("2026-12-12T10:03:00Z"));
    // Archiving twice keeps the first timestamp.
    advance(&clock, 3);
    assert_eq!(
        s.archive_note(n.id).unwrap().archived_at.as_deref(),
        Some("2026-12-12T10:03:00Z")
    );

    let r = s.restore_note(n.id).unwrap();
    assert!(!r.archived && !r.open && r.archived_at.is_none());
    assert_eq!(r.content_text, "keep me");
    assert_eq!(r.color, NoteColor::Pink);
    // Restoring an active note is a no-op.
    assert!(!s.restore_note(n.id).unwrap().archived);

    s.archive_note(n.id).unwrap();
    s.delete_note(n.id).unwrap();
    assert_eq!(s.get_note(n.id).unwrap_err().code(), "not_found");
    assert!(s.window_position(&note_label(n.id)).unwrap().is_none());
    assert!(s.window_position("widget").unwrap().is_some());
    assert_eq!(s.delete_note(n.id).unwrap_err().code(), "not_found");
    assert_eq!(s.archive_note(n.id).unwrap_err().code(), "not_found");
    assert_eq!(s.restore_note(n.id).unwrap_err().code(), "not_found");

    // Ids are never reused after a delete.
    let next = s.create_note(None, false).unwrap();
    assert!(next.id > n.id);
}

#[test]
fn note_text_to_task_creates_one_off_task() {
    let (mut s, _) = setup();
    let n = s.create_note(None, true).unwrap();
    let t = s
        .note_text_to_task(n.id, "  Buy\n milk \t and   eggs  ", Section::Weekly)
        .unwrap();
    assert_eq!(t.title, "Buy milk and eggs");
    assert_eq!(t.section, Section::Weekly);
    assert_eq!(t.schedule.frequency, Frequency::Once);
    assert!(!t.schedule.recurring);
    assert_eq!(t.schedule.due_date, None);
    assert_eq!(t.priority, Priority::Normal);
    assert_eq!(s.get_task(t.id).unwrap().title, "Buy milk and eggs");

    let long = "word ".repeat(100);
    let t = s.note_text_to_task(n.id, &long, Section::Daily).unwrap();
    assert_eq!(t.title.chars().count(), 199); // 200 chars, trailing space trimmed
    assert!(!t.title.ends_with(' '));

    assert_eq!(
        s.note_text_to_task(n.id, " \n\t ", Section::Daily)
            .unwrap_err()
            .code(),
        "invalid"
    );
    assert_eq!(
        s.note_text_to_task(999, "x", Section::Daily)
            .unwrap_err()
            .code(),
        "not_found"
    );
    assert_eq!(
        task_title_from_text(&"é".repeat(300))
            .unwrap()
            .chars()
            .count(),
        200
    );
}

#[test]
fn fresh_database_is_current_version() {
    let (s, _) = setup();
    assert_eq!(s.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);
    assert_eq!(CURRENT_SCHEMA_VERSION, 7);
}

#[test]
fn task_section_state_is_kept_per_note() {
    let (mut s, clock) = setup();
    let n = s.create_note(None, true).unwrap();
    assert!(!n.tasks_open);
    advance(&clock, 1);
    let c = s.set_note_tasks_open(n.id, true).unwrap();
    assert!(c.tasks_open);
    // View state, not an edit.
    assert_eq!(c.updated_at, n.updated_at);
    assert!(s.get_note(n.id).unwrap().tasks_open);
    assert!(!s.set_note_tasks_open(n.id, false).unwrap().tasks_open);
    assert_eq!(
        s.set_note_tasks_open(99, true).unwrap_err().code(),
        "not_found"
    );
}

#[test]
fn new_notes_take_the_colour_from_settings() {
    let (mut s, _) = setup();
    assert_eq!(s.create_note(None, true).unwrap().color, NoteColor::Yellow);
    let mut st = s.settings().clone();
    st.appearance.note_color = NoteColor::Green;
    s.save_settings(st).unwrap();
    assert_eq!(s.create_note(None, true).unwrap().color, NoteColor::Green);
    assert_eq!(
        s.create_note(Some(NoteColor::Pink), true).unwrap().color,
        NoteColor::Pink
    );
}

#[test]
fn widget_text_note_is_created_on_first_save() {
    let (mut s, _) = setup();
    assert!(s.widget_note().unwrap().is_none());
    // Nothing written yet: nothing is created.
    assert_eq!(s.save_widget_note("").unwrap_err().code(), "invalid");
    assert!(s.list_notes(&NoteQuery::default()).unwrap().is_empty());

    let (n, changed, created) = s.save_widget_note("<div>Pack bag</div>").unwrap();
    assert!(changed && created);
    assert!(!n.open);
    assert_eq!(n.content_text, "Pack bag");
    assert_eq!(s.settings().widget.note_id, Some(n.id));
    assert_eq!(s.widget_note().unwrap().unwrap().id, n.id);

    let (m, changed, created) = s
        .save_widget_note("<div>Pack bag</div><div>Charger</div>")
        .unwrap();
    assert!(changed && !created);
    assert_eq!(m.id, n.id);
    let (_, changed, _) = s
        .save_widget_note("<div>Pack bag</div><div>Charger</div>")
        .unwrap();
    assert!(!changed);
    // Clearing the text keeps the note.
    assert_eq!(s.save_widget_note("").unwrap().0.content_html, "");

    // Archived from the library: the sticky starts a new note next time.
    s.archive_note(n.id).unwrap();
    assert!(s.widget_note().unwrap().is_none());
    let (fresh, _, created) = s.save_widget_note("<div>New</div>").unwrap();
    assert!(created && fresh.id != n.id);
    assert_eq!(s.settings().widget.note_id, Some(fresh.id));
}

#[test]
fn sticky_without_a_note_takes_the_latest_closed_one() {
    let (mut s, _) = setup();
    assert!(s.take_widget_note().unwrap().is_none());
    let empty = s.create_note(None, false).unwrap();
    let open = s.create_note(None, true).unwrap();
    s.save_note_content(open.id, "<div>On the desktop</div>")
        .unwrap();
    assert!(
        s.take_widget_note().unwrap().is_none(),
        "{} is empty",
        empty.id
    );

    let closed = s.create_note(None, false).unwrap();
    s.save_note_content(closed.id, "<div>Accessibility</div>")
        .unwrap();
    assert_eq!(s.take_widget_note().unwrap().unwrap().id, closed.id);
    assert_eq!(s.settings().widget.note_id, Some(closed.id));
    // Kept from then on.
    s.save_note_content(open.id, "<div>Edited later</div>")
        .unwrap();
    s.set_note_open(open.id, false).unwrap();
    assert_eq!(s.take_widget_note().unwrap().unwrap().id, closed.id);
}

#[test]
fn migrates_v4_notes_to_task_sections() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slate.sqlite3");
    let clock = Arc::new(FixedClock::new(at(10, 0)));
    let id = {
        let mut s = Store::open_with_clock(&path, clock.clone()).unwrap();
        let n = s.create_note(None, true).unwrap();
        s.conn()
            .execute_batch(
                "DROP INDEX idx_occ_resolved; ALTER TABLE notes DROP COLUMN tasks_open; DROP TABLE schedule_events; DELETE FROM schema_migrations WHERE version >= 5; PRAGMA user_version = 4;",
            )
            .unwrap();
        n.id
    };
    let mut s = Store::open_with_clock(&path, clock).unwrap();
    assert_eq!(s.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);
    assert!(s.get_note(id).unwrap().tasks_open);
    assert!(!s.set_note_tasks_open(id, false).unwrap().tasks_open);
}

#[test]
fn migrates_v2_database_to_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slate.sqlite3");
    let clock = Arc::new(FixedClock::new(at(10, 0)));
    let task_id = {
        let mut s = Store::open_with_clock(&path, clock.clone()).unwrap();
        s.set_timezone_override(Some(chrono_tz::Europe::London));
        let n = s.create_note(None, true).unwrap();
        let t = s
            .note_text_to_task(n.id, "Existing task", Section::Daily)
            .unwrap();
        // Turn the file back into a v2 database.
        s.conn()
            .execute_batch(
                "DROP INDEX idx_occ_resolved; DROP TABLE schedule_events; DROP TABLE notes; ALTER TABLE template_blocks DROP COLUMN color; ALTER TABLE week_blocks DROP COLUMN color; DELETE FROM schema_migrations WHERE version >= 3; PRAGMA user_version = 2;",
            )
            .unwrap();
        t.id
    };
    let mut s = Store::open_with_clock(&path, clock).unwrap();
    s.set_timezone_override(Some(chrono_tz::Europe::London));
    assert_eq!(s.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);
    assert_eq!(s.get_task(task_id).unwrap().title, "Existing task");
    assert!(s.list_notes(&NoteQuery::default()).unwrap().is_empty());
    let n = s.create_note(Some(NoteColor::Blue), true).unwrap();
    assert_eq!(s.get_note(n.id).unwrap().color, NoteColor::Blue);
    let applied: i64 = s
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version = 3 AND name = 'notes'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(applied, 1);
}

#[test]
fn active_notes_can_be_deleted() {
    let (mut s, _) = setup();
    let n = s.create_note(None, true).unwrap();
    s.delete_note(n.id).unwrap();
    assert_eq!(s.get_note(n.id).unwrap_err().code(), "not_found");
}
