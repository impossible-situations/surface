import { doc, on, touch } from "./shared/dom.ts";

type Module = { mount?: (el: any) => void };
export const served = new WeakMap<Element, Element>();
export const views = new WeakMap<Element, (state: string) => void>();
export const openers = new WeakMap<Element, Element>();
export const page = {
  leaving: false,
  guard: (_event: any) => false,
  guess: undefined as undefined | ((form: HTMLFormElement, by: HTMLElement | null) => Promise<void>),
};

const waking = new WeakMap<Element, Promise<unknown>>();
const awake = new WeakSet<Element>();
const waiting = new Set<Element>();
const wake = (el: HTMLElement) => {
  let started = waking.get(el);
  if (!started) {
    started = Promise.all(el.dataset.island!.split(" ").map((name) => import(name) as Promise<Module>)).then(
      (modules) => {
        for (const { mount } of modules) mount?.(el);
        awake.add(el);
        waiting.delete(el);
      },
      (error) => {
        waking.delete(el);
        throw error;
      },
    );
    waking.set(el, started);
  }
  return started;
};
const island = "[data-island]";
const asleep = (el: Element | null | undefined): el is HTMLElement => !!(el as HTMLElement | null)?.dataset.island && !awake.has(el!);
const wakeIn = (el: Element | null) => {
  if (!el) return;
  if (asleep(el)) void wake(el);
  for (const one of el.querySelectorAll(island)) if (asleep(one)) void wake(one);
};
export const target = (el: Element) => doc.getElementById(el.getAttribute("popovertarget") ?? el.getAttribute("commandfor") ?? "");
const opens = "[popovertarget],[commandfor]";

on(
  "pointerover focusin click",
  ({ target: at }) => {
    if (!waiting.size || !(at instanceof Element)) return;
    const area = at.closest("[data-area]");
    const by = at.closest(opens);
    wakeIn(area);
    wakeIn(by && target(by));
    for (const control of area?.querySelectorAll(opens) ?? []) wakeIn(target(control));
    for (let el: Element | null | undefined = at.closest(island); el; el = el.parentElement?.closest(island)) if (asleep(el)) void wake(el);
  },
  { passive: true },
);

on(
  "click",
  (event) => {
    const at = event.target as Element;
    const by = at.closest(opens);
    const over = by && target(by);
    if (over && !over.contains(by)) openers.set(over, by);
    const hit = at.closest<HTMLElement>('[data-on^="click:"],[data-live] [type="button"]');
    const el = hit?.closest(island);
    if (!asleep(el)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    void wake(el).then(() => hit!.click());
  },
  true,
);

on(
  "keydown",
  (event) => {
    const at = event.target as HTMLElement;
    const el = at.ariaHasPopup === "menu" ? target(at) : at.closest(island);
    if (!asleep(el) || event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return;
    const keys =
      at.closest<HTMLElement>("[data-keys]")?.dataset.keys ||
      (at.role === "combobox" ? "ArrowUp|ArrowDown|Enter" : at.role === "tab" || at.ariaHasPopup === "menu" ? "Arrow|Home|End" : "");
    if (!keys || !RegExp(keys).test(event.key)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    void wake(el).then(() => (el.contains(doc.activeElement) ? doc.activeElement! : at).dispatchEvent(new KeyboardEvent("keydown", event)));
  },
  true,
);

export const idle = (fn: () => void) => void (self.requestIdleCallback ?? setTimeout)(fn);
const seen = new WeakSet<Element>();
const observer = new IntersectionObserver((entries) => {
  for (const { target: el, isIntersecting } of entries)
    if (isIntersecting) {
      observer.unobserve(el);
      void wake(el as HTMLElement);
    }
});
export const scan = () => {
  waiting.clear();
  for (const el of doc.querySelectorAll<HTMLElement>(island)) {
    if (asleep(el)) waiting.add(el);
    if (seen.has(el)) continue;
    seen.add(el);
    if (el.dataset.load === "visible") observer.observe(el);
    else if (el.dataset.load || touch) idle(() => void (asleep(el) && wake(el)));
  }
};
scan();
