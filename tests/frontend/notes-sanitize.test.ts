import { describe, it, expect } from "vitest";
import { sanitizeNoteHtml as s } from "../../src/features/notes/sanitize";

describe("sanitizeNoteHtml: allowlist", () => {
  it("keeps every allowed tag", () => {
    const html = "<div><p>a<br>b</p><b>1</b><strong>2</strong><i>3</i><em>4</em><u>5</u><s>6</s><strike>7</strike><span>8</span></div><ul><li>x</li></ul><ol><li>y</li></ol>";
    expect(s(html)).toBe(html);
  });

  it("returns an empty string for empty input", () => {
    expect(s("")).toBe("");
    expect(s(null)).toBe("");
    expect(s(undefined)).toBe("");
  });

  it("keeps data-checked=true|false on li only", () => {
    expect(s('<ul class="checklist"><li data-checked="true">a</li><li data-checked="false">b</li></ul>'))
      .toBe('<ul class="checklist"><li data-checked="true">a</li><li data-checked="false">b</li></ul>');
    expect(s('<ul><li data-checked="yes">a</li></ul>')).toBe("<ul><li>a</li></ul>");
    expect(s('<div data-checked="true">a</div>')).toBe("<div>a</div>");
  });

  it("keeps class=checklist on ul only, and nothing else of the class", () => {
    expect(s('<ul class="checklist evil">x</ul>')).toBe('<ul class="checklist">x</ul>');
    expect(s('<ul class="other">x</ul>')).toBe("<ul>x</ul>");
    expect(s('<ol class="checklist"><li class="checklist">x</li></ol>')).toBe("<ol><li>x</li></ol>");
    expect(s('<div class="checklist">x</div>')).toBe("<div>x</div>");
  });

  it("drops every other attribute", () => {
    expect(s('<div id="a" style="color:red" title="t" data-x="1" contenteditable="true">x</div>')).toBe("<div>x</div>");
    expect(s('<span style="background:url(javascript:alert(1))">x</span>')).toBe("<span>x</span>");
    expect(s('<b onclick="alert(1)" onmouseover="alert(2)">x</b>')).toBe("<b>x</b>");
  });

  it("unwraps tags not on the list but keeps their text", () => {
    expect(s("<h1>Title</h1><blockquote>q</blockquote>")).toBe("Titleq");
    expect(s('<a href="https://example.com">link</a>')).toBe("link");
    expect(s("<table><tr><td>cell</td></tr></table>")).toBe("cell");
    expect(s("<font color=red><b>x</b></font>")).toBe("<b>x</b>");
  });

  it("removes script and style with their contents", () => {
    expect(s("a<script>alert(1)</script>b")).toBe("ab");
    expect(s("a<style>body{display:none}</style>b")).toBe("ab");
    expect(s("<div>a<SCRIPT>alert(1)</SCRIPT></div>")).toBe("<div>a</div>");
    expect(s("<div><style>*{}</style>x</div>")).toBe("<div>x</div>");
  });

  it("drops comments", () => {
    expect(s("a<!-- hidden -->b")).toBe("ab");
  });

  it("is idempotent", () => {
    const once = s('<ul class="checklist"><li data-checked="true"><b>a</b> &amp; &lt;b&gt;</li></ul><div>x<br></div>');
    expect(s(once)).toBe(once);
  });
});

describe("sanitizeNoteHtml: XSS", () => {
  const cases: [string, string][] = [
    ["<img src=x onerror=alert(1)>", ""],
    ['<a href="javascript:alert(1)">click</a>', "click"],
    ["<svg onload=alert(1)><circle /></svg>", ""],
    ["<svg><script>alert(1)</script></svg>", ""],
    ['<iframe src="javascript:alert(1)"></iframe>', ""],
    ["<object data=x></object><embed src=x>", ""],
    ['<math><mtext><table><mglyph><style><img src=x onerror=alert(1)></style></mglyph></table></mtext></math>', ""],
    ["<details open ontoggle=alert(1)>d</details>", "d"],
    ['<form action="javascript:alert(1)"><input value=x><button>b</button></form>', "b"],
    ['<meta http-equiv="refresh" content="0;url=javascript:alert(1)">', ""],
    ['<base href="javascript:/">x', "x"],
    ["<template><script>alert(1)</script>t</template>", "t"],
    ['<div style="width: expression(alert(1))">x</div>', "<div>x</div>"],
    ['<li onfocus="alert(1)" autofocus tabindex=0 data-checked="true">x</li>', '<li data-checked="true">x</li>'],
    ['"><img src=x onerror=alert(1)>', "\"&gt;"],
  ];
  it.each(cases)("%s", (input, expected) => {
    expect(s(input)).toBe(expected);
  });

  it("keeps markup-looking text as escaped text", () => {
    const out = s("&lt;script&gt;alert(1)&lt;/script&gt;");
    expect(out).toBe("&lt;script&gt;alert(1)&lt;/script&gt;");
    const host = document.createElement("div");
    host.innerHTML = out;
    expect(host.querySelector("script")).toBeNull();
    expect(host.textContent).toBe("<script>alert(1)</script>");
  });

  it("never lets an element with an event handler or a URL attribute through", () => {
    const nasty = [
      "<b onclick=x>a</b>", "<span onmouseenter=x>a</span>", '<div><img src="x" onerror="x"></div>',
      '<p><a href="javascript:x">a</a></p>', "<ul><li><svg><a xlink:href=javascript:x>a</a></svg></li></ul>",
      "<noscript><p title=\"</noscript><img src=x onerror=alert(1)>\"></noscript>",
    ];
    for (const n of nasty) {
      const host = document.createElement("div");
      host.innerHTML = s(n);
      for (const el of host.querySelectorAll("*")) {
        for (const a of el.attributes) expect(["data-checked", "class"]).toContain(a.name);
        expect(["div", "p", "br", "b", "strong", "i", "em", "u", "s", "strike", "ul", "ol", "li", "span"]).toContain(el.localName);
      }
    }
  });
});
