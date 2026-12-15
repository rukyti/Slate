<!--
  Settings > Appearance > Sticky notes: note colour (the main sticky's colour and the default for
  new notes; each note keeps its own from its ··· menu), note style and high contrast. Every
  sticky applies them live through the settings change event.
-->
<script lang="ts">
  import type { ContrastMode, NoteColor, NoteStyle, Settings } from "../../types";
  import type { Saver } from "./saver.svelte";
  import SettingRow from "./SettingRow.svelte";
  import KeySeg from "./KeySeg.svelte";
  import { NOTE_COLOR_ORDER, NOTE_COLORS } from "../notes/colors";

  let { s, saver }: { s: Settings; saver: Saver } = $props();
  const a = $derived(s.appearance);

  const COLORS: { value: NoteColor; label: string; fill: string; title: string }[] = NOTE_COLOR_ORDER.map((c) => (
    { value: c, label: NOTE_COLORS[c].label, fill: NOTE_COLORS[c].bar, title: NOTE_COLORS[c].label }
  ));
  const STYLES: { value: NoteStyle; label: string }[] = [
    { value: "dark", label: "Dark" }, { value: "color", label: "Colour" }, { value: "theme", label: "Follow theme" },
  ];
  const CONTRAST: { value: ContrastMode; label: string }[] = [
    { value: "off", label: "Off" }, { value: "on", label: "On" }, { value: "system", label: "Follow system" },
  ];
</script>

<SettingRow label="Note colour" help="The main sticky, and new notes. Each note can change its own from its ··· menu." error={saver.errors.noteColor}>
  <KeySeg label="Note colour" options={COLORS} value={a.noteColor} swatches onchange={(v) => saver.save("noteColor", (x) => { x.appearance.noteColor = v; })} />
</SettingRow>
<SettingRow label="Note style" help="Dark: charcoal with a coloured bar. Colour: the whole note in its colour." error={saver.errors.noteStyle}>
  <KeySeg label="Note style" options={STYLES} value={a.noteStyle} onchange={(v) => saver.save("noteStyle", (x) => { x.appearance.noteStyle = v; })} />
</SettingRow>
<SettingRow label="High contrast" help="Black and white text and solid lines in every window." error={saver.errors.highContrast}>
  <KeySeg label="High contrast" options={CONTRAST} value={a.highContrast} onchange={(v) => saver.save("highContrast", (x) => { x.appearance.highContrast = v; })} />
</SettingRow>
