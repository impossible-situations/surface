import { page } from "@surface/core";

const doc = document;
const nav = (self as any).navigation;
const clean = new WeakMap<HTMLFormElement, string>();
const pressed = new WeakMap<HTMLFormElement, number>();
const body = (form: HTMLFormElement) => new URLSearchParams(new FormData(form) as any).toString();
const changed = (form: HTMLFormElement) => !!pressed.get(form) || (clean.has(form) && clean.get(form) !== body(form));
const any = () => [...doc.querySelectorAll<HTMLFormElement>("form[data-unsaved]")].some(changed);
const mark = (form: HTMLFormElement) => (form.dataset.unsaved = changed(form) ? "yes" : "");
const asServed = (form: HTMLFormElement) => {
  const copy = form.cloneNode(true) as HTMLFormElement;
  copy.reset();
  return body(copy);
};

export const mount = (form: HTMLFormElement) => {
  clean.set(form, asServed(form));
  mark(form);
  if (sessionStorage.getItem("surface-keep")) void import("@surface/patch");
  for (const type of ["input", "click"]) form.addEventListener(type, () => queueMicrotask(() => mark(form)));
  form.addEventListener("submit", ({ submitter }) => {
    const { draft } = form.dataset;
    if (draft && submitter?.getAttribute("formaction") === draft) pressed.set(form, (pressed.get(form) ?? 0) + 1);
    mark(form);
  });
  form.addEventListener("settled", (event) => {
    const { saved, by } = (event as CustomEvent).detail;
    if (by) pressed.set(form, Math.max((pressed.get(form) ?? 0) - 1, 0));
    if (saved) clean.set(form, body(form));
    mark(form);
  });
};

const plainly = () => confirm("Leave without saving? Your changes on this page will be lost.");
const ask = async () => {
  const dialog = doc.querySelector<HTMLDialogElement>("dialog[data-leave]");
  if (!dialog) return plainly();
  return import("@surface/overlay").then(async ({ open }) => !(await open(dialog)).cancelled, plainly);
};

page.holds = (event) => {
  if (!event.cancelable || event.info === "leave" || !any()) return false;
  event.preventDefault();
  void ask().then((sure) => sure && nav.navigate(event.destination.url, { info: "leave" }));
  return true;
};
addEventListener("beforeunload", (event) => !page.leaving && any() && event.preventDefault());
