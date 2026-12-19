//! Widget view assembly.
use rusqlite::params;

use crate::db::Store;
use crate::error::CoreResult;
use crate::models::{
    CompletedOrdering, OccurrenceState, Outcome, Section, TodayProgress, WidgetSection, WidgetView,
};
use crate::schedule::Planner;
use crate::time::{fmt_date, fmt_utc};

use super::common::Env;
use super::rows::{map_occurrence, OCC_SELECT};

/// Ids for the widget, one indexed branch each. A period is at most 31 days, so the
/// scheduled date bound only narrows the scan.
pub(crate) const WIDGET_IDS_SQL: &str = "
    SELECT id FROM occurrences WHERE scheduled_date > date(?2, '-31 days')
        AND period_start <= ?2 AND period_end > ?2 AND outcome NOT IN ('missed', 'cancelled')
    UNION ALL SELECT id FROM occurrences WHERE outcome = 'pending' AND period_end <= ?2
    UNION ALL SELECT id FROM occurrences WHERE resolved_utc >= ?3 AND period_end <= ?2
        AND +outcome IN ('completed', 'skipped')";

impl Store {
    fn widget_section(&self, env: &Env, section: Section) -> CoreResult<WidgetSection> {
        let (ps, pe) = env.ctx.period_of(section, env.today);
        let today = fmt_date(env.today);
        let now = fmt_utc(env.now);
        let day_start = fmt_utc(env.ctx.day_start(env.today));
        // Current period (except missed/cancelled), earlier periods still pending, and earlier
        // periods resolved today (so a just-ticked carried item stays visible until rollover).
        let sql = format!(
            "{OCC_SELECT}
            WHERE o.section = ?1 AND t.archived_utc IS NULL AND o.id IN ({WIDGET_IDS_SQL})
            ORDER BY t.display_order, o.scheduled_date, o.id"
        );
        let mut st = self.conn.prepare_cached(&sql)?;
        let rows = st.query_map(params![section.as_str(), today, day_start], |r| {
            map_occurrence(r, env.now, env.today)
        })?;
        let mut items = Vec::new();
        let mut overdue = Vec::new();
        for occ in rows {
            let occ = occ?;
            if occ.outcome == Outcome::Pending && fmt_utc(occ.actionable_until_utc) <= now {
                overdue.push(occ);
            } else {
                items.push(occ);
            }
        }
        if self.settings().tasks.completed_ordering == CompletedOrdering::Bottom {
            items.sort_by_key(|o| {
                matches!(
                    o.state,
                    OccurrenceState::Completed | OccurrenceState::Skipped
                )
            });
        }
        let current: Vec<_> = items.iter().filter(|o| !o.from_earlier_period).collect();
        let total = current
            .iter()
            .filter(|o| !matches!(o.outcome, Outcome::Skipped | Outcome::Cancelled))
            .count() as u32;
        let completed = current
            .iter()
            .filter(|o| o.outcome == Outcome::Completed)
            .count() as u32;
        Ok(WidgetSection {
            section,
            items,
            overdue,
            completed,
            total,
            period_start: ps,
            period_end: pe,
        })
    }

    pub fn widget_view(&self) -> CoreResult<WidgetView> {
        let env = self.env();
        let mut sections = Section::ALL
            .iter()
            .map(|s| self.widget_section(&env, *s))
            .collect::<CoreResult<Vec<_>>>()?;
        // One planner for the whole view: each schedule week is loaded at most once.
        let mut planner = Planner::new(&self.conn, env.ctx)?;
        for s in &mut sections {
            self.fill_conflicts(&mut planner, &mut s.items)?;
            self.fill_conflicts(&mut planner, &mut s.overdue)?;
        }
        Ok(WidgetView {
            // Commitments starting on the calendar date of the current productivity day.
            commitments_today: planner.blocks_during(env.today)?,
            productivity_date: env.today,
            generated_utc: env.now,
            sections,
        })
    }

    pub fn today_progress(&self) -> CoreResult<TodayProgress> {
        let env = self.env();
        let s = self.widget_section(&env, Section::Daily)?;
        Ok(TodayProgress {
            productivity_date: env.today,
            completed: s.completed,
            total: s.total,
        })
    }
}
