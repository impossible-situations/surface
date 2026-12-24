import { edited } from "@surface/patch";

/** What was typed on a page that a new release is about to replace, for the same page once it is back. */
type Typed = { name: string; at: number; value: string; on?: boolean };
type Form = { form: string; fields: Typed[] };
const KEY = "surface-keep";
const secret = "[type=password],[type=file],[type=hidden],[autocomplete^=cc-],[autocomplete=one-time-code],[data-private],[data-private] *";
const ticks = (el: HTMLInputElement) => el.type === "checkbox" || el.type === "radio";
const called = (form: HTMLFormElement) => form.id || form.getAttribute("action") || "";
const fields = (form: HTMLFormElement) => ([...form.elements] as HTMLInputElement[]).filter((el) => el.name && !el.matches(secret) && !el.matches("button,fieldset,output"));
const nth = (all: HTMLInputElement[], el: HTMLInputElement) => all.filter((other) => other.name === el.name).indexOf(el);

export const stash = () => {
  const forms = [...document.forms].map((form): Form => {
    const all = fields(form);
    return { form: called(form), fields: all.filter(edited).map((el) => ({ name: el.name, at: nth(all, el), value: el.value, ...(ticks(el) && { on: el.checked }) })) };
  });
  const kept = forms.filter(({ fields }) => fields.length);
  if (kept.length) sessionStorage.setItem(KEY, JSON.stringify({ of: location.pathname, when: Date.now(), kept }));
};

export const restore = () => {
  const { of, when, kept } = JSON.parse(sessionStorage.getItem(KEY) ?? "{}");
  sessionStorage.removeItem(KEY);
  if (of !== location.pathname || Date.now() - when > 60_000) return;
  for (const { form: name, fields: typed } of kept as Form[]) {
    const form = [...document.forms].find((form) => called(form) === name);
    if (!form) continue;
    for (const { name, at, value, on } of typed) {
      const el = fields(form).filter((el) => el.name === name)[at];
      if (!el || edited(el)) continue;
      if (on === undefined) el.value = value;
      else el.checked = on;
      for (const type of ["input", "change"]) el.dispatchEvent(new Event(type, { bubbles: true }));
    }
  }
};
