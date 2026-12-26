import { served, views } from "@surface/core";
import { doc } from "../shared/dom.ts";
import { drawn, edited, fields, first, redraw, starts, ticks, unsent } from "./fields.ts";

const attributes = (from: Element, to: Element) => {
  const folds = from.localName === "details";
  for (const { name, value } of to.attributes)
    if (from.getAttribute(name) !== value && !(folds && name === "open")) from.setAttribute(name, value);
  for (const { name } of [...from.attributes])
    if (!to.hasAttribute(name) && !(name === "open" || name === "data-own" || name === "data-state")) from.removeAttribute(name);
};

export const takeOut = (el: ChildNode) => el.parentNode?.removeChild(el);
const keyOf = (node: Node) => (node as Element).getAttribute?.("id") || (node as HTMLElement).dataset?.key;
const own = (node: Node) => (node as HTMLElement).dataset?.own;
const runs = (node: Node) => (node as HTMLElement).dataset?.island;
export const same = (a: Node, b: Node) =>
  a.nodeName === b.nodeName &&
  keyOf(a) === keyOf(b) &&
  (runs(a) === runs(b) || (b as HTMLElement).dataset.same !== undefined) &&
  !(own(a) && (b as HTMLElement).dataset.from && own(a) !== (b as HTMLElement).dataset.from);
export const match = { whole: false, lost: false };
export const older = (a: Element, b: Element) =>
  !match.whole && +(a as HTMLElement).dataset.version! < +(b as HTMLElement).dataset.version!;

const fillGaps = (was: Element, to: Element) => {
  const gaps = to.querySelectorAll("[data-same]");
  if (!gaps.length) return;
  const kept = new Map([...was.querySelectorAll("[id],[data-key]")].map((el) => [keyOf(el), el]));
  for (const gap of gaps) {
    const k = keyOf(gap);
    const hit = k && kept.get(k);
    if (hit && same(hit, gap)) gap.replaceWith(hit.cloneNode(true));
    else match.lost = true;
  }
};
const merge = (from: Element, was: Element, to: Element) => {
  if (was.isEqualNode(to)) return unsent(from);
  if (from.matches(fields) && (drawn.has(from) || starts(was) !== starts(to))) {
    drawn.set(from, starts(to));
    redraw(from);
  }
  for (const { name, value } of to.attributes) if (was.getAttribute(name) !== value) from.setAttribute(name, value);
  for (const { name } of was.attributes) if (!to.hasAttribute(name)) from.removeAttribute(name);
  const [now, old, next] = [from, was, to].map((el) => [...el.childNodes]) as [ChildNode[], ChildNode[], ChildNode[]];
  const alike = (a: ChildNode[], b: ChildNode[]) => a.length === b.length && a.every((n, i) => n.nodeName === b[i]!.nodeName);
  if (!alike(now, old)) return;
  if (!alike(old, next)) return from.replaceChildren(...next.map((n) => n.cloneNode(true)));
  now.forEach((node, i) => {
    if (node.nodeType === 1) merge(node as Element, old[i] as Element, next[i] as Element);
    else if (old[i]!.nodeValue !== next[i]!.nodeValue) node.nodeValue = next[i]!.nodeValue;
  });
};

export const put = (list: Element, el: Node, before: Node | null) => {
  if ((list as any).moveBefore && el.isConnected) return (list as any).moveBefore(el, before);
  const at = doc.activeElement as HTMLElement | null;
  list.insertBefore(el, before);
  if (at !== doc.activeElement && el.contains(at)) at!.focus({ preventScroll: true });
};
export const place = (list: Element, el: Element, at = "end") => {
  const ref = at === "start" ? list.firstElementChild : at === "end" ? null : doc.getElementById(at);
  const before = ref && ref.parentNode === list ? ref : null;
  if (el !== before && (el.parentNode !== list || el.nextElementSibling !== before)) put(list, el, before);
};

export const morph = (from: Element, to: Element): boolean => {
  if ((to as HTMLElement).dataset.same !== undefined) return (unsent(from), true);
  drawn.delete(from);
  if ((from as HTMLElement).dataset.held !== undefined) return (((from as HTMLElement).dataset.held = "missed"), false);
  if (older(to, from) || (own(from) && own(from) === (to as HTMLElement).dataset.from)) return false;
  const was = served.get(from);
  if (was) {
    fillGaps(was, to);
    merge(from, was, to);
    served.set(from, to);
    return true;
  }
  const give = views.get(from);
  if (give) return (give(to.querySelector("script")!.textContent!), true);
  if (from.isEqualNode(to) && !from.querySelector(fields)) return true;
  const field = from as HTMLInputElement;
  const mine = edited(field);
  attributes(from, to);
  if (from.localName === "textarea") {
    field.defaultValue = (to as HTMLTextAreaElement).defaultValue;
    if (!mine) field.value = field.defaultValue;
    return true;
  }
  if (!mine && ticks(field)) field.checked = field.defaultChecked;
  else if (!mine && from.localName !== "output" && field.type !== "file" && "defaultValue" in from)
    field.value = field.defaultValue = (to as HTMLInputElement).defaultValue;
  const chosen = from.localName === "select" ? new Set([...(from as HTMLSelectElement).selectedOptions].map((o) => o.value)) : null;
  children(from, to);
  if (from.localName !== "select") return true;
  const list = from as HTMLSelectElement;
  if (mine && chosen) for (const option of list.options) option.selected = chosen.has(option.value);
  else if (list.multiple) for (const option of list.options) option.selected = option.defaultSelected;
  else list.selectedIndex = first(list);
  return true;
};

const children = (from: Element, to: ParentNode) => {
  if (!from.firstElementChild && !to.firstElementChild) {
    const text = to.textContent;
    if (from.textContent !== text) from.textContent = text;
    return;
  }
  const keyed = new Map<string, Element>();
  const wanted = new Set([...to.childNodes].map(keyOf));
  for (const child of [...from.children]) {
    const key = keyOf(child);
    if (key && wanted.has(key)) keyed.set(key, child);
    else if (key) takeOut(child);
  }
  let at = from.firstChild;
  for (const next of [...to.childNodes]) {
    const key = keyOf(next);
    let hit: Node | null | undefined = key ? keyed.get(key) : at;
    while (!key && hit && !same(hit, next)) hit = keyOf(hit) ? hit.nextSibling : null;
    if (hit && same(hit, next)) {
      if (hit === at) at = at.nextSibling;
      else if (at && key && hit === at.nextSibling) {
        put(from, at, null);
        at = hit.nextSibling;
      } else put(from, hit, at);
      if (hit.nodeType === 1) morph(hit as Element, next as Element);
      else if (hit.nodeValue !== next.nodeValue) hit.nodeValue = next.nodeValue;
    } else {
      match.lost ||= next.nodeType === 1 && ((next as Element).matches("[data-same]") || !!(next as Element).querySelector("[data-same]"));
      from.insertBefore(next, at);
    }
  }
  while (at) {
    const next: ChildNode | null = at.nextSibling;
    takeOut(at);
    at = next;
  }
};
