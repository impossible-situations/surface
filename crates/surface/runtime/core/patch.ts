import { page, scan, served, views } from "@surface/core";
import { toast } from "./toast.ts";

export { toast };

/** When each answer still on its way, or only just here, was asked for. */
const asking = new Set<number>();
export const request = (url: string, init: RequestInit = {}, by: (to: URL, init: RequestInit) => Promise<Response> = fetch) => {
  const to = new URL(url, location.href);
  to.searchParams.set("_format", "patch");
  to.hash = "";
  const at = performance.now();
  asking.add(at);
  return by(to, init).finally(() => setTimeout(() => asking.delete(at), 6000));
};
const doc = document;
/** Which version of each region this page has, so an answer can leave out what is already here. */
const listed = (holds = "") => holds.split(",").filter(Boolean).map((one) => one.split("=") as [string, string]);
const held = new Map(listed(doc.documentElement.dataset.holds));
export const holding = (): Record<string, string> => (held.size ? { "surface-holds": [...held].map((one) => one.join("=")).join() } : {});
const touched = (el: Element) => {
  for (const [id, is] of held) {
    const region = doc.getElementById(id);
    if (!region || el.contains(region)) held.delete(id);
    // What it depends on has not changed, but it is no longer the drawing it was.
    else if (region.contains(el)) is.includes("~") ? held.set(id, "0" + is.slice(is.indexOf("~"))) : held.delete(id);
  }
};
/** The part of what a page holds that says which drawing it is. The rest is the server's own note of what it depends on. */
const drawing = (held?: string) => held?.split("~")[0];
/** An answer left out something this page turned out not to have. */
let lost = false;
const nav = (self as any).navigation;
const rules = { createHTML: (html: string) => html };
const policy: typeof rules = (self as any).trustedTypes?.createPolicy("surface", rules) ?? rules;

const attributes = (from: Element, to: Element) => {
  const folds = from.localName === "details";
  for (const { name, value } of to.attributes)
    if (from.getAttribute(name) !== value && !(folds && name === "open")) from.setAttribute(name, value);
  for (const { name } of [...from.attributes])
    if (!to.hasAttribute(name) && !(name === "open" || name === "data-own" || name === "data-state" || name === "inert"))
      from.removeAttribute(name);
};

const keyOf = (node: Node) => (node as Element).id || (node as HTMLElement).dataset?.key;
const own = (node: Node) => (node as HTMLElement).dataset?.own;
const same = (a: Node, b: Node) =>
  a.nodeName === b.nodeName && keyOf(a) === keyOf(b) && !(own(a) && (b as HTMLElement).dataset.from && own(a) !== (b as HTMLElement).dataset.from);
let anew = false;
const older = (a: Element, b: Element) => !anew && +(a as HTMLElement).dataset.version! < +(b as HTMLElement).dataset.version!;

