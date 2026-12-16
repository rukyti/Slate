// Single bundle, several windows: master, quickadd, the widget and one per sticky note
// (labelled `note-<id>`). Each window loads only its own feature chunk (dynamic import) so the
// always-on widget never parses master-window code.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mount } from "svelte";
import "./styles/base.css";
import "./styles/lcd.css";
import { zoom } from "./utils/zoom";

const label = getCurrentWindow().label;
const target = document.getElementById("app")!;
document.documentElement.dataset.window = label;
zoom.install(label);

async function boot() {
  if (label === "master") {
    const { default: Master } = await import("./features/dashboard/MasterApp.svelte");
    mount(Master, { target });
  } else if (label.startsWith("note-")) {
    const [{ default: NoteApp }, { noteIdFromLabel }] = await Promise.all([
      import("./features/notes/NoteApp.svelte"),
      import("./features/notes/label"),
    ]);
    const id = noteIdFromLabel(label);
    if (id != null) mount(NoteApp, { target, props: { id } });
  } else if (label === "quickadd") {
    const { default: QuickAdd } = await import("./features/quickadd/QuickAddApp.svelte");
    mount(QuickAdd, { target });
  } else {
    const { default: Widget } = await import("./features/widget/WidgetApp.svelte");
    mount(Widget, { target });
  }
}
// Uncaught errors go to Slate's log file; otherwise a broken window fails silently.
function report(message: string) {
  void invoke("log_frontend_error", { message }).catch(() => {});
}
window.addEventListener("error", (e) => report(`${e.message} (${e.filename?.split("/").pop()}:${e.lineno})`));
window.addEventListener("unhandledrejection", (e) => {
  const r = e.reason;
  report(`unhandled: ${r instanceof Error ? `${r.name}: ${r.message}` : String(r?.code ?? "error")}`);
});

boot().catch((e) => report(`boot: ${e instanceof Error ? e.message : String(e)}`));

// Block the default WebView context menu and reload shortcuts in production.
if (!import.meta.env.DEV) {
  window.addEventListener("contextmenu", (e) => {
    if (!(e.target as HTMLElement).closest("input, textarea, [contenteditable='true']")) e.preventDefault();
  });
  window.addEventListener("keydown", (e) => {
    if (e.key === "F5" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r")) e.preventDefault();
  });
}
