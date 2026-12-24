import { page } from "@surface/core";
import { apply, busy, request, edited, failed, fetched, holding, outdated, settle, unpressed, undelivered, value } from "@surface/patch";
import { formParams } from "./shared/form.ts";
import { calm, slide, tops } from "./shared/slide.ts";

type Field = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;
const waiting = new WeakSet<HTMLFormElement>();

const ask = async (form: HTMLFormElement, by: HTMLElement | null) => {
  waiting.delete(form);
  if (!form.isConnected) return;
  const url = form.dataset.draft!;
  const sent = [...form.elements].map((el) => [el, value(el)] as [Field, unknown]);
  const focus = document.activeElement as HTMLElement | null;
  by?.setAttribute("aria-busy", "true");
  let saved = false;
  try {
    const body = formParams(new FormData(form, by));
    const asked = performance.now();
    const answer = await request(url, { method: "POST", body, headers: holding(), keepalive: body.toString().length < 60_000 });
    if (failed(answer)) throw Error(`${answer.status}`);
    if (outdated(answer)) {
      form.action = url;
      form.dataset.native = "";
      page.leaving = true;
      return form.requestSubmit(by);
    }
    const html = await answer.text();
    await unpressed();
    if (!form.isConnected) return;
    if (answer.ok) {
      saved = true;
      for (const [el, was] of sent) settle(el, was);
    }
    const rows = by && !calm.matches ? tops(form.querySelectorAll("[data-key]")) : [];
    fetched.clear();
    apply(html, asked);
    if (focus?.isConnected && document.activeElement === document.body) focus.focus();
    for (const [el, top] of rows) if (el.isConnected) slide(el, top);
  } catch (error) {
    undelivered(error);
  } finally {
    by?.removeAttribute("aria-busy");
    form.dispatchEvent(new CustomEvent("surface:settled", { detail: { saved, draft: true, by } }));
  }
};

export const draft = (form: HTMLFormElement, by: HTMLElement | null = null) => {
  if (!by && waiting.has(form)) return;
  if (!by) waiting.add(form);
  busy.set(form, (busy.get(form) ?? Promise.resolve()).then(() => ask(form, by)));
};

export const mount = (form: HTMLFormElement) => {
  let pause = 0;
  form.addEventListener("change", () => {
    clearTimeout(pause);
    draft(form);
  });
  form.addEventListener("submit", () => clearTimeout(pause));
  if ("eager" in form.dataset)
    form.addEventListener("input", () => {
      clearTimeout(pause);
      pause = setTimeout(draft, 300, form);
    });
  if ([...form.elements].some(edited)) draft(form);
};