/** Puts what an answer left out back into it, from the drawing it was left out of. */
const whole = (was: Element, to: Element) => {
  for (const gap of to.querySelectorAll("[data-same]")) {
    const kept = [...was.querySelectorAll("[id],[data-key]")].find((el) => same(el, gap));
    if (kept) gap.replaceWith(kept.cloneNode(true));
    else lost = true;
  }
};
const merge = (from: Element, was: Element, to: Element) => {
  if (was.isEqualNode(to)) return unsent(from);
  if (from.matches(fields) && (drawn.has(from) || starts(was) !== starts(to))) {
    drawn.set(from, starts(to));
    redraw(from);
  }
  for (const { name, value } of to.attributes)
    if (was.getAttribute(name) !== value) from.setAttribute(name, value);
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

const first = (el: HTMLSelectElement) => Math.max([...el.options].findIndex((o) => o.defaultSelected), 0);
const ticks = (el: any) => el.type === "checkbox" || el.type === "radio";
export const edited = (el: any): boolean =>
  el.localName === "select" ? el.selectedIndex !== first(el) : ticks(el) ? el.checked !== el.defaultChecked : "defaultValue" in el && el.value !== el.defaultValue;
const starts = (el: any) => (el.localName === "select" ? el.options[first(el)]?.value : ticks(el) ? el.defaultChecked : el.defaultValue);
/** What the server last said a field holds, for a field that has since been sent with something else in it. */
const drawn = new WeakMap<Element, unknown>();
/** What was sent becomes the field's default, so an answer may change it unless it has been changed again since. */
export const settle = (el: any, was: any) => {
  if (!drawn.has(el)) drawn.set(el, starts(el));
  reset(el, was);
};
const reset = (el: any, was: any) => {
  if (el.localName === "select") {
    // Until someone has picked an option, making it the default also picks it.
    const chosen = [...el.selectedOptions];
    for (const option of el.options) option.defaultSelected = option.value === was;
    for (const option of chosen) option.selected = true;
  }
  else if (ticks(el)) el.defaultChecked = was;
  else if ("defaultValue" in el && el.localName !== "output") el.defaultValue = was;
};
const redraw = (el: any) => {
  if (!drawn.has(el)) return;
  const mine = edited(el);
  const was: any = drawn.get(el);
  drawn.delete(el);
  reset(el, was);
  if (mine) return;
  if (el.localName === "select") el.selectedIndex = first(el);
  else if (ticks(el)) el.checked = was;
  else el.value = was;
};
const fields = "input,textarea,select";
const unsent = (from: Element) => [from, ...from.querySelectorAll(fields)].forEach(redraw);
export const holds = (el: any) => (ticks(el) ? el.checked : el.value);

export const put = (list: Element, el: Node, before: Node | null) => {
  if ((list as any).moveBefore && el.isConnected) return (list as any).moveBefore(el, before);
  const at = doc.activeElement as HTMLElement | null;
  list.insertBefore(el, before);
  if (at !== doc.activeElement && el.contains(at)) at!.focus({ preventScroll: true });
};
export const place = (list: Element, el: Element, at = "end") => {
  const before = at === "start" ? list.firstElementChild : at === "end" ? null : doc.getElementById(at);
  if (el !== before && (el.parentNode !== list || el.nextElementSibling !== before)) put(list, el, before);
};

export const morph = (from: Element, to: Element) => {
  if ((to as HTMLElement).dataset.same !== undefined) return unsent(from);
  drawn.delete(from);
  if ((from as HTMLElement).dataset.held !== undefined) return void ((from as HTMLElement).dataset.held = "missed");
  if (older(to, from) || (own(from) && own(from) === (to as HTMLElement).dataset.from)) return;
  const was = served.get(from);
  if (was) {
    whole(was, to);
    merge(from, was, to);
    served.set(from, to);
    return;
  }
  if (from.isEqualNode(to) && !from.querySelector(fields)) return;
  const give = views.get(from);
  if (give) return give(to.querySelector("script")!.textContent!);
  const field = from as HTMLInputElement;
  const mine = edited(field);
  attributes(from, to);
  if (!mine && ticks(field)) field.checked = field.defaultChecked;
  else if (!mine && "defaultValue" in from) field.value = field.defaultValue = (to as HTMLInputElement).defaultValue;
  if (from.localName === "textarea" || from.hasAttribute("data-keep")) return;
  const chosen = field.value;
  children(from, to);
  if (from.localName !== "select") return;
  const list = from as HTMLSelectElement;
  if (mine) for (const option of list.options) option.selected ||= option.value === chosen;
  else list.selectedIndex = first(list);
};

const children = (from: Element, to: ParentNode) => {
  const keyed = new Map<string, Element>();
  const wanted = new Set([...to.childNodes].map(keyOf));
  for (const child of [...from.children]) {
    const key = keyOf(child);
    if (key && wanted.has(key)) keyed.set(key, child);
    else if (key) child.remove();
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
      lost ||= next.nodeType === 1 && ((next as Element).matches("[data-same]") || !!(next as Element).querySelector("[data-same]"));
      from.insertBefore(next, at);
    }
  }
  while (at) {
    const next: ChildNode | null = at.nextSibling;
    at.remove();
    at = next;
  }
};

/** Addresses asked for already, by the control that opens them. The next change to the page empties it. */
export const fetched = new Map<string, { answer: Promise<string>; html?: string }>();

const early = new Map<string, { at: number; answer: Promise<Response> }>();
const elsewhere = new Set<string>();
export const guesses = { off: (_html: string) => {}, on: () => {} };

const heard: [at: number, html: string][] = [];
/** Shows something the server sent unasked, and keeps it for answers that were drawn before it happened. */
export const hear = (html: string) => {
  const first = Math.min(...asking);
  while (heard.length && heard[0]![0] < first) heard.shift();
  if (asking.size) heard.push([performance.now(), html.replace(/<template data-(toast|open|location|title)=.*?<\/template>/gs, "")]);
  apply(html);
};

