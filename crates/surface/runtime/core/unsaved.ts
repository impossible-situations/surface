import { page } from "@surface/core";
import { formKey } from "./shared/form.ts";

const doc = document;
const nav = self.navigation;
const clean = new WeakMap<HTMLFormElement, string>();
const pressed = new WeakMap<HTMLFormElement, number>();
const body = (form: HTMLFormElement) => formKey(new FormData(form));
const changed = (form: HTMLFormElement) => !!pressed.get(form) || (clean.has(form) && clean.get(form) !== body(form));
const any = () => [...doc.querySelectorAll<HTMLFormElement>("form[data-unsaved]")].some(changed);
const mark = (form: HTMLFormElement) => (form.dataset.unsaved = changed(form) ? "yes" : "");
const asServed = (form: HTMLFormElement) => {
  const copy = form.cloneNode(true) as HTMLFormElement;
  const id = form.getAttribute("id");
  if (id) {
    for (const el of doc.querySelectorAll(`[form="${CSS.escape(id)}"]`)) {
      if (!form.contains(el)) {
        const clone = el.cloneNode(true) as HTMLElement;
        clone.removeAttribute("form");
        copy.append(clone);
      }
    }
  }
  copy.reset();
  return body(copy);
};

export const mount = (form: HTMLFormElement) => {
  clean.set(form, asServed(form));
  mark(form);
  try {
    if (sessionStorage.getItem("surface-keep")) void import("@surface/patch");
  } catch {}
  for (const type of ["input", "click", "change", "reset"]) form.addEventListener(type, () => queueMicrotask(() => mark(form)));
  form.addEventListener("submit", ({ submitter }) => {
    const { draft } = form.dataset;
    if (draft && submitter?.getAttribute("formaction") === draft) pressed.set(form, (pressed.get(form) ?? 0) + 1);
    mark(form);
  });
  form.addEventListener("surface:settled", (event) => {
    const { saved, draft, by } = (event as CustomEvent<{ saved: boolean; draft: boolean; by: HTMLElement | null }>).detail;
    if (draft && by) pressed.set(form, Math.max((pressed.get(form) ?? 0) - 1, 0));
    if (saved && !draft) clean.set(form, body(form));
    mark(form);
  });
};

const plainly = () => confirm("Leave without saving? Your changes on this page will be lost.");
const ask = async () => {
  const dialog = doc.querySelector<HTMLDialogElement>("dialog[data-leave]");
  if (!dialog) return plainly();
  return import("@surface/overlay").then(async ({ open }) => !(await open(dialog)).cancelled, plainly);
};

page.guard = (event) => {
  if (!event.cancelable || event.info === "leave" || !any()) return false;
  event.preventDefault();
  void ask().then((sure) => {
    if (!sure) return;
    if (event.navigationType === "traverse") nav?.traverseTo(event.destination.key, { info: "leave" });
    else nav?.navigate(event.destination.url, { info: "leave", ...(event.navigationType === "replace" ? { history: "replace" } : {}) });
  });
  return true;
};
addEventListener("beforeunload", (event) => !page.leaving && any() && event.preventDefault());
