import { composing } from "@surface/keys";
import { anchor } from "@surface/overlay";

let made = 0;

type Extra = {
  ask?: (words: string, signal: AbortSignal) => Promise<unknown>;
  many?: boolean;
  chosen?: () => string[];
  found?: (count: number) => void;
};

export const listbox = (
  input: HTMLInputElement,
  list: HTMLElement,
  pick: (value: string, option: HTMLElement) => void,
  signal: AbortSignal,
  { ask, many, chosen, found }: Extra = {},
) => {
  const options = () => [...list.querySelectorAll<HTMLElement>("[role=option]:not([data-none])")];
  const visible = (all: HTMLElement[]) => all.filter((option) => !option.hidden && option.ariaDisabled !== "true");
  let at: HTMLElement | undefined;
  let early = false;
  let typed = !list.popover;
  let asking: AbortController | undefined;
  let timer = 0;

  const mark = (on: boolean) => {
    if (!at) return;
    at.toggleAttribute("data-at", on);
    if (!chosen) at.ariaSelected = String(on);
  };
  const paint = (all = options()) => {
    const values = chosen?.();
    if (values) for (const option of all) option.ariaSelected = String(values.includes(option.dataset.value!));
  };
  const point = (next?: HTMLElement) => {
    mark(false);
    at = next;
    mark(true);
    if (at) {
      at.id ||= `surface-opt-${++made}`;
      at.scrollIntoView({ block: "nearest" });
      input.setAttribute("aria-activedescendant", at.id);
    } else input.removeAttribute("aria-activedescendant");
  };
  const stop = () => {
    clearTimeout(timer);
    early = false;
    asking?.abort();
    list.ariaBusy = null;
  };
  const open = (on: boolean) => {
    if (list.popover) {
      if (on && !list.isConnected) return;
      list.togglePopover(on);
      if (on) anchor(list, input, "below", true);
    }
    input.ariaExpanded = String(on);
    if (!on) point();
  };
  const filter = () => {
    const want = typed ? input.value.trim().toLowerCase() : "";
    const all = options();
    if (!ask)
      for (const option of all) option.hidden = !` ${option.textContent!.trim().toLowerCase().replace(/\s+/g, " ")}`.includes(` ${want}`);
    const rows = visible(all);
    open(rows.length > 0 || !!list.querySelector("[data-none]"));
    paint(all);
    point((!typed && !many && rows.find((option) => option.ariaSelected === "true")) || rows[0]);
    found?.(rows.length);
    if (early && at) choose(at);
  };
  const find = () => {
    if (!ask) return filter();
    clearTimeout(timer);
    asking?.abort();
    asking = new AbortController();
    const mine = AbortSignal.any([signal, asking.signal]);
    list.ariaBusy = "true";
    const go = () =>
      ask(typed ? input.value.trim() : "", mine)
        .catch((error) => mine.aborted || reportError(error))
        .finally(() => mine.aborted || (list.ariaBusy = null));
    timer = setTimeout(go, typed ? 150 : 0);
  };
  const choose = (option: HTMLElement) => {
    early = false;
    typed = !list.popover;
    if (list.popover && !many) open(false);
    pick(option.dataset.value!, option);
    paint();
  };
  const move: Record<string, (rows: HTMLElement[], i: number) => HTMLElement | undefined> = {
    ArrowDown: (rows, i) => rows[(i + 1) % rows.length],
    ArrowUp: (rows, i) => rows.at(i < 1 ? -1 : i - 1),
  };

  if (list.popover) {
    open(false);
    input.addEventListener(
      "blur",
      () => {
        stop();
        open(false);
      },
      { signal },
    );
    input.addEventListener("click", () => input.ariaExpanded !== "true" && find(), { signal });
    if (document.activeElement === input && input.value !== input.defaultValue) {
      typed = true;
      find();
    }
  } else filter();
  input.addEventListener(
    "input",
    () => {
      early = false;
      typed = true;
      find();
    },
    { signal },
  );
  list.addEventListener(
    "surface:filled",
    () => {
      if (list.popover && document.activeElement !== input) return;
      filter();
    },
    { signal },
  );
  input.addEventListener(
    "keydown",
    (event) => {
      if (composing(event)) return;
      const step = move[event.key];
      if (step) {
        if (input.ariaExpanded !== "true") find();
        else {
          const rows = visible(options());
          point(step(rows, rows.indexOf(at!)));
        }
      } else if (event.key === "Enter" && (list.ariaBusy === "true" || (!at && !list.popover && !list.childElementCount))) early = true;
      else if (event.key === "Enter" && at) choose(at);
      else if (event.key === "Escape" && list.popover && input.ariaExpanded === "true") open(false);
      else {
        if (event.key === "Tab" && list.popover) open(false);
        return;
      }
      event.preventDefault();
    },
    { signal },
  );
  list.addEventListener("pointerdown", (event) => event.preventDefault(), { signal });
  list.addEventListener(
    "click",
    (event) => {
      const option = (event.target as Element).closest<HTMLElement>("[role=option]:not([data-none])");
      if (option && option.ariaDisabled !== "true") choose(option);
    },
    { signal },
  );
  signal.addEventListener("abort", stop);
  return () => paint();
};
