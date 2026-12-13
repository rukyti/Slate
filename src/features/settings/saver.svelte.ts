// Auto-save helper for settings sections: persists one change at a time through the
// shared settings store, keeps a per-field inline error (validation errors from Rust) and
// remembers when the last change was saved (the "✓ SAVED 14:32" indicator).
import { settings } from "../../stores/settings.svelte";
import type { Settings } from "../../types";

export interface Saver {
  readonly errors: Record<string, string>;
  /** Time of the last successful save in this view, or null. */
  readonly savedAt: Date | null;
  save(field: string, mutate: (s: Settings) => void): Promise<boolean>;
}

export function createSaver(): Saver {
  const errors = $state<Record<string, string>>({});
  let savedAt = $state<Date | null>(null);
  return {
    errors,
    get savedAt() { return savedAt; },
    async save(field, mutate) {
      delete errors[field];
      try {
        await settings.update(mutate);
        savedAt = new Date();
        return true;
      } catch (e) {
        errors[field] = e instanceof Error ? e.message : String(e);
        return false;
      }
    },
  };
}
