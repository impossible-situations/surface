import { openers } from "@surface/core";
import { along } from "@surface/keys";
import { anchor, close, isOpen, open, place } from "@surface/overlay";
import { typeahead } from "@surface/typeahead";

const role = '[role^="menuitem"]';
const doc = document;
type At = [number, number];

export const menu = (list: HTMLElement, signal: AbortSignal) => {
  const mine = `[popovertarget="${CSS.escape(list.id)}"]`;
  const owner = (el: Element) => el.closest("[role=menu]");
  const leave = () => {
    (openers.get(list) as HTMLElement | undefined)?.focus();
    close(list);
  };
  const items = () =>
    [...list.querySelectorAll<HTMLButtonElement>(role)].filter(
      (item) => !item.disabled && item.ariaDisabled !== "true" && owner(item) === list,
    );
  const above = list.parentElement!.closest<HTMLElement>("[role=menu]");
  const search = typeahead();
  let start: number | undefined = 0;
  let point: At | undefined;

  const enter = () => {
    if (start === undefined) return;
    const all = items();
    if (!all.includes(doc.activeElement as HTMLButtonElement)) all.at(start)?.focus();
  };
  const opened = () => {
    const by = openers.get(list);
    if (point) place(list, ...point);
    else if (by) anchor(list, by, above ? "right" : list.dataset.side === "start" ? "below" : "end");
    enter();
  };
  const show = (by: HTMLElement, from?: number, at?: At) => {
    if (isOpen(list)) close(list);
    if (at) {
      for (const other of doc.querySelectorAll<HTMLElement>("[role=menu]:popover-open")) if (other !== list) close(other);
      list.popover = "manual";
    }
    start = from;
    point = at;
    void open(list, by);
  };
  const hear = <K extends keyof HTMLElementEventMap>(
    on: Document | HTMLElement,
    type: K,
    fn: (event: HTMLElementEventMap[K]) => void,
    capture = false,
  ) => on.addEventListener(type, fn as EventListener, { signal, capture });

  hear(doc, "keydown", (event) => {
    const { key } = event;
    if (key === "Escape" && list.popover === "manual" && isOpen(list)) {
      event.preventDefault();
      return leave();
    }
    const by = (event.target as Element).closest<HTMLElement>(mine);
    if (!by || (above ? along(by, key) !== 1 : key !== "ArrowDown" && key !== "ArrowUp")) return;
    event.preventDefault();
    show(by, key === "ArrowUp" ? -1 : 0);
  });

  const asked = (target: EventTarget | null) => (target as Element).closest("[data-area]")?.querySelector<HTMLElement>(mine);
  let press = 0;
  let from: At = [0, 0];
  let hovered = false;
  const cancel = () => {
    clearTimeout(press);
    press = 0;
  };
  const later = (run: () => void, ms = 100) => {
    cancel();
    press = setTimeout(() => {
      press = 0;
      run();
    }, ms);
  };
  if (!above) {
    hear(doc, "contextmenu", (event) => {
      const by = asked(event.target);
      if (!by || event.defaultPrevented) return;
      event.preventDefault();
      cancel();
      const { clientX, clientY } = event as MouseEvent;
      show(by, 0, clientX || clientY ? [clientX, clientY] : undefined);
    });
    hear(doc, "pointerdown", (event) => {
      if (isOpen(list) && list.popover === "manual" && !list.contains(event.target as Node)) close(list);
      const by = event.pointerType === "touch" && event.isPrimary && asked(event.target);
      from = [event.clientX, event.clientY];
      cancel();
      if (by) later(() => show(by, 0, from), 500);
    });
    hear(doc, "pointermove", ({ clientX, clientY }) => press && Math.hypot(clientX - from[0], clientY - from[1]) > 10 && cancel());
    for (const type of ["pointerup", "pointercancel"] as const) hear(doc, type, cancel);
  } else {
    const nearing = (x: number, y: number) => {
      const { left, right, top, bottom } = list.getBoundingClientRect();
      const part = (x - from[0]) / ((from[0] < left ? left : right) - from[0]);
      return part >= 0 && part <= 1 && y > from[1] + (top - 8 - from[1]) * part - 4 && y < from[1] + (bottom + 8 - from[1]) * part + 4;
    };
    const over = (by: HTMLElement) => {
      if (isOpen(list)) return cancel();
      later(() => {
        hovered = true;
        show(by);
      });
    };
    hear(
      above,
      "pointermove",
      (event) => {
        const { target, clientX, clientY, pointerType } = event;
        if (pointerType === "touch") return;
        if (list.contains(target as Node)) return cancel();
        const by = (target as Element).closest<HTMLElement>(mine);
        if (by) {
          if (!isOpen(list) && from[0] === clientX && from[1] === clientY) return;
          from = [clientX, clientY];
          return over(by);
        }
        if (!isOpen(list)) return cancel();
        if (!nearing(clientX, clientY)) return close(list);
        event.stopPropagation();
        later(() => {
          close(list);
          (target as Element).closest<HTMLElement>(role)?.focus();
        });
      },
      true,
    );
    hear(
      above,
      "click",
      (event) => {
        if (!hovered || !(event.target as Element).closest(mine)) return;
        event.preventDefault();
        hovered = false;
        start = 0;
        enter();
      },
      true,
    );
    const by = above.querySelector<HTMLElement>(mine);
    if (by?.matches(":hover")) over(by);
  }

  hear(list, "beforetoggle", (event) => {
    if ((event as ToggleEvent).newState !== "open") {
      start = 0;
      return (point = undefined);
    }
    delete list.dataset.at;
    list.removeAttribute("style");
    if (point) list.dataset.at = "point";
  });
  hear(list, "toggle", (event) => {
    if (event.target !== list) return;
    if ((event as ToggleEvent).newState === "open") opened();
    else {
      list.popover = "auto";
      hovered = false;
    }
  });
  list.addEventListener("surface:filled", () => isOpen(list) && opened(), { signal });
  hear(list, "keydown", (event) => {
    const { key } = event;
    if (key === "Tab") return close(list);
    if (owner(event.target as Element) !== list) return;
    const all = items();
    const at = all.indexOf(doc.activeElement as HTMLButtonElement);
    if (key === "Escape" || (above && along(list, key) === -1)) {
      event.preventDefault();
      event.stopPropagation();
      return leave();
    }
    const next =
      key === "ArrowDown"
        ? all[(at + 1) % all.length]
        : key === "ArrowUp"
          ? all.at(at < 1 ? -1 : at - 1)
          : key === "Home"
            ? all[0]
            : key === "End"
              ? all.at(-1)
              : search(event, all, at);
    if (!next) return;
    event.preventDefault();
    next.focus();
  });
  hear(list, "pointermove", ({ target }) => {
    const item = (target as Element).closest<HTMLElement>(role);
    if (item && owner(item) === list && item !== doc.activeElement) item.focus();
  });
  hear(list, "click", ({ target }) => {
    const item = (target as Element).closest(role);
    if (item && item.ariaHasPopup !== "menu") queueMicrotask(() => isOpen(list) && close(list));
  });
  signal.addEventListener("abort", cancel);
  if (isOpen(list)) opened();
};
