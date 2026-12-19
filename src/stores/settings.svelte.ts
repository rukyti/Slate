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

  #queue: Promise<unknown> = Promise.resolve();

  /** Apply a partial mutation to freshly read settings (so changes from other windows
   *  are kept) and persist. Saves run one at a time. Returns normalised settings. */
  update(mutate: (s: Settings) => void): Promise<Settings> {
    const run = this.#queue.then(() => this.#update(mutate));
    this.#queue = run.catch(() => {});
    return run;
  }

  async #update(mutate: (s: Settings) => void) {
    const next = await api.getSettings();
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