export const apply = (html: string, asked = Infinity) => {
  early.clear();
  tag = null;
  const box = doc.createElement("template");
  box.innerHTML = policy.createHTML(html + heard.flatMap(([at, late]) => (at > asked ? late : [])).join("")) as string;
  guesses.off(html);
  const focus = doc.activeElement as HTMLElement | null;
  let to: string | undefined;
  let shown: string | undefined;
  for (const part of box.content.children as HTMLCollectionOf<HTMLTemplateElement>) {
    const { region, words: text, into, at, move, gone, toast: tone, location: path, title, open, follow, is, was, holds: inside } = part.dataset;
    const words = part.content.textContent!;
    // Safari lets a style attribute through the page's policy when it comes by way of a template.
    for (const el of part.content.querySelectorAll("[style]")) el.removeAttribute("style");
    if (region) {
      const target = doc.getElementById(region);
      const next = part.content.firstElementChild;
      const have = drawing(held.get(region));
      if (was && drawing(was) !== have) {
        if (!target || drawing(is) !== have) lost = true;
        else {
          held.set(region, is!);
          [target, ...target.querySelectorAll(fields)].forEach(redraw);
        }
      }
      else if (target && next) {
        touched(target);
        morph(target, next);
        if (is) held.set(region, is);
        for (const [id, one] of listed(inside)) held.set(id, one);
        target.dispatchEvent(new Event("filled"));
      }
    } else if (into) {
      const next = part.content.firstElementChild;
      const list = doc.getElementById(into);
      const now = doc.getElementById(move ?? next?.id ?? "");
      if (!list || (now && next && older(next, now))) continue;
      touched(list);
      if (now) touched(now);
      if (now && next) morph(now, next);
      const el = now ?? next;
      if (el) place(list, el, at);
    } else if (text) {
      const el = doc.getElementById(text);
      if (!el) continue;
      touched(el);
      el.textContent = words;
    } else if (gone) {
      const el = doc.getElementById(gone);
      if (el) touched(el);
      el?.remove();
    }
    else if (tone !== undefined) toast(words, tone);
    else if (title !== undefined) doc.title = words;
    else if (path) to = path;
    else if (open) shown = open;
    else if (follow && !doc.querySelector("[data-island='@surface/follow']")) {
      const el = doc.createElement("div");
      Object.assign(el.dataset, { island: "@surface/follow", load: "idle", at: follow });
      doc.body.append(el);
    }
  }
  guesses.on();
  scan();
  if (doc.activeElement === doc.body && focus?.isConnected) focus.focus();
  doc.dispatchEvent(new Event("shown"));
  if (lost) {
    lost = false;
    void refresh(true);
  }
  if (shown) void import("@surface/overlay").then((m) => m.open(doc.getElementById(shown)!));
  if (to) {
    if (nav) return nav.navigate(to, { info: "leave" });
    page.leaving = true;
    location.href = to;
  }
};

let tag: string | null = null;
let turning: any;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const get = (url: string, headers: Record<string, string> = {}, signal?: AbortSignal) => request(url, { signal: signal ?? null, headers });

const fresh = (url: string) => {
  const kept = early.get(url);
  return kept && performance.now() - kept.at < 5000 ? kept : undefined;
};
export const ahead = (url: string) => {
  if (elsewhere.has(url) || fresh(url)) return;
  const answer = get(url, { ...holding(), "surface-ahead": "1" });
  early.set(url, { at: performance.now(), answer });
  answer.then((came) => outdated(came) && elsewhere.add(url), () => early.delete(url));
};
const taken = (url: string) => {
  const kept = fresh(url);
  early.clear();
  return kept;
};

const from = (answer: Response) => answer.headers.get("surface-build");
export const outdated = (answer: Response) => from(answer) !== doc.documentElement.dataset.build;
/** A failure that this release did not write. The work may have been done before it, so it MUST NOT be sent again without its key. */
export const failed = (answer: Response) => !answer.ok && (!from(answer) || (answer.status >= 500 && outdated(answer)));
const leave = (url: string) => {
  page.leaving = true;
  location.href = url;
  return new Promise<never>(() => {});
};

const show = async (answer: Response, turn: boolean, asked: number) => {
  if (answer.status === 304) return 304;
  const html = await answer.text();
  fetched.clear();
  // The browser drops presses on whatever a transition is drawing, so only a part that comes or goes gets one.
  if (turn && doc.startViewTransition && !calm.matches && !doc.querySelector("[data-moves]") === html.includes("data-moves")) {
    turning?.skipTransition();
    turning = doc.startViewTransition(() => apply(html, asked));
    turning.finished.catch(() => {});
    await turning.updateCallbackDone;
  } else apply(html, asked);
  return answer.status;
};

