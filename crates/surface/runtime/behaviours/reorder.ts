import { chord } from "@surface/keys";

const calm = matchMedia("(prefers-reduced-motion: reduce)");

export const reorder = (
  list: HTMLElement,
  moved: (item: HTMLElement, at: number, count: number) => void,
  done: () => void,
  signal: AbortSignal,
) => {
  const items = () => [...list.children] as HTMLElement[];
  const itemOf = (at: EventTarget | null) => {
    if (!(at instanceof Element)) return;
    const handle = at.closest("[data-handle]");
    return handle && items().find((item) => item.contains(handle));
  };
  let was: HTMLElement[] | undefined;
  let timer = 0;

  const slide = (el: HTMLElement, by: number) => {
    if (calm.matches) return;
    el.style.transition = "none";
    el.style.translate = `0 ${by}px`;
    void el.offsetTop;
    el.style.transition = el.style.translate = "";
  };
  const put = (item: HTMLElement, to: number) => {
    const all = items();
    const from = all.indexOf(item);
    if (to < 0 || to >= all.length || to === from) return false;
    was ??= all;
    const others = to > from ? all.slice(from + 1, to + 1) : all.slice(to, from);
    const tops = others.map((one) => one.getBoundingClientRect().top);
    to > from ? item.before(...others) : item.after(...others);
    others.forEach((one, i) => slide(one, tops[i]! - one.getBoundingClientRect().top));
    return true;
  };
  const end = () => {
    clearTimeout(timer);
    const changed = was && items().some((item, i) => item !== was![i]);
    was = undefined;
    if (changed) done();
  };
  const undo = () => {
    if (!was) return;
    const before = was.filter((item) => item.isConnected);
    const focus = document.activeElement as HTMLElement;
    clearTimeout(timer);
    was = undefined;
    list.append(...before);
    focus.focus();
  };

  list.addEventListener(
    "keydown",
    (event) => {
      const item = itemOf(event.target);
      if (!item || chord(event)) return;
      const at = items().indexOf(item);
      const to = { ArrowUp: at - 1, ArrowDown: at + 1, Home: 0, End: items().length - 1 }[event.key];
      if (event.key === "Escape" && was) {
        undo();
        event.stopPropagation();
      } else if (to === undefined) return;
      else if (put(item, to)) {
        item.scrollIntoView({ block: "nearest" });
        clearTimeout(timer);
        timer = setTimeout(end, 600);
      }
      event.preventDefault();
      moved(item, items().indexOf(item) + 1, items().length);
    },
    { signal },
  );
  list.addEventListener("focusout", (event) => itemOf(event.target) && was && !drag && end(), { signal });

  let drag: { item: HTMLElement; y: number; grab: number; on: boolean } | undefined;
  const stop = () => {
    if (!drag) return;
    const { item, on } = drag;
    drag = undefined;
    if (!on) return;
    const { top } = item.getBoundingClientRect();
    delete item.dataset.dragging;
    item.style.translate = "";
    slide(item, top - item.getBoundingClientRect().top);
    moved(item, items().indexOf(item) + 1, items().length);
    end();
  };
  list.addEventListener(
    "pointerdown",
    (event) => {
      const item = itemOf(event.target);
      if (!item || event.button || drag) return;
      end();
      (event.target as Element).setPointerCapture(event.pointerId);
      drag = { item, y: event.clientY, grab: event.clientY - item.getBoundingClientRect().top, on: false };
    },
    { signal },
  );
  list.addEventListener(
    "pointermove",
    ({ clientY }) => {
      if (!drag || (!drag.on && Math.abs(clientY - drag.y) < 4)) return;
      const { item, grab } = drag;
      drag.on = true;
      item.dataset.dragging = "";
      const all = items();
      const at = all.indexOf(item);
      const middle = clientY - grab + item.offsetHeight / 2;
      const passed = (one?: HTMLElement) => {
        if (!one) return 0;
        const { top, height } = one.getBoundingClientRect();
        return middle - top - height / 2;
      };
      if (passed(all[at + 1]) > 0) put(item, at + 1);
      else if (passed(all[at - 1]) < 0) put(item, at - 1);
      item.style.translate = "";
      item.style.translate = `0 ${clientY - grab - item.getBoundingClientRect().top}px`;
      item.scrollIntoView({ block: "nearest" });
    },
    { signal },
  );
  list.addEventListener("lostpointercapture", stop, { signal });
  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape" || !drag?.on) return;
      event.preventDefault();
      event.stopPropagation();
      undo();
      stop();
    },
    { signal, capture: true },
  );
  signal.addEventListener("abort", () => clearTimeout(timer));
};
