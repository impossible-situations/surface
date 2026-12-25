import { openers } from "@surface/core";

export type Result = { cancelled: true } | { cancelled: false; value: string };

const doc = document;
const anchored = CSS.supports("position-area: block-end");
const waiting = new WeakMap<Element, (result: Result) => void>();
export const isOpen = (el: Element) => el.matches(":popover-open,[open]");

export const place = (el: HTMLElement, x: number, y: number) => {
  el.dataset.at = "point";
  el.style.margin = "0";
  el.style.left = `${Math.max(8, Math.min(x, innerWidth - el.offsetWidth - 8))}px`;
  el.style.top = `${Math.max(8, Math.min(y, innerHeight - el.offsetHeight - 8))}px`;
};

export const anchor = (el: HTMLElement, by?: Element, side: "below" | "above" | "end" | "right" = "below", matchWidth = false) => {
  if (anchored || !by) return;
  const { left, right, top, bottom, width } = by.getBoundingClientRect();
  if (matchWidth) el.style.minInlineSize = `${width}px`;
  if (side === "right") place(el, right + el.offsetWidth > innerWidth ? left - el.offsetWidth : right, top);
  else if (side === "end") place(el, right - el.offsetWidth, bottom + 4);
  else if (side === "above") {
    const fits = top - el.offsetHeight - 4 >= 8 || bottom + 4 + el.offsetHeight > innerHeight;
    place(el, left + (width - el.offsetWidth) / 2, fits ? top - el.offsetHeight - 4 : bottom + 4);
  } else {
    const fits = bottom + 4 + el.offsetHeight <= innerHeight || top - 4 - el.offsetHeight < 8;
    place(el, left, fits ? bottom + 4 : top - el.offsetHeight - 4);
  }
};

const answer = (el: Element) => {
  const value = el instanceof HTMLDialogElement ? el.returnValue : "";
  waiting.get(el)?.(value ? { cancelled: false, value } : { cancelled: true });
  waiting.delete(el);
};

export const close = (el: HTMLElement, value?: string) => {
  if (el instanceof HTMLDialogElement) el.close(value);
  else el.hidePopover();
};

export const open = (el: HTMLElement, by?: HTMLElement) => {
  if (isOpen(el)) close(el);
  answer(el);
  if (by) openers.set(el, by);
  else openers.delete(el);
  by?.dispatchEvent(new Event("surface:want"));
  const ended = new Promise<Result>((done) => waiting.set(el, done));
  if (el instanceof HTMLDialogElement) {
    el.returnValue = "";
    el.showModal();
  } else el.showPopover({ source: by });
  return ended;
};

const returnFocus = (el: Element) => {
  if (isOpen(el)) return;
  const from = openers.get(el);
  let by = from;
  for (let over; (over = by?.closest("[popover],dialog")) && !isOpen(over);) by = openers.get(over);
  by ??= from;
  const at = doc.activeElement ?? doc.body;
  if (by?.isConnected && (at.contains(by) || el.contains(at))) (by as HTMLElement).focus();
};
const expand = (el: Element, on: boolean) => {
  const by = openers.get(el);
  if (by?.ariaExpanded) by.ariaExpanded = String(on);
};

doc.addEventListener(
  "beforetoggle",
  ({ target, newState }) => {
    if (newState === "open") return;
    expand(target as Element, false);
    if (!anchored && target instanceof HTMLElement && target.dataset.at === "point") {
      delete target.dataset.at;
      target.style.left = target.style.top = target.style.margin = target.style.minInlineSize = "";
    }
    if (!(target instanceof HTMLDialogElement)) answer(target as Element);
  },
  true,
);
doc.addEventListener(
  "toggle",
  ({ target, newState }) => {
    if ((target as Element).matches("details")) return;
    if (newState === "open") {
      expand(target as Element, true);
      if (!anchored && target instanceof HTMLElement && target.matches("[popover]:not([role=menu])") && target.dataset.at !== "point") {
        const by = openers.get(target);
        if (by) anchor(target, by, target.dataset.side === "start" ? "below" : "end");
      }
    } else returnFocus(target as Element);
  },
  true,
);
doc.addEventListener(
  "close",
  ({ target }) => {
    if (isOpen(target as Element)) return;
    answer(target as Element);
    returnFocus(target as Element);
  },
  true,
);
for (const el of doc.querySelectorAll(":popover-open")) expand(el, true);
