// DOM helpers for the sticky-note editor (a contenteditable <div>). The browser's own editing
// commands (document.execCommand) are used for inline formatting and plain bullet lists, which
// WebView2 and WebKitGTK still support; checklists, leaving a list and plain-text paste are done
// here by hand so they behave the same everywhere (and under jsdom in tests).

export type InlineFormat = "bold" | "italic" | "underline" | "strikeThrough";

const BLOCKS = new Set(["DIV", "P", "UL", "OL", "LI"]);

/** Runs a browser editing command. Returns false when the command is unavailable. */
export function exec(cmd: string, value?: string): boolean {
  const d = document as Document & { execCommand?: (c: string, ui?: boolean, v?: string) => boolean };
  if (typeof d.execCommand !== "function") return false;
  try { return d.execCommand(cmd, false, value); } catch { return false; }
}

export function queryState(cmd: string): boolean {
  const d = document as Document & { queryCommandState?: (c: string) => boolean };
  if (typeof d.queryCommandState !== "function") return false;
  try { return d.queryCommandState(cmd); } catch { return false; }
}

/** The current selection range when it lies inside `root`. */
export function rangeIn(root: HTMLElement): Range | null {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0) return null;
  const r = sel.getRangeAt(0);
  return root.contains(r.commonAncestorContainer) ? r : null;
}

/** Selected text inside the editor (trimmed), "" when nothing is selected there. */
export function selectedTextIn(root: HTMLElement): string {
  const r = rangeIn(root);
  if (!r || r.collapsed) return "";
  return r.toString().replace(/ /g, " ").trim();
}

function elementOf(n: Node | null): Element | null {
  return !n ? null : n.nodeType === Node.ELEMENT_NODE ? (n as Element) : n.parentElement;
}

/** Closest ancestor (or self) of the caret matching `selector`, inside `root`. */
export function closestAtCaret<T extends Element>(root: HTMLElement, selector: string): T | null {
  const r = rangeIn(root);
  if (!r) return null;
  const el = elementOf(r.startContainer)?.closest<T>(selector) ?? null;
  return el && root.contains(el) && (el as Element) !== root ? el : null;
}

export function placeCaret(node: Node, atEnd = true) {
  const sel = window.getSelection();
  if (!sel) return;
  const r = document.createRange();
  r.selectNodeContents(node);
  r.collapse(!atEnd);
  sel.removeAllRanges();
  sel.addRange(r);
}

/** True when an element has no visible text (an empty line, possibly holding a <br>). */
export function isBlank(el: Element): boolean {
  return (el.textContent ?? "").replace(/[​ \s]/g, "") === "";
}

/** The note is empty: no text and no list items (drives the placeholder; saved as ""). */
export function isEmptyNote(root: HTMLElement): boolean {
  return isBlank(root) && !root.querySelector("li");
}

/** Every item of a checklist carries data-checked; nothing outside one does. */
export function normalizeChecklists(root: HTMLElement) {
  for (const li of root.querySelectorAll("li")) {
    const inChecklist = li.parentElement?.matches("ul.checklist") ?? false;
    if (inChecklist && li.getAttribute("data-checked") !== "true") li.setAttribute("data-checked", "false");
    if (!inChecklist && li.hasAttribute("data-checked")) li.removeAttribute("data-checked");
  }
}

export function makeChecklist(list: HTMLElement): HTMLUListElement {
  let ul = list as HTMLUListElement;
  if (list.tagName !== "UL") {
    ul = document.createElement("ul");
    while (list.firstChild) ul.appendChild(list.firstChild);
    list.replaceWith(ul);
  }
  ul.className = "checklist";
  for (const li of ul.children) if (li.tagName === "LI" && !li.hasAttribute("data-checked")) li.setAttribute("data-checked", "false");
  return ul;
}

function toBullets(ul: HTMLElement) {
  ul.removeAttribute("class");
  for (const li of ul.querySelectorAll(":scope > li")) li.removeAttribute("data-checked");
}

/** Replaces a list with one plain line (<div>) per item. */
function unwrapList(list: HTMLElement): Node | null {
  let last: Node | null = null;
  for (const li of Array.from(list.children)) {
    const div = document.createElement("div");
    while (li.firstChild) div.appendChild(li.firstChild);
    if (!div.firstChild) div.appendChild(document.createElement("br"));
    list.before(div);
    last = div;
  }
  list.remove();
  return last;
}

