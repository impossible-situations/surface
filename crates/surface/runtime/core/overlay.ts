import { openers } from "@surface/core";

export type Result = { cancelled: true } | { cancelled: false; value: string };

const doc = document;
const waiting = new WeakMap<Element, (result: Result) => void>();
export const isOpen = (el: Element) => el.matches(":popover-open,[open]");

const settle = (el: Element) => {
  const value = (el as HTMLDialogElement).returnValue;
  waiting.get(el)?.(value ? { cancelled: false, value } : { cancelled: true });
  waiting.delete(el);
};

export const close = (el: HTMLElement, value?: string) => {
  if (el instanceof HTMLDialogElement) el.close(value);
  else el.hidePopover();
};

export const open = (el: HTMLElement, by?: HTMLElement) => {
  if (isOpen(el)) close(el);
  settle(el);
  if (by) openers.set(el, by);
  else openers.delete(el);
  by?.dispatchEvent(new Event("want"));
  const ended = new Promise<Result>((done) => waiting.set(el, done));
  if (el instanceof HTMLDialogElement) {
    el.returnValue = "";
    el.showModal();
  } else el.showPopover({ source: by } as any);
  return ended;
};

const returnFocus = (el: Element) => {
  let by = openers.get(el);
  for (let over; (over = by?.closest("[popover],dialog")) && !isOpen(over); ) by = openers.get(over);
  // Safari does not focus a button that is clicked, so focus can be on something around it.
  if (by?.isConnected && (doc.activeElement ?? doc.body).contains(by)) (by as HTMLElement).focus();
};
const expand = (el: Element, on: boolean) => {
  const by = openers.get(el);
  if (by?.ariaExpanded) by.ariaExpanded = String(on);
};

doc.addEventListener("beforetoggle", ({ target, newState }) => {
  if (newState === "open") return;
  expand(target as Element, false);
  if (!(target instanceof HTMLDialogElement)) settle(target as Element);
}, true);
doc.addEventListener("toggle", ({ target, newState }) => {
  if ((target as Element).matches("details")) return;
  if (newState === "open") expand(target as Element, true);
  else returnFocus(target as Element);
}, true);
doc.addEventListener("close", ({ target }) => {
  if (isOpen(target as Element)) return;
  settle(target as Element);
  returnFocus(target as Element);
}, true);
for (const el of doc.querySelectorAll(":popover-open")) expand(el, true);
