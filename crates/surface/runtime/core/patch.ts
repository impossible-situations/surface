/// <reference path="../env.d.ts" />
import { scan } from "@surface/core";
import { formKey } from "./shared/form.ts";
import { load, natively } from "./shared/load.ts";
import { calm } from "./shared/slide.ts";
import { fields, redraw, settle, value } from "./patch/fields.ts";
import { match, morph, older, place, same, takeOut } from "./patch/match.ts";
import { toast } from "./patch/toast.ts";

export { edited, settle, ticks, value } from "./patch/fields.ts";
export { place, put, takeOut } from "./patch/match.ts";
export { toast };

const asking = new Map<object, number>();
export const request = (url: string, init: RequestInit = {}, by: (to: URL, init: RequestInit) => Promise<Response> = fetch) => {
  const to = new URL(url, location.href);
  to.searchParams.set("_format", "patch");
  to.hash = "";
  const token = {};
  asking.set(token, performance.now());
  return by(to, init).finally(() => setTimeout(() => asking.delete(token), 6000));
};
const doc = document;
const listed = (holds = "") =>
  holds
    .split(",")
    .filter(Boolean)
    .map((one) => one.split("=") as [string, string]);
const held = new Map(listed(doc.documentElement.dataset.holds));
export const holding = (): Record<string, string> => (held.size ? { "surface-holds": [...held].map((one) => one.join("=")).join() } : {});
const touched = (el: Element) => {
  for (const [id, is] of held) {
    const region = doc.getElementById(id);
    if (!region || el.contains(region)) held.delete(id);
    else if (region.contains(el)) is.includes("~") ? held.set(id, "0" + is.slice(is.indexOf("~"))) : held.delete(id);
  }
};
const drawing = (held?: string) => held?.split("~")[0];
const nav = self.navigation;
const rules = { createHTML: (html: string) => html };
const policy: typeof rules = self.trustedTypes?.createPolicy("surface", rules) ?? rules;

export type Fetched = { answer: Promise<string>; html?: string; ended?: string };
export const fetched = new Map<string, Fetched>();

const early = new Map<string, { at: number; answer: Promise<Response> }>();
const elsewhere = new Set<string>();
export const guesses = { off: (_html: string) => {}, on: () => {} };

const heard: [at: number, of: string, html: string][] = [];
const parseTemplates = (html: string) => {
  const box = doc.createElement("template");
  box.innerHTML = policy.createHTML(html) as string;
  return box;
};
export const hear = (html: string, stream?: string) => {
  fetched.clear();
  const first = asking.size ? Math.min(...asking.values()) : Infinity;
  while (heard.length && heard[0]![0] < first) heard.shift();
  if (asking.size) {
    const box = parseTemplates(html);
    for (const part of [...box.content.children] as HTMLTemplateElement[]) {
      const { toast: t, open, location: path, title } = part.dataset;
      if (t !== undefined || open !== undefined || path !== undefined || title !== undefined) part.remove();
    }
    if (box.content.children.length) heard.push([performance.now(), stream ? `\0${stream}` : location.href, box.innerHTML]);
  }
  apply(html);
};

const swap = (was: Element, to: Element) => {
  if ((to as HTMLElement).dataset.same !== undefined || same(was, to)) return false;
  match.lost ||= !!to.querySelector("[data-same]");
  was.replaceWith(to);
  return true;
};

