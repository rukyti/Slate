// Sticky-note HTML sanitiser: the exact allowlist from docs/NOTES.md. Used before saving and
// before anything is rendered with innerHTML. Parsing happens in an inert document (DOMParser),
// so nothing in the input runs or loads; the output is rebuilt node by node, never copied.
//
//   tags:        div p br b strong i em u s strike ul ol li span
//   attributes:  data-checked="true|false" on li; class="checklist" on ul. Nothing else.
//   other tags:  removed, their text kept. <script> and <style> go with their contents.

const ALLOWED = new Set(["div", "p", "br", "b", "strong", "i", "em", "u", "s", "strike", "ul", "ol", "li", "span"]);
const DROP_WITH_CONTENT = new Set(["script", "style"]);

function copyInto(src: Node, dest: Node, doc: Document) {
  for (const child of Array.from(src.childNodes)) {
    if (child.nodeType === Node.TEXT_NODE) {
      dest.appendChild(doc.createTextNode(child.nodeValue ?? ""));
      continue;
    }
    if (child.nodeType !== Node.ELEMENT_NODE) continue; // comments, processing instructions, ...
    const el = child as Element;
    const tag = el.localName.toLowerCase();
    if (DROP_WITH_CONTENT.has(tag)) continue;
    // <template> keeps its children in .content; treat it like any other unknown wrapper.
    const source: Node = tag === "template" ? (el as HTMLTemplateElement).content : el;
    if (!ALLOWED.has(tag) || el.namespaceURI !== "http://www.w3.org/1999/xhtml") {
      copyInto(source, dest, doc);
      continue;
    }
    const out = doc.createElement(tag);
    if (tag === "li") {
      const v = el.getAttribute("data-checked");
      if (v === "true" || v === "false") out.setAttribute("data-checked", v);
    } else if (tag === "ul" && el.classList.contains("checklist")) {
      out.setAttribute("class", "checklist");
    }
    if (tag !== "br") copyInto(source, out, doc);
    dest.appendChild(out);
  }
}

/** Returns `html` reduced to the allowed subset. */
export function sanitizeNoteHtml(html: string | null | undefined): string {
  if (!html) return "";
  const parsed = new DOMParser().parseFromString(html, "text/html");
  const doc = document.implementation.createHTMLDocument("");
  const out = doc.createElement("div");
  // Walk head and body: the parser moves leading <title>, <template>, ... into <head>.
  copyInto(parsed.documentElement, out, doc);
  return out.innerHTML;
}
