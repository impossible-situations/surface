import { apply, busy, request, edited, failed, fetched, holding, holds, outdated, released, settle, toast } from "@surface/patch";
import { calm, slide, tops } from "./shared/slide.ts";

type Field = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;
const waiting = new WeakSet<HTMLFormElement>();

const ask = async (form: HTMLFormElement, by: HTMLElement | null) => {
  waiting.delete(form);
  if (!form.isConnected) return;
  const url = form.dataset.draft!;
  const sent = [...form.elements].map((el) => [el, holds(el)] as [Field, unknown]);
  const focus = document.activeElement as HTMLElement | null;
  by?.setAttribute("aria-busy", "true");
  try {
    const body = new URLSearchParams(new FormData(form, by) as any);
    const asked = performance.now();
    const answer = await request(url, { method: "POST", body, headers: holding(), keepalive: true });
    if (failed(answer)) throw Error(`${answer.status}`);
    if (outdated(answer)) {
      form.action = url;
      return form.submit();
    }
    const html = await answer.text();
    await released();
    if (!form.isConnected) return;
    if (answer.status !== 401) for (const [el, was] of sent) settle(el, was);
    const rows = by && !calm.matches ? tops(form.querySelectorAll("[data-key]")) : [];
    fetched.clear();
    apply(html, asked);
    if (focus?.isConnected && document.activeElement === document.body) focus.focus();
    for (const [el, top] of rows) if (el.isConnected) slide(el, top);
  } catch (error) {
    toast("That did not go through. Nothing was lost, so try again.", "bad");
    reportError(error);
  } finally {
    by?.removeAttribute("aria-busy");
    form.dispatchEvent(new CustomEvent("settled", { detail: { by } }));
  }
};

export const draft = (form: HTMLFormElement, by: HTMLElement | null = null) => {
  if (!by && waiting.has(form)) return;
  if (!by) waiting.add(form);
  busy.set(form, (busy.get(form) ?? Promise.resolve()).then(() => ask(form, by)));
};

export const mount = (form: HTMLFormElement) => {
  let pause = 0;
  form.addEventListener("change", () => draft(form));
  if ("eager" in form.dataset)
    form.addEventListener("input", () => {
      clearTimeout(pause);
      pause = setTimeout(draft, 300, form);
    });
  if ([...form.elements].some(edited)) draft(form);
};
