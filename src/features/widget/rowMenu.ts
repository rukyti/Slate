// Context menu entries for a widget row.
import type { MenuEntry } from "../../components/menu/menu.svelte";
import type { Occurrence, Priority } from "../../types";
import { PRIORITIES, PRIORITY_LABELS } from "../tasks/editorModel";

export type QuickDelay = "one_hour" | "three_hours" | "tomorrow" | "next_week";

export interface RowActions {
  edit(o: Occurrence): void;
  toggle(o: Occurrence): void;
  delay(o: Occurrence, kind: QuickDelay): void;
  delayCustom(o: Occurrence): void;
  skip(o: Occurrence): void;
  unskip(o: Occurrence): void;
  setPriority(o: Occurrence, p: Priority): void;
  duplicate(o: Occurrence): void;
  archive(o: Occurrence): void;
  remove(o: Occurrence): void;
}

export function rowMenu(o: Occurrence, a: RowActions): MenuEntry[] {
  const completed = o.state === "completed";
  const skipped = o.state === "skipped";
  const actionable = !completed && !skipped && o.state !== "missed" && o.state !== "cancelled";
  return [
    { text: "Edit task", action: () => a.edit(o) },
    { text: completed ? "Mark incomplete" : "Mark complete", enabled: completed || !skipped, action: () => a.toggle(o) },
    {
      text: "Delay",
      enabled: actionable,
      items: [
        { text: "1 hour", action: () => a.delay(o, "one_hour") },
        { text: "3 hours", action: () => a.delay(o, "three_hours") },
        { text: "Tomorrow", action: () => a.delay(o, "tomorrow") },
        { text: "Next week", action: () => a.delay(o, "next_week") },
        "separator",
        { text: "Custom…", action: () => a.delayCustom(o) },
      ],
    },
    skipped
      ? { text: "Unskip", action: () => a.unskip(o) }
      : { text: "Skip…", enabled: actionable, action: () => a.skip(o) },
    {
      text: "Change priority",
      items: PRIORITIES.map((p) => ({ text: PRIORITY_LABELS[p], checked: o.priority === p, action: () => a.setPriority(o, p) })),
    },
    "separator",
    { text: "Duplicate", action: () => a.duplicate(o) },
    { text: "Archive", action: () => a.archive(o) },
    { text: "Delete…", action: () => a.remove(o) },
  ];
}
