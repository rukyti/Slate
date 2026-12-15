import { describe, expect, it } from "vitest";
import { focusables, moveFocus, trapTab } from "../../src/utils/focus";

function box(html: string): HTMLDivElement {
  const el = document.createElement("div");
  el.tabIndex = -1;
  el.innerHTML = html;
  document.body.replaceChildren(el);
  return el;
}

const tab = (shiftKey = false) => new KeyboardEvent("keydown", { key: "Tab", shiftKey, cancelable: true });

describe("focus helpers", () => {
  it("lists only enabled, tabbable elements", () => {
    const el = box('<button id="a"></button><button disabled></button><input id="b"><span tabindex="-1"></span><span id="c" tabindex="0"></span>');
    expect(focusables(el).map((e) => e.id)).toEqual(["a", "b", "c"]);
  });

  it("wraps Tab and Shift+Tab at the ends", () => {
    const el = box('<button id="a"></button><button id="b"></button>');
    const [a, b] = focusables(el);
    b.focus();
    let e = tab();
    trapTab(e, el);
    expect(e.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(a);

    e = tab(true);
    trapTab(e, el);
    expect(document.activeElement).toBe(b);

    // From the dialog box itself, Shift+Tab goes to the last control instead of leaving.
    el.focus();
    trapTab(tab(true), el);
    expect(document.activeElement).toBe(b);
  });

  it("leaves Tab alone in the middle", () => {
    const el = box('<button></button><button id="mid"></button><button></button>');
    (el.querySelector("#mid") as HTMLElement).focus();
    const e = tab();
    trapTab(e, el);
    expect(e.defaultPrevented).toBe(false);
  });

  it("moves through a menu and wraps", () => {
    const el = box('<button id="a"></button><button id="b"></button>');
    const list = focusables(el);
    moveFocus(list, 1);
    expect(document.activeElement?.id).toBe("a");
    moveFocus(list, -1);
    expect(document.activeElement?.id).toBe("b");
    moveFocus(list, 1);
    expect(document.activeElement?.id).toBe("a");
  });
});
