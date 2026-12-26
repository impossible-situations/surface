import { views } from "@surface/core";
import { arrive, calm, slide, tops } from "./shared/slide.ts";

type Scope = any[];
type Fn = (...scope: any[]) => any;
type Run = () => void;
type Touch = (notify?: boolean) => void;
type Bind = { el: Element; scope: Scope; runs: Run[]; early: Run[]; touch: Touch };
type Part = ((b: Bind) => void) & { block?: (scope: Scope) => any[]; keyed?: boolean };
type Row = { key: unknown; el: Element; scope: Scope; runs: Run[] };

let fresh = 0;

const { format } = new Intl.NumberFormat(document.documentElement.lang || undefined);
export const count = (n: number, one: string, many: string) => `${format(n)} ${n === 1 ? one : many}`;
export const trim = (text: string) => text.replace(/^[ \t\n\f\r]+|[ \t\n\f\r]+$/g, "");

const watch = (b: Bind, fn: Fn, put: (value: any) => void, held?: unknown) => {
  b.runs.push(() => {
    const next = fn(...b.scope);
    if (next !== held) put((held = next));
  });
};

export const text =
  (fn: Fn): Part =>
  (b) =>
    watch(b, fn, (v) => (b.el.textContent = v), b.el.textContent);

export const attr = (name: string, fn: Fn): Part => {
  const word = /^(aria-|data-|draggable$|spellcheck$)/.test(name);
  const keep = /^(data-|value$|alt$)/.test(name);
  return (b) =>
    watch(b, fn, (v) => {
      const next = typeof v === "boolean" && !word ? (v ? "" : null) : v === "" && !keep ? null : String(v);
      if (next === null) b.el.removeAttribute(name);
      else if (next !== b.el.getAttribute(name)) b.el.setAttribute(name, next);
    });
};

let acted = false;

export const on =
  (type: string, fn: Fn): Part =>
  ({ el, scope, touch }) =>
    el.addEventListener(type, () => {
      fn(...scope);
      acted = !calm.matches;
      try {
        touch(type !== "input" && type !== "change");
      } finally {
        acted = false;
      }
    });

const input =
  (show: (el: any, value: any) => void, read: (el: any, value: any) => any, moved: (el: any) => boolean) =>
  (fn: Fn, set: Fn): Part =>
  (b) => {
    const { el, scope, early, runs } = b;
    const take = () => set(read(el, fn(...scope)), ...scope);
    if (el.isConnected && moved(el)) early.push(take);
    runs.push(() => show(el, fn(...scope)));
    el.addEventListener("input", () => (take(), b.touch()));
  };

const put = (el: any, value: string) => el.value !== value && (el.value = value);
const setChecked = (el: any, on: boolean) => el.checked !== on && (el.checked = on);
const typed = (el: any) => el.value !== el.defaultValue;
const ticked = (el: any) => el.checked !== el.defaultChecked;

export const field = input(
  put,
  (el) => el.value,
  (el) => (el.options ? !el.selectedOptions[0]?.defaultSelected : typed(el)),
);
export const number = input(
  (el, v) => document.activeElement !== el && put(el, String(v)),
  (el, v) => {
    if (el.value === "" || el.value === "-") return v;
    const n = Math.trunc(+el.value);
    return Number.isNaN(n) ? v : n;
  },
  typed,
);
export const check = input(setChecked, (el) => el.checked, ticked);
export const choice = input(
  (el, v) => setChecked(el, v === el.value),
  (el, v) => (el.checked ? el.value : v),
  ticked,
);
export const member = input(
  (el, v) => setChecked(el, v.includes(el.value)),
  (el, v) => (el.checked ? (v.includes(el.value) ? v : [...v, el.value]) : v.filter((x: string) => x !== el.value)),
  ticked,
);

const block = (items: (scope: Scope) => any[], keyed: boolean): Part => Object.assign(() => {}, { block: items, keyed });

export const when = (fn: Fn) => block((scope) => (fn(...scope) ? [0] : []), false);
export const each = (fn: Fn) => block((scope) => fn(...scope), true);

export const add = (list: any[], blank: any) =>
  list.push(
    blank && typeof blank === "object" && !Array.isArray(blank)
      ? { ...structuredClone(blank), id: `new-${++fresh}` }
      : structuredClone(blank),
  );
export const drop = (list: any[], item: unknown) => {
  const at = list.indexOf(item);
  if (at >= 0) list.splice(at, 1);
};
export const move = (list: any[], item: unknown, by: number) => {
  const from = list.indexOf(item);
  const to = from + by;
  if (from >= 0 && to >= 0 && to < list.length) list.splice(to, 0, ...list.splice(from, 1));
};

