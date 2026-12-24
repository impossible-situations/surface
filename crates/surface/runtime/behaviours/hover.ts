const doc = document;
const AGAIN = 400;
let closed = -AGAIN;

type Waits = { open: number; close: number };

export const hover = (by: HTMLElement, over: HTMLElement, waits: Waits, signal: AbortSignal, first?: () => void) => {
  let timer = 0;
  const open = () => over.matches(":popover-open");
  const show = () => {
    if (open() || !by.isConnected) return;
    first?.();
    over.showPopover({ source: by } as any);
  };
  const hide = () => {
    clearTimeout(timer);
    if (!open()) return;
    closed = performance.now();
    over.hidePopover();
  };
  const soon = (run: () => void, wait: number) => {
    clearTimeout(timer);
    timer = setTimeout(run, wait) as unknown as number;
  };
  const enter = () => soon(show, performance.now() - closed < AGAIN ? 0 : waits.open);
  const leave = () => soon(() => (over.contains(doc.activeElement) ? undefined : hide()), waits.close);

  for (const el of [by, over]) {
    el.addEventListener("pointerenter", ({ pointerType }) => pointerType !== "touch" && (el === by ? enter() : clearTimeout(timer)), { signal });
    el.addEventListener("pointerleave", leave, { signal });
    el.addEventListener("focusout", leave, { signal });
  }
  by.addEventListener("focusin", () => by.matches(":focus-visible,:has(:focus-visible)") && enter(), { signal });
  by.addEventListener("pointerdown", hide, { signal });
  doc.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !open()) return;
    event.preventDefault();
    event.stopPropagation();
    if (over.contains(doc.activeElement)) (by.matches("a,button") ? by : by.querySelector<HTMLElement>("a,button"))?.focus();
    hide();
  }, { signal, capture: true });
  signal.addEventListener("abort", hide);
  if (by.matches(":hover") || by.contains(doc.activeElement)) enter();
};
