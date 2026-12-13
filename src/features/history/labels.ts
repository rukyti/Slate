// Human-readable labels for task/occurrence fields shared across master-window views.
import type { Frequency, OccurrenceState, Outcome, Priority, ScheduleSpec, Section, StatusFilter } from "../../types";
import { formatDate } from "../../utils/format";

export const WEEKDAY_SHORT = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
export const WEEKDAY_LONG = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] as const;

export const PRIORITY_LABEL: Record<Priority, string> = { low: "Low", normal: "Normal", high: "High", urgent: "Urgent" };
export const PRIORITY_ORDER: Priority[] = ["low", "normal", "high", "urgent"];
export const SECTION_LABEL: Record<Section, string> = { daily: "Daily", weekly: "Weekly", monthly: "Monthly" };
export const FREQUENCY_LABEL: Record<Frequency, string> = { daily: "Daily", weekly: "Weekly", monthly: "Monthly", once: "One-off" };
export const STATE_LABEL: Record<OccurrenceState, string> = {
  pending: "Pending", overdue: "Overdue", delayed: "Delayed", completed: "Completed",
  skipped: "Skipped", missed: "Missed", cancelled: "Cancelled",
};
export const OUTCOME_LABEL: Record<Outcome, string> = {
  pending: "Pending", completed: "Completed", skipped: "Skipped", missed: "Missed", cancelled: "Cancelled",
};
export const STATUS_VIEW_TITLE: Record<StatusFilter, string> = {
  pending: "Pending", overdue: "Overdue", completed: "Completed", missed: "Missed", delayed: "Delayed", skipped: "Skipped",
};

/** Weekday names from a bitmask (bit0 = Monday). */
export function weekdayList(mask: number): string[] {
  return WEEKDAY_SHORT.filter((_, i) => (mask & (1 << i)) !== 0);
}

export function ordinal(n: number): string {
  const s = n % 100 >= 11 && n % 100 <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th");
  return `${n}${s}`;
}

/** One-line recurrence summary, e.g. "Mon, Wed, Sat" or "Every month on the 31st (last day in shorter months)". */
export function scheduleSummary(s: ScheduleSpec): string {
  const due = s.dueTime ? `, by ${s.dueTime}` : "";
  const days = weekdayList(s.weekdays);
  if (s.frequency === "once" || !s.recurring) {
    const on = s.dueDate ? `, due ${formatDate(s.dueDate, { weekday: true })}` : s.startDate ? ` on ${formatDate(s.startDate, { weekday: true })}` : "";
    return `One-off${on}${due}`;
  }
  switch (s.frequency) {
    case "daily":
      if (s.weekdays === 0 || days.length === 7) return `Every day${due}`;
      if (s.weekdays === 0b0011111) return `Weekdays${due}`;
      if (s.weekdays === 0b1100000) return `Weekends${due}`;
      return `${days.join(", ")}${due}`;
    case "weekly":
      if (days.length === 0) return `Weekly, due by end of week${due}`;
      if (days.length === 1) return `Weekly, due ${days[0]}${due}`;
      return `Weekly on ${days.join(", ")}${due}`;
    case "monthly":
      if (s.lastDayOfMonth) return `Every month on the last day${due}`;
      if (s.monthDay != null) {
        const extra = s.monthDay > 28 ? " (last day in shorter months)" : "";
        return `Every month on the ${ordinal(s.monthDay)}${extra}${due}`;
      }
      return `Monthly, due by end of month${due}`;
  }
  return FREQUENCY_LABEL[s.frequency];
}