const partsOf = (table: Part[], el: Element) => (el.getAttribute("data-l")?.split(" ") ?? []).map((i) => table[+i]!);

const bind = (table: Part[], el: Element, scope: Scope, runs: Run[], early: Run[], touch: Touch, resumed: boolean) => {
  const own: Run[] = [];
  for (const part of partsOf(table, el)) part({ el, scope, runs: own, early, touch });
  let child = el.firstElementChild;
  while (child) {
    const [part] = child.localName === "template" ? partsOf(table, child) : [];
    child = part?.block
      ? repeat(table, child as HTMLTemplateElement, part, scope, runs, early, touch, resumed)
      : (bind(table, child, scope, runs, early, touch, resumed), child.nextElementSibling);
  }
  runs.push(...own);
};

const blanks = new WeakMap<Part, Element>();
const index = (table: Part[], root: ParentNode) => {
  for (const t of root.querySelectorAll<HTMLTemplateElement>("template[data-l]")) {
    const blank = t.content.firstElementChild;
    if (blank) {
      blanks.set(partsOf(table, t)[0]!, blank);
      index(table, t.content);
    }
  }
};

const repeat = (
  table: Part[],
  template: HTMLTemplateElement,
  part: any,
  scope: Scope,
  runs: Run[],
  early: Run[],
  touch: Touch,
  resumed: boolean,
) => {
  let rows: Row[] = [];
  let after = template.nextElementSibling;
  const row = (el: Element, item: any, live: boolean): Row => {
    const inner = part.keyed ? [...scope, item] : scope;
    const made: Row = { key: item.id ?? item, el, scope: inner, runs: [] };
    bind(table, el, inner, made.runs, early, touch, live);
    return made;
  };
  if (resumed) {
    for (const item of part.block(scope)) {
      const el = after!;
      after = el.nextElementSibling;
      rows.push(row(el, item, true));
    }
  }
  runs.push(() => {
    const items = part.block(scope);
    const unchanged = items.length === rows.length && items.every((item: any, i: number) => (item.id ?? item) === rows[i]!.key);
    if (unchanged) {
      if (part.keyed) {
        for (let i = 0; i < rows.length; i++) {
          const r = rows[i]!;
          for (let j = 0; j < scope.length; j++) r.scope[j] = scope[j];
          r.scope[scope.length] = items[i];
        }
      }
    } else {
      const old = new Map(rows.map((r) => [r.key, r]));
      const were = acted && part.keyed && rows.length < 200 ? tops(rows.map((r) => r.el)) : null;
      let at: Element = template;
      const keys = new Set(items.map((item: any) => item.id ?? item));
      const kept = rows.filter((r) => keys.has(r.key) || void r.el.remove());
      const end = (kept.at(-1)?.el ?? template).nextSibling;
      rows = items.map((item: any) => {
        const key = item.id ?? item;
        let r = old.get(key);
        old.delete(key);
        if (!r) r = row(blanks.get(part)!.cloneNode(true) as Element, item, false);
        if (part.keyed) {
          for (let i = 0; i < scope.length; i++) r.scope[i] = scope[i];
          r.scope[scope.length] = item;
        }
        if (at.nextElementSibling !== r.el) {
          const parent = template.parentNode as any;
          const put = (el: Element, before: Node | null) =>
            el.isConnected && parent.moveBefore ? parent.moveBefore(el, before) : parent.insertBefore(el, before);
          const over = at.nextElementSibling;
          if (over?.nextElementSibling === r.el) put(over, end);
          else put(r.el, at.nextSibling);
        }
        at = r.el;
        return r;
      });
      if (were) {
        slide(were);
        for (const { el } of rows) if (!were.has(el)) arrive(el);
      }
    }
    for (const r of rows) for (const run of r.runs) run();
  });
  return after;
};

export const live = (table: Part[]) => (root: Element) => {
  let saved = root.querySelector("script")!.textContent!;
  const scope: Scope = [JSON.parse(saved)];
  const runs: Run[] = [];
  const early: Run[] = [];
  const update = (notify?: boolean) => {
    const focus = document.activeElement as HTMLElement | null;
    for (const run of runs) run();
    if (focus !== document.activeElement && focus?.isConnected) focus.focus();
    if (notify) root.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const reset = (next: string, notify?: boolean) => {
    scope[0] = JSON.parse((saved = next));
    update(notify);
  };
  index(table, root);
  bind(table, root, scope, runs, early, update, true);
  for (const take of early) take();
  update();
  views.set(root, (next) => (next !== saved || (root as HTMLElement).dataset.state) && reset(next));
  root.addEventListener("reset", (event) => {
    event.preventDefault();
    reset(saved, true);
  });
};
