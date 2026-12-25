import { page } from "@surface/core";
import { address, deliver, request, edited, guesses, here, holding, outdated, place, put, refresh, takeOut, toast } from "@surface/patch";
import { formParams } from "./shared/form.ts";

type Guess = { key: string; from: string; parts: HTMLTemplateElement[]; undo: (() => void)[]; adds: boolean; saved: boolean };

let shown: Guess[] = [];
let flying = 0;
let unsure = false;
const doc = document;

const written = (from: HTMLTemplateElement, data: FormData) => {
  const part = from.cloneNode(true) as HTMLTemplateElement;
  const walk = doc.createTreeWalker(part.content, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const node = walk.currentNode as Text;
    if (node.data.includes("{"))
      node.data = node.data.replace(/\{(\w+)\}/g, (all, name) => (data.has(name) ? String(data.get(name)) : all));
  }
  return part;
};

const play = ({ from, parts, undo }: Guess) => {
  if (from !== here()) return;
  for (const { dataset, content } of parts) {
    const { into, at, move, gone, region } = dataset;
    const next = content.firstElementChild;
    const now = doc.getElementById(move ?? gone ?? region ?? "") as HTMLElement | null;
    const list = into && doc.getElementById(into);
    if (list && next) {
      const el = next.cloneNode(true) as HTMLElement;
      el.dataset.state = "pending";
      el.inert = true;
      place(list, el, at);
      undo.push(() => takeOut(el));
    } else if (now && (list || gone || next)) {
      const { parentElement, nextSibling } = now;
      const back = () =>
        parentElement!.isConnected && put(parentElement!, now, nextSibling?.parentNode === parentElement ? nextSibling : null);
      if (list) place(list, now, at);
      else if (gone) takeOut(now);
      else {
        const el = next!.cloneNode(true) as HTMLElement;
        now.replaceWith(el);
        undo.push(() => takeOut(el));
      }
      undo.push(back);
      if (list) {
        now.dataset.state = "pending";
        undo.push(() => delete now.dataset.state);
      }
    }
  }
};
const off = () => {
  for (const { undo } of shown.toReversed()) while (undo.length) undo.pop()!();
  if (!flying) shown = shown.filter((guess) => !guess.saved);
};
const drop = (guess: Guess) => {
  off();
  shown = shown.filter((other) => other !== guess);
};
guesses.off = (html) => {
  off();
  for (const [, key] of html.matchAll(/data-by="([^"]+)"/g)) shown = shown.filter((guess) => guess.key !== key);
};
guesses.on = () => shown.forEach(play);

const sending = new WeakMap<HTMLFormElement, number>();
const latest = new WeakMap<HTMLFormElement, Guess>();
const answered = (form: HTMLFormElement, saved: boolean) => {
  const left = sending.get(form)! - 1;
  sending.set(form, left);
  if (left) return true;
  const missed = form.dataset.held === "missed";
  delete form.dataset.held;
  if (!saved) form.reset();
  return saved || !missed;
};
const lines = new Map<string, Promise<void>>();
let told = false;

const sent = async (to: string, body: BodyInit, key: string) => {
  for (let wait = 500; ; wait = Math.min(wait * 2, 10_000)) {
    try {
      const answer = await request(to, { method: "POST", body, headers: { ...(flying === 1 ? holding() : {}), "idempotency-key": key } });
      if (answer.status < 502 || answer.status > 504) {
        const html = await answer.text();
        told = false;
        return { answer, html };
      }
    } catch {}
    if (!told) toast("That has not been sent yet. It will be once the connection is back.");
    told = true;
    await new Promise<void>((done) => {
      const again = () => {
        clearTimeout(timer);
        removeEventListener("online", again);
        done();
      };
      const timer = setTimeout(again, wait);
      addEventListener("online", again, { once: true });
    });
  }
};

export const guess = async (form: HTMLFormElement, by: HTMLElement | null) => {
  if (form.dataset.guess !== "change" && form.closest('[data-state="pending"]')) return;
  const from = here();
  const data = new FormData(form, by);
  const to = address(form, by);
  const body = form.getAttribute("enctype")?.startsWith("multipart") ? data : formParams(data);
  const holder = by?.querySelector(":scope > template") ? by : form;
  const parts = [...holder.querySelectorAll<HTMLTemplateElement>(":scope > template")].map((part) => written(part, data));
  const made: Guess = {
    key: crypto.randomUUID(),
    from,
    parts,
    undo: [],
    saved: false,
    adds: parts.some((p) => p.dataset.into && p.content.firstElementChild),
  };
  const typed = [...form.elements]
    .filter(
      (el) =>
        edited(el) &&
        (el.localName === "textarea" ||
          (el.localName === "input" && !["checkbox", "radio", "file", "date", "number"].includes((el as HTMLInputElement).type))),
    )
    .map((el: any) => [el, el.value] as const);
  unsure ||= flying++ > 0;
  shown.push(made);
  play(made);
  if (made.adds) form.reset();
  const choice = form.dataset.guess === "change";
  if (choice) {
    sending.set(form, (sending.get(form) ?? 0) + 1);
    form.dataset.held ??= "";
    latest.set(form, made);
  }
  const before = lines.get(to);
  const turn = (async () => {
    await before;
    if (choice && !by && latest.get(form) !== made) {
      flying--;
      sending.set(form, sending.get(form)! - 1);
      drop(made);
      return guesses.on();
    }
    const asked = performance.now();
    const { answer, html } = await sent(to, body, made.key);
    flying--;
    const mine = html.startsWith("<template");
    if (outdated(answer) && answer.headers.has("surface-build")) {
      drop(made);
      if (choice) answered(form, false);
      return void refresh();
    }
    if (/data-(region|into)="[^"]*"[^>]*><(?![^>]*data-version)/.test(html)) unsure ||= flying > 0;
    else if (!flying) unsure = false;
    if (!answer.ok || made.adds || !flying) drop(made);
    else made.saved = true;
    if (!answer.ok && !mine) toast("That did not go through, so it was put back.", "bad");
    const missed = choice && !answered(form, answer.ok);
    deliver(mine ? html : "", asked, from);
    if (!answer.ok && made.adds)
      for (const [el, value] of typed) el.value = el.value ? `${value}${el.localName === "textarea" ? "\n" : " "}${el.value}` : value;
    if (missed || (!flying && unsure)) {
      unsure = false;
      await refresh();
    }
  })();
  const line = turn.catch(reportError).finally(() => lines.get(to) === line && lines.delete(to));
  lines.set(to, line);
  return line;
};

page.guess = guess;
doc.addEventListener("change", ({ target }) => {
  const { form } = target as HTMLInputElement;
  if (form?.dataset.guess === "change") form.requestSubmit();
});
for (const form of doc.querySelectorAll<HTMLFormElement>('form[data-guess="change"]:is(:hover,:focus-within)'))
  if ([...form.elements].some(edited)) form.requestSubmit();
addEventListener("beforeunload", (event) => told && flying && event.preventDefault());