/** The browser moves focus to the page after a visit, unless focus moves while the visit is under way. */
const keepFocus = (el: HTMLElement) => {
  const at = doc.activeElement as HTMLElement;
  if (!el.contains(at)) return;
  at.blur();
  at.focus({ preventScroll: true });
};
/** `over` is what was open when the visit began. Anything opened since is for the page to come. */
export const visit = async (url: string, signal: AbortSignal, quiet: boolean, over: Iterable<any>) => {
  if (!quiet)
    for (const el of over) {
      if (el.localName === "dialog") el.close();
      else if ("stays" in el.dataset && matchMedia(el.dataset.stays).matches) keepFocus(el);
      else if (el.popover !== "manual") el.hidePopover();
    }
  await Promise.all([...doc.forms].map((form) => busy.get(form)));
  const known = taken(url);
  const asked = known?.at ?? performance.now();
  const answer = await (known?.answer ?? get(url, holding(), signal));
  if (signal.aborted) return 0;
  if (outdated(answer) || answer.status === 401 || (answer.headers.get("surface-kind") ?? "") !== (doc.documentElement.dataset.kind ?? "")) return leave(url);
  const status = await show(answer, !quiet, asked);
  tag = answer.headers.get("etag");
  return status;
};
/** `whole` is for a page that has lost its place, so nothing it holds is worth keeping over the answer. */
export const refresh = async (whole = false) => {
  try {
    const asked = performance.now();
    const answer = await get(location.href, { ...(whole ? {} : holding()), ...(tag && !whole ? { "if-none-match": tag } : {}) });
    if (answer.status >= 500 && failed(answer)) return 0;
    if (outdated(answer)) {
      await import("@surface/keep").then((m) => m.stash(), () => {});
      return leave(location.href);
    }
    anew = whole;
    const status = await show(answer, false, whole ? Infinity : asked);
    anew = false;
    tag = answer.headers.get("etag") ?? tag;
    return status;
  } catch {
    return 0;
  }
};

let pressed = false;
doc.addEventListener("pointerdown", () => (pressed = true), { capture: true, passive: true });
for (const type of ["pointerup", "pointercancel"]) doc.addEventListener(type, () => (pressed = false), { capture: true, passive: true });
/** An answer shown while a button is held down could move the button away before it is let go. */
export const released = async () => {
  while (pressed) await new Promise((done) => setTimeout(done, 16));
};

/** The draft a form is waiting on. */
export const busy = new WeakMap<HTMLFormElement, Promise<unknown>>();
const attempts = new WeakMap<HTMLFormElement, [string, string]>();
export const send = async (form: HTMLFormElement, by: HTMLElement | null) => {
  if (form.dataset.state === "pending") return;
  const files = form.enctype.startsWith("multipart") ? await import("@surface/upload") : undefined;
  if (files && !files.fits(form)) return;
  form.dataset.state = "pending";
  await busy.get(form);
  const to = by?.hasAttribute("formaction") ? (by as HTMLButtonElement).formAction : form.action;
  const data = new FormData(form, by);
  const sent = new URLSearchParams([...data].map(([name, value]) => [name, typeof value === "string" ? value : `${value.name} ${value.size} ${value.lastModified}`])).toString();
  const [last, id] = attempts.get(form) ?? [];
  const key = last === sent ? id! : crypto.randomUUID();
  attempts.set(form, [sent, key]);
  const focus = doc.activeElement as HTMLElement | null;
  const over = form.closest("dialog");
  form.inert = true;
  const wrong = () => [...form.querySelectorAll<HTMLElement>('[aria-invalid="true"]')];
  const known = focus?.matches("input,select,textarea") ? wrong() : [];
  let saved = false;
  let refused = false;
  try {
    const asked = performance.now();
    const answer = await request(to, { method: "POST", body: files ? data : new URLSearchParams(sent), headers: { ...holding(), "idempotency-key": key } }, files?.post(form));
    if (failed(answer)) throw Error(`${answer.status}`);
    if (outdated(answer)) {
      // This page is from an older release. A saved form moves on; a refused one is posted again without a script, so the new page shows what was typed.
      if (answer.ok) return await leave(/data-location="([^"]+)"/.exec(await answer.text())?.[1] ?? location.href);
      form.inert = false;
      form.dataset.native = "";
      page.leaving = true;
      return form.requestSubmit(by);
    }
    if (over && answer.ok && !(await answer.clone().text()).includes(`data-region="${over.id}"`)) over.close();
    if (answer.ok) for (const el of form.elements) settle(el, holds(el));
    const status = await show(answer, false, asked);
    if (status < 500) attempts.delete(form);
    saved = status < 400;
    refused = !saved;
  } catch (error) {
    toast("That did not go through. Nothing was lost, so try again.", "bad");
    reportError(error);
  } finally {
    delete form.dataset.state;
    form.inert = false;
    const first = refused && wrong().find((field) => !known.includes(field));
    if (first) first.focus();
    else if (form.contains(focus)) focus!.focus();
    form.dispatchEvent(new CustomEvent("settled", { detail: { saved } }));
  }
};
if (sessionStorage.getItem("surface-keep")) void import("@surface/keep").then((m) => m.restore());
