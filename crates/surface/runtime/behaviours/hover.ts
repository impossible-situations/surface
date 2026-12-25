import { anchor } from "@surface/overlay";

const doc = document;
const AGAIN = 400;
const focusable =
  "a[href],button:not(:disabled),input:not(:disabled),select:not(:disabled),textarea:not(:disabled),[tabindex]:not([tabindex='-1'])";
let closed = -AGAIN;

type Waits = { open: number; close: number };

export const hover = (by: HTMLElement, over: HTMLElement, waits: Waits, signal: AbortSignal, first?: () => void) => {
  let timer = 0;
  const open = () => over.matches(":popover-open");
  const show = () => {
    if (open() || !by.isConnected) return;
    first?.();
    over.showPopover({ source: by });
    anchor(over, by, over.dataset.side === "end" ? "right" : over.role === "tooltip" ? "above" : "below");
  };
  const hide = () => {
    clearTimeout(timer);
    if (!open()) return;
    closed = performance.now();
    over.hidePopover();
  };
  const soon = (run: () => void, wait: number) => {
    clearTimeout(timer);
    timer = setTimeout(run, wait);
  };
  const enter = () => soon(show, performance.now() - closed < AGAIN ? 0 : waits.open);
  const leave = () => soon(() => (over.contains(doc.activeElement) || by.contains(doc.activeElement) ? undefined : hide()), waits.close);

  for (const el of [by, over]) {
    el.addEventListener("pointerenter", ({ pointerType }) => pointerType !== "touch" && (el === by ? enter() : clearTimeout(timer)), {
      signal,
    });
    el.addEventListener("pointerleave", leave, { signal });
    el.addEventListener("focusout", leave, { signal });
  }
  by.addEventListener("focusin", () => by.matches(":focus-visible,:has(:focus-visible)") && enter(), { signal });
  by.addEventListener("pointerdown", hide, { signal });
  doc.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape" || !open()) return;
      event.preventDefault();
      event.stopPropagation();
      if (over.contains(doc.activeElement)) (by.matches(focusable) ? by : by.querySelector<HTMLElement>(focusable))?.focus();
      hide();
    },
    { signal, capture: true },
  );
  signal.addEventListener("abort", hide);
  if (by.matches(":hover") || by.contains(doc.activeElement)) enter();
};
