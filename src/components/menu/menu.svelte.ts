// Context menus. Native menus (Tauri menu API) are preferred because they are not clipped by
// the small widget window; when the native API is unavailable (plain browser, missing
// permission) the same entries render in an in-page fallback (PopupMenu.svelte).
import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
import { LogicalPosition } from "@tauri-apps/api/dpi";

export interface MenuAction {
  text: string;
  enabled?: boolean;
  /** Present => rendered as a check item. */
  checked?: boolean;
  items?: MenuEntry[];
  action?: () => void;
}
export type MenuEntry = MenuAction | "separator";

export interface OpenMenu { entries: MenuEntry[]; x: number; y: number; returnFocus: HTMLElement | null }

class FallbackMenu {
  current = $state<OpenMenu | null>(null);
  close(restoreFocus = true) {
    const f = this.current?.returnFocus;
    this.current = null;
    if (restoreFocus && f?.isConnected) f.focus();
  }
}
export const fallbackMenu = new FallbackMenu();

type NativeItem = MenuItem | Submenu | CheckMenuItem | PredefinedMenuItem;
// Only one native menu is alive at a time; it is released when the next one opens.
let liveNative: Menu | null = null;

function nativeAvailable(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function buildNative(entries: MenuEntry[]): Promise<NativeItem[]> {
  const out: NativeItem[] = [];
  for (const e of entries) {
    if (e === "separator") out.push(await PredefinedMenuItem.new({ item: "Separator" }));
    else if (e.items) out.push(await Submenu.new({ text: e.text, enabled: e.enabled ?? true, items: await buildNative(e.items) }));
    else if (e.checked !== undefined) out.push(await CheckMenuItem.new({ text: e.text, enabled: e.enabled ?? true, checked: e.checked, action: () => e.action?.() }));
    else out.push(await MenuItem.new({ text: e.text, enabled: e.enabled ?? true, action: () => e.action?.() }));
  }
  return out;
}

/** Open a menu at window-relative CSS pixel coordinates. */
export async function showMenu(entries: MenuEntry[], x: number, y: number): Promise<void> {
  const returnFocus = (document.activeElement as HTMLElement | null) ?? null;
  if (nativeAvailable()) {
    try {
      const prev = liveNative;
      liveNative = null;
      if (prev) void prev.close().catch(() => {});
      const menu = await Menu.new({ items: await buildNative(entries) });
      liveNative = menu;
      await menu.popup(new LogicalPosition(x, y));
      return;
    } catch {
      // fall through to the in-page menu
    }
  }
  fallbackMenu.current = { entries, x, y, returnFocus };
}