/** Wraps the caret's line in a new <ul><li> (fallback when execCommand is unavailable). */
function wrapLineInList(root: HTMLElement): HTMLUListElement {
  const ul = document.createElement("ul");
  const li = document.createElement("li");
  ul.appendChild(li);
  const r = rangeIn(root);
  let top: Node | null = r ? r.startContainer : null;
  if (top === root) top = root.childNodes[Math.min(r!.startOffset, root.childNodes.length - 1)] ?? null;
  while (top && top.parentNode !== root) top = top.parentNode;
  if (!top) {
    root.appendChild(ul);
  } else if (top.nodeType === Node.ELEMENT_NODE && BLOCKS.has((top as Element).tagName)) {
    while (top.firstChild) li.appendChild(top.firstChild);
    (top as Element).replaceWith(ul);
  } else {
    // An inline run directly inside the editor: gather it up to the neighbouring <br>/blocks.
    const isStop = (n: Node | null) => !n || (n.nodeType === Node.ELEMENT_NODE && (BLOCKS.has((n as Element).tagName) || (n as Element).tagName === "BR"));
    let first: Node = top;
    while (!isStop(first.previousSibling)) first = first.previousSibling!;
    let last: Node = top;
    while (!isStop(last.nextSibling)) last = last.nextSibling!;
    const after = last.nextSibling;
    first.parentNode!.insertBefore(ul, first);
    let n: Node | null = first;
    while (n) { const next: Node | null = n === last ? null : n.nextSibling; li.appendChild(n); n = next; }
    if (after && (after as Element).tagName === "BR") after.remove();
  }
  if (!li.firstChild) li.appendChild(document.createElement("br"));
  placeCaret(li);
  return ul;
}

/** Ctrl+Shift+8 / the bullet key. */
export function toggleBullets(root: HTMLElement) {
  const list = closestAtCaret<HTMLElement>(root, "ul, ol");
  if (list?.matches("ul.checklist")) { toBullets(list); return; }
  if (exec("insertUnorderedList")) return;
  if (list) { const last = unwrapList(list); if (last) placeCaret(last); return; }
  wrapLineInList(root);
}

/** Ctrl+Shift+C / the checklist key. */
export function toggleChecklist(root: HTMLElement) {
  const list = closestAtCaret<HTMLElement>(root, "ul, ol");
  if (list?.matches("ul.checklist")) {
    if (!exec("insertUnorderedList")) { const last = unwrapList(list); if (last) placeCaret(last); }
    normalizeChecklists(root);
    return;
  }
  if (list) { makeChecklist(list); return; }
  if (!exec("insertUnorderedList")) wrapLineInList(root);
  const made = closestAtCaret<HTMLElement>(root, "ul, ol");
  if (made) {
    const ul = makeChecklist(made);
    // makeChecklist may have replaced an <ol>; keep the caret inside the list.
    if (!rangeIn(root)) placeCaret(ul.lastElementChild ?? ul);
  }
}

export function toggleChecked(li: Element) {
  li.setAttribute("data-checked", li.getAttribute("data-checked") === "true" ? "false" : "true");
}

/**
 * Enter in an empty list item leaves the list: the item becomes a plain line after it (the
 * list is split when the item was in the middle). Returns true when handled.
 */
export function exitEmptyItem(root: HTMLElement): boolean {
  const li = closestAtCaret<HTMLLIElement>(root, "li");
  if (!li || !isBlank(li) || li.querySelector("li")) return false;
  const list = li.parentElement as HTMLElement;
  const rest = [...list.children].slice([...list.children].indexOf(li) + 1);
  const line = document.createElement("div");
  line.appendChild(document.createElement("br"));
  list.after(line);
  if (rest.length) {
    const tail = list.cloneNode(false) as HTMLElement;
    for (const n of rest) tail.appendChild(n);
    line.after(tail);
  }
  li.remove();
  if (!list.children.length) list.remove();
  placeCaret(line, false);
  return true;
}

/** Inserts plain text at the caret, newlines as <br>, replacing the selection. */
export function insertPlainText(root: HTMLElement, text: string) {
  const clean = text.replace(/\r\n?/g, "\n");
  let r = rangeIn(root);
  if (!r) { placeCaret(root); r = rangeIn(root); }
  if (!r) return;
  r.deleteContents();
  const frag = document.createDocumentFragment();
  clean.split("\n").forEach((line, i) => {
    if (i > 0) frag.appendChild(document.createElement("br"));
    if (line) frag.appendChild(document.createTextNode(line));
  });
  const last = frag.lastChild;
  if (!last) return;
  r.insertNode(frag);
  // A trailing <br> at the end of a block needs a second one to show the empty line.
  if (last.nodeName === "BR" && !last.nextSibling) last.parentNode!.appendChild(document.createElement("br"));
  const sel = window.getSelection()!;
  const after = document.createRange();
  after.setStartAfter(last);
  after.collapse(true);
  sel.removeAllRanges();
  sel.addRange(after);
}
