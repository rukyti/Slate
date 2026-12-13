// UI zoom for every window: Ctrl + / Ctrl − / Ctrl 0 and Ctrl + mouse wheel.
// Each kind of window (widget, dashboard, quick add, notes) keeps its own factor in
// localStorage; windows of the same kind follow each other through the `storage` event.
// The Tauri webview zoom is used when available, CSS `zoom` on <html> otherwise.
import { getCurrentWebview } from "@tauri-apps/api/webview";

export const ZOOM_STEPS = [0.5, 0.67, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2] as const;
export const ZOOM_MIN = ZOOM_STEPS[0];
export const ZOOM_MAX = ZOOM_STEPS[ZOOM_STEPS.length - 1];
export const ZOOM_HUD_MS = 1000;
/** Accumulated wheel delta (px) that counts as one zoom step. */
export const WHEEL_STEP = 50;

export type WindowKind = "widget" | "master" | "quickadd" | "note";
export type ZoomAction = "in" | "out" | "reset";
type KeyLike = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "altKey">;

export function windowKind(label: string): WindowKind {
  if (label === "master") return "master";
  if (label === "quickadd") return "quickadd";
  if (label.startsWith("note-")) return "note";
  return "widget";
}

export const storageKey = (kind: WindowKind) => `slate.zoom.${kind}`;

/** Snap any value to the nearest step (1 for anything that is not a finite number). */
export function snapZoom(f: number): number {
  if (!Number.isFinite(f) || f <= 0) return 1;
  let best: number = ZOOM_STEPS[0];
  for (const s of ZOOM_STEPS) if (Math.abs(s - f) < Math.abs(best - f)) best = s;
  return best;
}

/** The next step above (dir 1) or below (dir -1) the current factor, clamped to the range. */
export function stepZoom(current: number, dir: 1 | -1): number {
  const c = snapZoom(current);
  const i = ZOOM_STEPS.indexOf(c as (typeof ZOOM_STEPS)[number]);
  return ZOOM_STEPS[Math.max(0, Math.min(ZOOM_STEPS.length - 1, i + dir))];
}

export function applyAction(current: number, action: ZoomAction): number {
  return action === "reset" ? 1 : stepZoom(current, action === "in" ? 1 : -1);
}

/** Ctrl (or Cmd) with = / + / - / 0, on the main row or the numpad. Alt combinations are left alone. */
export function zoomActionForKey(e: KeyLike): ZoomAction | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  if (e.key === "=" || e.key === "+" || e.code === "Equal" || e.code === "NumpadAdd") return "in";
  if (e.key === "-" || e.key === "_" || e.key === "−" || e.code === "Minus" || e.code === "NumpadSubtract") return "out";
  if (e.key === "0" || e.code === "Digit0" || e.code === "Numpad0") return "reset";
  return null;
}

export const formatZoom = (f: number) => `${Math.round(f * 100)}%`;

export function readStoredZoom(kind: WindowKind, storage: Storage | null = safeStorage()): number {
  const raw = storage?.getItem(storageKey(kind));
  return raw == null ? 1 : snapZoom(Number(raw));
}

function safeStorage(): Storage | null {
  try { return typeof localStorage === "undefined" ? null : localStorage; } catch { return null; }
}

type Listener = (factor: number) => void;

export class ZoomController {
  kind: WindowKind = "widget";
  factor = 1;
  #listeners = new Set<Listener>();
  #hud: HTMLElement | null = null;
  #hudTimer: ReturnType<typeof setTimeout> | null = null;
  #wheelAcc = 0;
  #installed = false;
  #webview = false;

  /** Read the stored factor for this window, apply it and listen for the shortcuts. */
  install(label: string) {
    this.kind = windowKind(label);
    this.factor = readStoredZoom(this.kind);
    if (this.factor !== 1) void this.#apply(this.factor);
    if (this.#installed || typeof window === "undefined") return;
    this.#installed = true;
    window.addEventListener("keydown", this.#onKey);
    window.addEventListener("wheel", this.#onWheel, { passive: false });
    window.addEventListener("storage", this.#onStorage);
  }

  /** Remove the window listeners (tests, hot reload). */
  dispose() {
    if (!this.#installed) return;
    this.#installed = false;
    window.removeEventListener("keydown", this.#onKey);
    window.removeEventListener("wheel", this.#onWheel);
    window.removeEventListener("storage", this.#onStorage);
  }

  /** CSS px measured in the page to logical window px (webview zoom scales the whole page). */
  toWindowPx(px: number): number {
    return this.#webview ? px * this.factor : px;
  }

  subscribe(fn: Listener): () => void {
    this.#listeners.add(fn);
    return () => this.#listeners.delete(fn);
  }

  zoomIn() { return this.set(stepZoom(this.factor, 1)); }
  zoomOut() { return this.set(stepZoom(this.factor, -1)); }
  reset() { return this.set(1); }

  /** Set, persist and apply a factor; shows the brief "Zoom 125%" overlay unless `quiet`. */
  async set(f: number, { quiet = false, persist = true } = {}) {
    const next = snapZoom(f);
    const changed = next !== this.factor;
    this.factor = next;
    if (persist) {
      const s = safeStorage();
      try { if (next === 1) s?.removeItem(storageKey(this.kind)); else s?.setItem(storageKey(this.kind), String(next)); } catch { /* storage full or blocked */ }
    }
    if (!quiet) this.#showHud(next);
    if (changed || !quiet) await this.#apply(next);
    this.#listeners.forEach((fn) => fn(next));
  }

  #onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented) return;
    const action = zoomActionForKey(e);
    if (!action) return;
    e.preventDefault();
    void this.set(applyAction(this.factor, action));
  };

  #onWheel = (e: WheelEvent) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    // Mouse wheels send ~100 per notch, touchpads send many small deltas: one step per WHEEL_STEP.
    this.#wheelAcc += e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
    if (Math.abs(this.#wheelAcc) < WHEEL_STEP) return;
    const dir = this.#wheelAcc < 0 ? 1 : -1;
    this.#wheelAcc = 0;
    void this.set(stepZoom(this.factor, dir));
  };

  #onStorage = (e: StorageEvent) => {
    if (e.key !== storageKey(this.kind)) return;
    void this.set(e.newValue == null ? 1 : Number(e.newValue), { quiet: true, persist: false });
  };

  async #apply(f: number) {
    const root = document.documentElement;
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      this.#webview = true;
      try {
        await getCurrentWebview().setZoom(f);
        root.style.removeProperty("zoom");
        return;
      } catch { /* permission missing or unsupported: use CSS zoom */ }
    }
    this.#webview = false;
    if (f === 1) root.style.removeProperty("zoom");
    else root.style.setProperty("zoom", String(f));
  }

  #showHud(f: number) {
    if (typeof document === "undefined") return;
    if (!this.#hud || !this.#hud.isConnected) {
      this.#hud = document.createElement("div");
      this.#hud.className = "zoom-hud";
      this.#hud.setAttribute("role", "status");
      document.body.appendChild(this.#hud);
    }
    this.#hud.textContent = `Zoom ${formatZoom(f)}`;
    this.#hud.classList.add("show");
    if (this.#hudTimer) clearTimeout(this.#hudTimer);
    this.#hudTimer = setTimeout(() => {
      this.#hud?.classList.remove("show");
      if (this.#hud) this.#hud.textContent = "";
    }, ZOOM_HUD_MS);
  }
}

export const zoom = new ZoomController();
