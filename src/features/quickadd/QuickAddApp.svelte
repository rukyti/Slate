<!--
  Quick-add window opened by the global shortcut: one focused input with a section switch.
  Enter saves and closes; Escape cancels (clears) and closes; losing focus closes but keeps the
  typed draft so nothing is lost if focus was stolen by accident. Slate Retro "Simpler pass"
  look: one flat sage card with a hairline under the head (styles/widget.css).
-->
<script lang="ts">
  import "../../styles/widget.css";
  import { onMount, tick } from "svelte";
  import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
  import { zoom } from "../../utils/zoom";
  import { api } from "../../services/api";
  import { settings } from "../../stores/settings.svelte";
  import LineIcon from "../../components/LineIcon.svelte";
  import TaskEditor from "../tasks/TaskEditor.svelte";
  import { applyContrast, applyLcd, resolveScheme, watchColorScheme, watchContrast } from "../widget/theme";

  const BLUR_GRACE_MS = 150;

  let prefersDark = $state(false);
  let prefersMore = $state(false);
  let nonce = $state(0);
  let card: HTMLDivElement | undefined = $state();
  let ready = $state(false);

  const s = $derived(settings.value);

  $effect(() => {
    const root = document.documentElement;
    const scheme = resolveScheme(s?.appearance.theme ?? "system", prefersDark);
    root.dataset.scheme = scheme;
    if (s) {
      applyLcd(s.appearance, scheme, root);
      root.dataset.fontSize = s.appearance.fontSize;
      root.style.setProperty("--note-opacity", "1");
      root.dataset.animations = s.appearance.animations ? "on" : "off";
      applyContrast(s.appearance.highContrast, prefersMore, root);
    }
  });

  function close() {
    void api.closeQuickAdd().catch(() => {});
  }

  function cancel() {
    nonce++; // remount the editor: clears the draft
    close();
  }

  function focusTitle() {
    card?.querySelector<HTMLInputElement>(".te-title")?.focus();
  }

  // Grow/shrink the window with the form (advanced options) when allowed; otherwise it scrolls.
  let lastH = 0;
  function fitWindow() {
    if (!card) return;
    // +4 leaves room for the hard drop shadow (the window is transparent).
    const h = Math.ceil(card.getBoundingClientRect().height) + 6;
    if (Math.abs(h - lastH) < 4) return;
    lastH = h;
    try {
      const size = new LogicalSize(Math.round(zoom.toWindowPx(window.innerWidth)), Math.ceil(zoom.toWindowPx(h)));
      getCurrentWindow().setSize(size).catch(() => {});
    } catch { /* not inside Tauri */ }
  }

  onMount(() => {
    const cleanups: (() => void)[] = [];
    settings.start().catch(() => {}).finally(() => (ready = true));
    cleanups.push(zoom.subscribe(() => { lastH = 0; fitWindow(); }));
    cleanups.push(watchColorScheme((d) => (prefersDark = d)));
    cleanups.push(watchContrast((m) => (prefersMore = m)));

    let blurTimer: ReturnType<typeof setTimeout> | null = null;
    const onBlur = () => {
      if (blurTimer) clearTimeout(blurTimer);
      blurTimer = setTimeout(() => { blurTimer = null; if (!document.hasFocus()) close(); }, BLUR_GRACE_MS);
    };
    const onFocus = () => {
      if (blurTimer) { clearTimeout(blurTimer); blurTimer = null; }
      void tick().then(focusTitle);
    };
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocus);
    cleanups.push(() => { window.removeEventListener("blur", onBlur); window.removeEventListener("focus", onFocus); });
    cleanups.push(() => { if (blurTimer) clearTimeout(blurTimer); });

    if (typeof ResizeObserver !== "undefined" && card) {
      const ro = new ResizeObserver(() => fitWindow());
      ro.observe(card);
      cleanups.push(() => ro.disconnect());
    }
    return () => cleanups.forEach((f) => f());
  });
</script>

<main class="qa">
  <div class="qa-card" bind:this={card}>
    <div class="qa-head" data-tauri-drag-region>
      <LineIcon name="plus" />
      <span class="qa-title" data-tauri-drag-region>New task</span>
      <span class="qa-keys" data-tauri-drag-region><LineIcon name="enter" />to add · Esc to cancel</span>
    </div>
    <div class="qa-screen">
      {#if ready}
        {#key nonce}
          <TaskEditor compact onsaved={close} oncancel={cancel} />
        {/key}
      {/if}
    </div>
  </div>
</main>
