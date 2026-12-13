// Settings store shared by all windows. Loaded once per window, refreshed on
// `slate://changed` events with the "settings" scope.
import { api, onChange } from "../services/api";
import type { Settings } from "../types";

class SettingsStore {
  value = $state<Settings | null>(null);
  #started = false;

  async load() {
    this.value = await api.getSettings();
    return this.value;
  }

  /** Load and subscribe to changes. Safe to call more than once. */
  async start() {
    if (this.#started) return this.value;
    this.#started = true;
    await onChange((e) => { if (e.scopes.includes("settings") || e.scopes.includes("data")) void this.load(); });
    return this.load();
  }

  /** Apply a partial mutation and persist. Returns normalised settings from Rust. */
  async update(mutate: (s: Settings) => void) {
    if (!this.value) await this.load();
    const next = structuredClone($state.snapshot(this.value!)) as Settings;
    mutate(next);
    this.value = next; // optimistic
    try {
      this.value = await api.updateSettings(next);
    } catch (e) {
      await this.load();
      throw e;
    }
    return this.value;
  }
}

export const settings = new SettingsStore();
