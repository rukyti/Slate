import { describe, it, expect, beforeEach } from "vitest";
import {
  exitEmptyItem, insertPlainText, isEmptyNote, normalizeChecklists, placeCaret, selectedTextIn, toggleBullets, toggleChecklist,
} from "../../src/features/notes/editor";
import { noteIdFromLabel } from "../../src/features/notes/label";
import { NOTE_COLOR_ORDER, NOTE_COLORS, swatchFor } from "../../src/features/notes/colors";

let root: HTMLDivElement;
beforeEach(() => {
  document.body.innerHTML = "";
  root = document.createElement("div");
  root.contentEditable = "true";
  document.body.appendChild(root);
});

function caretIn(node: Node, offset = 0) {
  const r = document.createRange();
  r.setStart(node, offset);
  r.collapse(true);
  const sel = window.getSelection()!;
  sel.removeAllRanges();
  sel.addRange(r);
}

describe("note editor helpers", () => {
  it("Enter in an empty list item leaves the list and splits it", () => {
    root.innerHTML = '<ul class="checklist"><li data-checked="false">a</li><li data-checked="false"><br></li><li data-checked="true">c</li></ul>';
    caretIn(root.querySelectorAll("li")[1], 0);
    expect(exitEmptyItem(root)).toBe(true);
    expect(root.innerHTML).toBe('<ul class="checklist"><li data-checked="false">a</li></ul><div><br></div><ul class="checklist"><li data-checked="true">c</li></ul>');
    // The caret is on the new plain line.
    expect(window.getSelection()!.getRangeAt(0).startContainer).toBe(root.querySelector("div"));
  });

  it("Enter in a non-empty item is left to the browser", () => {
    root.innerHTML = "<ul><li>text</li></ul>";
    caretIn(root.querySelector("li")!.firstChild!, 4);
    expect(exitEmptyItem(root)).toBe(false);
  });

  it("removes a list that becomes empty", () => {
    root.innerHTML = "<div>x</div><ul><li><br></li></ul>";
    caretIn(root.querySelector("li")!, 0);
    exitEmptyItem(root);
    expect(root.innerHTML).toBe("<div>x</div><div><br></div>");
  });

  it("turns the caret's line into a checklist and back", () => {
    root.innerHTML = "<div>one</div><div>two</div>";
    caretIn(root.children[1].firstChild!, 1);
    toggleChecklist(root);
    expect(root.innerHTML).toBe('<div>one</div><ul class="checklist"><li data-checked="false">two</li></ul>');
    caretIn(root.querySelector("li")!.firstChild!, 1);
    toggleChecklist(root);
    expect(root.innerHTML).toBe("<div>one</div><div>two</div>");
  });

  it("wraps a bare first line (text directly in the editor)", () => {
    root.innerHTML = "first<div>second</div>";
    caretIn(root.firstChild!, 2);
    toggleBullets(root);
    expect(root.innerHTML).toBe("<ul><li>first</li></ul><div>second</div>");
  });

  it("switches a bullet list to a checklist and a checklist to bullets", () => {
    root.innerHTML = "<ul><li>a</li><li>b</li></ul>";
    caretIn(root.querySelector("li")!.firstChild!, 0);
    toggleChecklist(root);
    expect(root.innerHTML).toBe('<ul class="checklist"><li data-checked="false">a</li><li data-checked="false">b</li></ul>');
    toggleBullets(root);
    expect(root.innerHTML).toBe("<ul><li>a</li><li>b</li></ul>");
  });

  it("normalises checklist items", () => {
    root.innerHTML = '<ul class="checklist"><li>a</li><li data-checked="true">b</li></ul><ul><li data-checked="true">c</li></ul>';
    normalizeChecklists(root);
    expect(root.innerHTML).toBe('<ul class="checklist"><li data-checked="false">a</li><li data-checked="true">b</li></ul><ul><li>c</li></ul>');
  });

  it("pastes plain text with newlines as <br>", () => {
    root.innerHTML = "<div>ab</div>";
    caretIn(root.querySelector("div")!.firstChild!, 1);
    insertPlainText(root, "x\r\ny<b>z</b>");
    expect(root.innerHTML).toBe("<div>ax<br>y&lt;b&gt;z&lt;/b&gt;b</div>");
  });

  it("knows when a note is empty", () => {
    root.innerHTML = "<div><br></div>";
    expect(isEmptyNote(root)).toBe(true);
    root.innerHTML = "<ul><li><br></li></ul>";
    expect(isEmptyNote(root)).toBe(false);
    root.innerHTML = "<div> x </div>";
    expect(isEmptyNote(root)).toBe(false);
  });

  it("reads the selected text inside the editor only", () => {
    root.innerHTML = "<div>Buy milk today</div>";
    const t = root.querySelector("div")!.firstChild!;
    const r = document.createRange();
    r.setStart(t, 4);
    r.setEnd(t, 8);
    window.getSelection()!.removeAllRanges();
    window.getSelection()!.addRange(r);
    expect(selectedTextIn(root)).toBe("milk");
    placeCaret(root);
    expect(selectedTextIn(root)).toBe("");
    const outside = document.createElement("p");
    outside.textContent = "elsewhere";
    document.body.appendChild(outside);
    window.getSelection()!.selectAllChildren(outside);
    expect(selectedTextIn(root)).toBe("");
  });
});

describe("note labels and colours", () => {
  it("parses note-<id> labels", () => {
    expect(noteIdFromLabel("note-12")).toBe(12);
    expect(noteIdFromLabel("note-0")).toBeNull();
    expect(noteIdFromLabel("note-x")).toBeNull();
    expect(noteIdFromLabel("widget")).toBeNull();
    expect(noteIdFromLabel("note-12-extra")).toBeNull();
  });

  function lum(hex: string) {
    const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  }

  it("every accent has readable title-bar text (>= 4.5:1)", () => {
    expect(NOTE_COLOR_ORDER).toHaveLength(6);
    for (const c of NOTE_COLOR_ORDER) {
      const { bar, fg } = NOTE_COLORS[c];
      const [a, b] = [lum(bar), lum(fg)].sort((x, y) => y - x);
      expect((a + 0.05) / (b + 0.05)).toBeGreaterThanOrEqual(4.5);
    }
    expect(swatchFor(undefined)).toBe(NOTE_COLORS.purple);
  });
});