export const apply = (html: string, asked = Infinity) => {
  early.clear();
  tag = null;
  guesses.off(html);
  const focus = doc.activeElement as HTMLElement | null;
  let to: string | undefined;
  let shown: string | undefined;
  const step = (raw: string) => {
    for (const part of parseTemplates(raw).content.children as HTMLCollectionOf<HTMLTemplateElement>) {
      const {
        region,
        words: text,
        into,
        at,
        move,
        gone,
        toast: tone,
        location: path,
        title,
        open,
        follow,
        is,
        was,
        holds: inside,
      } = part.dataset;
      const words = part.content.textContent!;
      for (const el of part.content.querySelectorAll("[style]")) el.removeAttribute("style");
      if (region) {
        const target = doc.getElementById(region);
        const next = part.content.firstElementChild;
        const have = drawing(held.get(region));
        if (was && drawing(was) !== have) {
          if (!target || !is || drawing(is) !== have) match.lost = true;
          else {
            held.set(region, is);
            [target, ...target.querySelectorAll(fields)].forEach(redraw);
          }
        } else if (target && next) {
          touched(target);
          const fresh = !older(next, target) && swap(target, next);
          if (fresh || morph(target, next)) {
            if (is) held.set(region, is);
            for (const [id, one] of listed(inside)) held.set(id, one);
          }
          (fresh ? next : target).dispatchEvent(new Event("surface:filled"));
        }
      } else if (into) {
        const next = part.content.firstElementChild;
        const list = doc.getElementById(into);
        const now = doc.getElementById(move ?? next?.getAttribute("id") ?? "");
        if (!list || (now && next && older(next, now))) continue;
        touched(list);
        if (now) touched(now);
        const fresh = !!(now && next && swap(now, next));
        if (!fresh && now && next) morph(now, next);
        const el = fresh ? next : (now ?? next);
        if (el) place(list, el, at);
        if (fresh) next!.dispatchEvent(new Event("surface:filled"));
      } else if (text) {
        const el = doc.getElementById(text);
        if (!el) continue;
        touched(el);
        el.textContent = words;
      } else if (gone) {
        const el = doc.getElementById(gone);
        if (el) touched(el);
        if (el) takeOut(el);
      } else if (tone !== undefined) toast(words, tone);
      else if (title !== undefined) doc.title = words;
      else if (path) to = path;
      else if (open) shown = open;
      else if (follow && !doc.querySelector("[data-island='@surface/follow']")) {
        const el = doc.createElement("div");
        Object.assign(el.dataset, { island: "@surface/follow", load: "idle", at: follow });
        doc.body.append(el);
      }
    }
  };
  step(html);
  if (!to && asked < Infinity && heard.length) {
    const open = new Set([...doc.querySelectorAll<HTMLElement>("[data-stream]")].map((el) => `\0${el.dataset.stream}`));
    const late = heard.flatMap(([at, of, part]) => (at > asked && (of === location.href || open.has(of)) ? part : [])).join("");
    if (late) step(late);
  }
  guesses.on();
  scan();
  if (doc.activeElement === doc.body && focus?.isConnected) focus.focus();
  doc.dispatchEvent(new Event("surface:shown"));
  if (match.lost) {
    match.lost = false;
    void refresh(true);
  }
  if (shown) {
    const dialog = doc.getElementById(shown);
    if (dialog) void import("@surface/overlay").then((m) => m.open(dialog));
  }
  if (to) {
    const dest = new URL(to, location.href);
    if (nav && dest.origin === location.origin) return nav.navigate(to, { info: "leave" });
    load(to);
  }
};

export const here = () => location.pathname + location.search;
export const deliver = (html: string, asked: number, from: string) => {
  fetched.clear();
  if (here() === from) return apply(html, asked);
  const said = [...parseTemplates(html).content.children].filter((part) => (part as HTMLElement).dataset.toast !== undefined);
  apply(said.map((part) => part.outerHTML).join(""));
  void refresh();
};

let tag: string | null = null;
let turning: any;
const get = (url: string, headers: Record<string, string> = {}, signal?: AbortSignal) => request(url, { signal: signal ?? null, headers });

const fresh = (url: string) => {
  const kept = early.get(url);
  return kept && performance.now() - kept.at < 5000 ? kept : undefined;
};
export const ahead = (url: string) => {
  if (elsewhere.has(url) || fresh(url)) return;
  const answer = get(url, { ...holding(), "surface-ahead": "1" });
  const entry = { at: performance.now(), answer };
  early.set(url, entry);
  answer.then(
    (came) => outdated(came) && elsewhere.add(url),
    () => early.get(url) === entry && early.delete(url),
  );
};
const taken = (url: string) => {
  const kept = fresh(url);
  early.clear();
  return kept;
};

export const fetchPatch = async (url: string, init: RequestInit = {}) => {
  const answer = await request(url, init);
  if (init.signal?.aborted) return;
  if (!failed(answer) && outdated(answer)) {
    void refresh();
    return;
  }
  const html = await answer.text();
  if (init.signal?.aborted) return;
  return { ok: answer.ok, status: answer.status, html };
};
const from = (answer: Response) => answer.headers.get("surface-build");
export const outdated = (answer: Response) => from(answer) !== doc.documentElement.dataset.build;
export const failed = (answer: Response) => !answer.ok && (!from(answer) || (answer.status >= 500 && outdated(answer)));
const leave = (url: string) => {
  load(url);
  return new Promise<never>(() => {});
};

const show = async (answer: Response, turn: boolean, asked: number, whole = false, signal?: AbortSignal) => {
  if (answer.status === 304) return 304;
  const html = await answer.text();
  if (signal?.aborted) return 0;
  fetched.clear();
  const run = () => {
    const was = match.whole;
    match.whole = whole;
    try {
      apply(html, asked);
    } finally {
      match.whole = was;
    }
  };
  if (turn && doc.startViewTransition && !calm.matches && !doc.querySelector("[data-moves]") === html.includes("data-moves")) {
    turning?.skipTransition();
    turning = doc.startViewTransition(run);
    turning.finished.catch(() => {});
    await turning.updateCallbackDone;
  } else run();
  return answer.status;
};

