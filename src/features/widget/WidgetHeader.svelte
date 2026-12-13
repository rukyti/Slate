<!--
  Widget title bar (Windows Sticky Notes style): a thin bar in the accent colour. Left: "+"
  (add a task). Right, in order: the lock key (only when locked), "Switch to dashboard" (the
  mode key, immediately left of the window keys), minimise, "···" menu and close. The whole bar
  except the keys is the window drag region, unless the position is locked.
-->
<script lang="ts">
  import LineIcon from "./LineIcon.svelte";

  let { locked, addTitle, onadd, onmore, onunlock, ondashboard, onminimize, onclose }: {
    locked: boolean;
    addTitle: string;
    onadd: () => void;
    onmore: (x: number, y: number) => void;
    onunlock: () => void;
    ondashboard: () => void;
    onminimize: () => void;
    onclose: () => void;
  } = $props();

  // Tauri starts a window drag from elements carrying this attribute (not their children).
  const drag = $derived(locked ? undefined : "");

  function more(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    onmore(r.right - 4, r.bottom + 2);
  }
</script>

<header class="bar" data-tauri-drag-region={drag}>
  <button type="button" class="bkey" title={addTitle} aria-label="Add a task" onclick={onadd}>
    <LineIcon name="plus" />
  </button>
  <span class="bar-drag" data-tauri-drag-region={drag}></span>
  {#if locked}
    <button type="button" class="bkey" title="Position locked. Click to unlock." aria-label="Unlock widget position" onclick={onunlock}>
      <LineIcon name="lock" size={11} />
    </button>
  {/if}
  <button type="button" class="bkey" title="Switch to dashboard (the sticky comes back when you close it)"
    aria-label="Switch to dashboard" onclick={ondashboard}>
    <LineIcon name="sticky" size={11} />
  </button>
  <button type="button" class="bkey" title="Minimise" aria-label="Minimise" onclick={onminimize}>
    <LineIcon name="minimize" size={11} />
  </button>
  <button type="button" class="bkey" title="Menu" aria-label="More options" aria-haspopup="menu" onclick={more}>
    <LineIcon name="more" />
  </button>
  <button type="button" class="bkey" title="Close (hide the sticky; Slate keeps running)" aria-label="Close" onclick={onclose}>
    <LineIcon name="close" />
  </button>
</header>
