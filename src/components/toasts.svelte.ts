// Single transient toast ("Completed · Undo"). A newer toast replaces the current one.
// The only timer is the short-lived expiry, paused while the pointer is over the toast.
export interface ToastData {
  id: number;
  message: string;
  kind: "info" | "error";
  undo?: () => Promise<unknown> | void;
}

export const TOAST_MS = 5000;

class ToastStore {
  current = $state<ToastData | null>(null);
  #seq = 0;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #deadline = 0;
  #remaining = TOAST_MS;

  show(message: string, opts: { undo?: ToastData["undo"]; kind?: ToastData["kind"]; ms?: number } = {}) {
    this.current = { id: ++this.#seq, message, kind: opts.kind ?? "info", undo: opts.undo };
    this.#start(opts.ms ?? (opts.kind === "error" ? TOAST_MS + 2000 : TOAST_MS));
  }

  error(message: string) { this.show(message, { kind: "error" }); }

  dismiss() {
    this.#clear();
    this.current = null;
  }

  pause() {
    if (!this.#timer) return;
    this.#remaining = Math.max(0, this.#deadline - Date.now());
    this.#clear();
  }

  resume() {
    if (this.current && !this.#timer) this.#start(Math.max(this.#remaining, 1500));
  }

  async runUndo() {
    const t = this.current;
    if (!t?.undo) return;
    this.dismiss();
    try {
      await t.undo();
    } catch (e) {
      this.error(e instanceof Error ? e.message : "Could not undo.");
    }
  }

  #start(ms: number) {
    this.#clear();
    this.#remaining = ms;
    this.#deadline = Date.now() + ms;
    const id = this.current?.id;
    this.#timer = setTimeout(() => {
      this.#timer = null;
      if (this.current?.id === id) this.current = null;
    }, ms);
  }

  #clear() {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
  }
}

export const toast = new ToastStore();