const keepFocus = (el: HTMLElement) => {
  const at = doc.activeElement as HTMLElement;
  if (!el.contains(at)) return;
  at.blur();
  at.focus({ preventScroll: true });
};
export const visit = async (url: string, signal: AbortSignal, quiet: boolean, over: Iterable<any>) => {
  if (!quiet)
    for (const el of over) {
      if (el.localName === "dialog") el.close();
      else if ("stays" in el.dataset && matchMedia(el.dataset.stays).matches) keepFocus(el);
      else if (!("toasts" in el.dataset)) el.hidePopover();
    }
  await Promise.all([...doc.forms].map((form) => busy.get(form)));
  const known = taken(url);
  const asked = known?.at ?? performance.now();
  const answer = await (known?.answer ?? get(url, holding(), signal));
  if (signal.aborted) return 0;
  if (outdated(answer) || answer.status === 401 || (answer.headers.get("surface-kind") ?? "") !== (doc.documentElement.dataset.kind ?? ""))
    return leave(url);
  const status = await show(answer, !quiet, asked, false, signal);
  if (status) tag = answer.headers.get("etag");
  return status;
};
export const refresh = async (whole = false) => {
  try {
    const here = location.href;
    const asked = performance.now();
    const answer = await get(here, { ...(whole ? {} : holding()), ...(tag && !whole ? { "if-none-match": tag } : {}) });
    if (location.href !== here) return 0;
    if (answer.status >= 500 && failed(answer)) return 0;
    if (outdated(answer)) {
      await import("@surface/keep").then(
        (m) => m.stash(),
        () => {},
      );
      return leave(here);
    }
    const status = await show(answer, false, asked, whole);
    tag = answer.headers.get("etag") ?? tag;
    return status;
  } catch {
    return 0;
  }
};

const pointers = new Set<number>();
let release: PromiseWithResolvers<void> | null = null;
const dropPointers = (id?: number) => {
  if (id === undefined) pointers.clear();
  else pointers.delete(id);
  if (!pointers.size && release) {
    release.resolve();
    release = null;
  }
};
doc.addEventListener("pointerdown", (e) => pointers.add(e.pointerId), { capture: true, passive: true });
for (const type of ["pointerup", "pointercancel"])
  doc.addEventListener(type, (e) => dropPointers((e as PointerEvent).pointerId), { capture: true, passive: true });
addEventListener("blur", () => dropPointers(), { passive: true });
for (const type of ["contextmenu", "dragstart"]) addEventListener(type, () => dropPointers(), { capture: true, passive: true });
doc.addEventListener("visibilitychange", () => dropPointers());
export const unpressed = () => (pointers.size ? (release ??= Promise.withResolvers<void>()).promise : Promise.resolve());

export const address = (form: HTMLFormElement, by: HTMLElement | null) =>
  by?.hasAttribute("formaction") ? (by as HTMLButtonElement).formAction : new URL(form.getAttribute("action") ?? "", location.href).href;
export const undelivered = (error: unknown) => {
  toast("That did not go through. Nothing was lost, so try again.", "bad");
  reportError(error);
};
export const busy = new WeakMap<HTMLFormElement, Promise<unknown>>();
const attempts = new WeakMap<HTMLFormElement, [string, string]>();
export const send = async (form: HTMLFormElement, by: HTMLElement | null) => {
  if (form.dataset.state === "pending") return;
  form.dataset.state = "pending";
  const files = form.getAttribute("enctype")?.startsWith("multipart")
    ? await import("@surface/upload").catch((e) => (delete form.dataset.state, Promise.reject(e)))
    : undefined;
  if (files && !files.fits(form)) return void delete form.dataset.state;
  await busy.get(form);
  const data = new FormData(form, by);
  const sent = formKey(data);
  const [last, id] = attempts.get(form) ?? [];
  const key = last === sent ? id! : crypto.randomUUID();
  attempts.set(form, [sent, key]);
  const focus = doc.activeElement as HTMLElement | null;
  const over = form.closest("dialog");
  form.inert = true;
  const wrong = () => [...form.querySelectorAll<HTMLElement>('[aria-invalid="true"]')];
  const known = focus?.matches("input,select,textarea") ? wrong() : [];
  const from = here();
  let saved = false;
  let refused = false;
  try {
    const asked = performance.now();
    const answer = await request(
      address(form, by),
      { method: "POST", body: files ? data : new URLSearchParams(sent), headers: { ...holding(), "idempotency-key": key } },
      files?.post(form),
    );
    if (failed(answer)) throw Error(`${answer.status}`);
    if (outdated(answer)) {
      if (answer.ok) {
        const box = parseTemplates(await answer.text());
        const to = box.content.querySelector<HTMLTemplateElement>("template[data-location]")?.dataset.location;
        return await leave(to ?? location.href);
      }
      form.inert = false;
      return natively(form, by);
    }
    const html = await answer.text();
    const box = parseTemplates(html);
    if (over && answer.ok && ![...box.content.children].some((el) => (el as HTMLElement).dataset.region === over.id)) over.close();
    if (answer.ok) for (const el of form.elements) settle(el, value(el));
    deliver(html, asked, from);
    const status = answer.status;
    if (status < 500) attempts.delete(form);
    saved = status < 400;
    refused = !saved;
  } catch (error) {
    undelivered(error);
  } finally {
    delete form.dataset.state;
    form.inert = false;
    const first = refused && wrong().find((field) => !known.includes(field));
    if (first) first.focus();
    else if (form.contains(focus)) focus!.focus();
    form.dispatchEvent(new CustomEvent("surface:settled", { detail: { saved, draft: false, by } }));
  }
};
try {
  if (sessionStorage.getItem("surface-keep")) void import("@surface/keep").then((m) => m.restore());
} catch {}
