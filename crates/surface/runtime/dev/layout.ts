export type Flaw = { rule: "covered" | "cut" | "wide" | "small" | "outside"; what: string; why: string };

const CONTROLS = 'a[href],button,input:not([type="hidden"]),select,textarea,summary,[tabindex="0"]';
const OVER = ":popover-open,dialog[open]";
/** The least WCAG 2.2 asks of a target, in CSS pixels. */
const LEAST = 24;

const called = (el: Element) => {
  const words = (el.getAttribute("aria-label") ?? el.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 32);
  return `<${el.localName}${el.classList[0] ? ` class="${el.classList[0]}"` : ""}>${words ? ` "${words}"` : ""}`;
};
const seen = (el: Element) => el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && el.getBoundingClientRect().width > 0;

/** Centres an element in each box that scrolls around it. The browser's own way would also scroll a page that frames this one. */
const bring = (win: Window & typeof globalThis, el: Element) => {
  for (let at = el.parentElement; at; at = at.parentElement) {
    const root = at === win.document.documentElement;
    if (!root && !/auto|scroll/.test(win.getComputedStyle(at).overflowY)) continue;
    const { top, height } = el.getBoundingClientRect();
    const box = root ? { top: 0, height: win.innerHeight } : at.getBoundingClientRect();
    at.scrollTop += top + height / 2 - box.top - box.height / 2;
  }
};

const showing = (win: Window & typeof globalThis, el: Element) => {
  let { left, right, top, bottom } = el.getBoundingClientRect();
  let scrolls = false;
  for (let at: Element | null = el; at && !at.matches(OVER) && win.getComputedStyle(at).position !== "fixed"; ) {
    at = at.parentElement;
    if (!at || at === win.document.body || at === win.document.documentElement) break;
    const { overflowX, overflowY } = win.getComputedStyle(at);
    if (overflowX === "visible" && overflowY === "visible") continue;
    const box = at.getBoundingClientRect();
    const away = right <= box.left || left >= box.right || bottom <= box.top || top >= box.bottom;
    if (away && (/auto|scroll/.test(overflowX) || /auto|scroll/.test(overflowY))) scrolls = true;
    if (overflowX !== "visible") [left, right] = [Math.max(left, box.left), Math.min(right, box.right)];
    if (overflowY !== "visible") [top, bottom] = [Math.max(top, box.top), Math.min(bottom, box.bottom)];
  }
  return { left, right, top, bottom, scrolls };
};

export const layout = (win: Window & typeof globalThis, within: ParentNode = win.document, move = false): Flaw[] => {
  const doc = win.document;
  const flaws: Flaw[] = [];
  const say = (rule: Flaw["rule"], el: Element, why: string) => flaws.push({ rule, what: called(el), why });
  const targets = [...within.querySelectorAll<HTMLElement>(CONTROLS)].filter((el) => seen(el) && !el.closest("[inert]"));
  const boxes = new Map(targets.map((el) => [el, (el.closest("label") ?? el).getBoundingClientRect()]));
  /** WCAG 2.2 lets a target be smaller when a circle of the full size around its middle meets no other. */
  const crowded = (el: Element, { left, right, top, bottom }: DOMRect) => {
    const [x, y] = [(left + right) / 2, (top + bottom) / 2];
    return [...boxes].some(([other, b]) => other !== el && !el.contains(other) && !other.contains(el) && Math.hypot(Math.max(b.left - x, 0, x - b.right), Math.max(b.top - y, 0, y - b.bottom)) < LEAST / 2);
  };

  /** Two ranges on one line take a press on their thumbs alone, so the middle of one says nothing. */
  const byThumb = (el: Element) => el.matches("input[type=range]") && win.getComputedStyle(el).pointerEvents === "none";

  for (const el of targets) {
    if (move) bring(win, el);
    const box = showing(win, el);
    const [x, y] = [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
    if (!box.scrolls) {
      if (box.right - box.left < 1 || box.bottom - box.top < 1) say("cut", el, "nothing of it shows");
      else if (x < 0 || x > win.innerWidth) say("outside", el, `it is past the edge of the page, at ${Math.round(x)} of ${win.innerWidth}`);
      else if (y >= 0 && y <= win.innerHeight && !byThumb(el)) {
        const top = doc.elementFromPoint(x, y);
        if (top && !el.contains(top) && !top.contains(el) && !(top.closest("label") as HTMLLabelElement | null)?.control?.isSameNode(el)) say("covered", el, `${called(top)} is on top of it`);
      }
    }
    const { display, textOverflow } = win.getComputedStyle(el);
    const whole = boxes.get(el)!;
    if (display !== "inline" && Math.min(whole.width, whole.height) < LEAST - 0.5 && crowded(el, whole)) say("small", el, `it is ${Math.round(whole.width)} by ${Math.round(whole.height)}, and a finger needs ${LEAST}`);
    if (/^(a|button|summary)$/.test(el.localName) && display !== "inline" && textOverflow !== "ellipsis" && el.scrollWidth > el.clientWidth + 1) say("cut", el, "its words are wider than it is");
  }
  for (const el of within.querySelectorAll("h1,h2,h3,th,label"))
    if (seen(el) && win.getComputedStyle(el).textOverflow !== "ellipsis" && el.clientWidth > 1 && el.scrollWidth > el.clientWidth + 1) say("cut", el, "its words are wider than it is");

  if (within === doc && doc.documentElement.scrollWidth > win.innerWidth + 1) {
    const past = [...doc.body.querySelectorAll("*")].filter((el) => seen(el) && !showing(win, el).scrolls && showing(win, el).right > win.innerWidth + 1);
    say("wide", past.at(-1) ?? doc.body, `the page scrolls sideways, to ${doc.documentElement.scrollWidth} of ${win.innerWidth}`);
  }
  if (move && targets[0]) bring(win, targets[0]);
  return flaws;
};

const still = async (win: Window) => {
  await new Promise((done) => setTimeout(done, 120));
  await Promise.allSettled(win.document.getAnimations().filter((a) => a.effect?.getComputedTiming().iterations !== Infinity).map((a) => a.finished));
};

export const overlays = async (win: Window & typeof globalThis): Promise<Flaw[]> => {
  const doc = win.document;
  const flaws: Flaw[] = [];
  const done = new Set<Element>();
  for (const by of doc.querySelectorAll<HTMLElement>('[popovertarget],[command="show-modal"]')) {
    const over = doc.getElementById(by.getAttribute("popovertarget") ?? by.getAttribute("commandfor") ?? "") as any;
    if (!over || done.has(over) || over.contains(by) || !seen(by) || by.closest("[inert]")) continue;
    done.add(over);
    bring(win, by);
    by.click();
    await still(win);
    if (!over.matches(OVER)) {
      flaws.push({ rule: "covered", what: called(by), why: "pressing it opened nothing" });
      continue;
    }
    const { left, right, top, bottom } = over.getBoundingClientRect();
    if (left < -1 || top < -1 || right > win.innerWidth + 1 || bottom > win.innerHeight + 1)
      flaws.push({ rule: "outside", what: called(over), why: `opened, it spans ${[left, right].map(Math.round).join(" to ")} across and ${[top, bottom].map(Math.round).join(" to ")} down, on a page of ${win.innerWidth} by ${win.innerHeight}` });
    flaws.push(...layout(win, over));
    over.localName === "dialog" ? over.close() : over.hidePopover();
    await still(win);
  }
  return flaws;
};

export const settled = async (win: Window) => {
  await win.document.fonts.ready;
  await still(win);
};
