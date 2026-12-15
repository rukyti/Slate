//! Validation/normalisation of user settings (frontend input is never trusted).
use crate::error::{CoreError, CoreResult};
use crate::models::Settings;
use crate::time::validate_hhmm;

pub fn validate(mut s: Settings) -> CoreResult<Settings> {
    validate_hhmm(&s.general.daily_reset_time, "daily reset time")?;
    if s.general.week_start > 6 {
        return Err(CoreError::invalid("week start must be 0-6"));
    }
    if !s.appearance.widget_opacity.is_finite() {
        s.appearance.widget_opacity = 1.0;
    }
    s.appearance.widget_opacity = s.appearance.widget_opacity.clamp(0.35, 1.0);
    validate_hhmm(&s.notifications.daily_summary_time, "daily summary time")?;
    validate_hhmm(&s.notifications.quiet_start, "quiet hours start")?;
    validate_hhmm(&s.notifications.quiet_end, "quiet hours end")?;
    s.notifications.deadline_lead_minutes = s.notifications.deadline_lead_minutes.clamp(1, 24 * 60);
    s.data.backup_retention = s.data.backup_retention.clamp(1, 90);
    s.widget.collapsed_sections.sort_by_key(|x| x.as_str());
    s.widget.collapsed_sections.dedup();
    for acc in [
        &mut s.shortcuts.quick_add,
        &mut s.shortcuts.open_master,
        &mut s.shortcuts.toggle_widget,
    ] {
        if let Some(a) = acc {
            let t = a.trim().to_string();
            if t.is_empty() {
                *acc = None
            } else if t.len() > 64 {
                return Err(CoreError::invalid("shortcut too long"));
            } else {
                *a = t
            }
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_reset_time_and_clamps() {
        let mut s = Settings::default();
        s.general.daily_reset_time = "25:00".into();
        assert!(validate(s.clone()).is_err());
        s.general.daily_reset_time = "04:00".into();
        s.appearance.widget_opacity = 0.0;
        s.data.backup_retention = 0;
        let v = validate(s).unwrap();
        assert_eq!(v.appearance.widget_opacity, 0.35);
        assert_eq!(v.data.backup_retention, 1);
    }

    #[test]
    fn reads_the_old_widget_colour_names() {
        use crate::models::{ContrastMode, NoteColor, NoteStyle};
        for (old, new) in [
            ("classic_yellow", NoteColor::Yellow),
            ("soft_sage", NoteColor::Green),
            ("dusty_blue", NoteColor::Blue),
            ("soft_pink", NoteColor::Pink),
            ("warm_white", NoteColor::Purple),
            ("graphite", NoteColor::Grey),
        ] {
            let json = format!(r#"{{"appearance":{{"theme":"dark","widgetColor":"{old}"}}}}"#);
            let s: Settings = serde_json::from_str(&json).unwrap();
            assert_eq!(s.appearance.note_color, new, "{old}");
            assert_eq!(s.appearance.theme, crate::models::ThemeMode::Dark);
            assert_eq!(s.appearance.note_style, NoteStyle::Dark);
            assert_eq!(s.appearance.high_contrast, ContrastMode::System);
            assert!(s.widget.tasks_open);
            assert_eq!(s.widget.note_id, None);
        }
        let out = serde_json::to_string(&Settings::default()).unwrap();
        assert!(out.contains(r#""noteColor":"yellow""#) && !out.contains("widgetColor"));
        let back: Settings = serde_json::from_str(&out).unwrap();
        assert_eq!(back, Settings::default());
    }
}
