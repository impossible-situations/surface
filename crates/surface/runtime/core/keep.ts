import { edited, ticks } from "@surface/patch";

type Typed = { name: string; at: number; value: string; on?: boolean; values?: string[] };
type Form = { form: string; fields: Typed[] };
const KEY = "surface-keep";
const secret = "[type=password],[type=file],[type=hidden],[autocomplete^=cc-],[autocomplete=one-time-code],[data-private],[data-private] *";
const called = (form: HTMLFormElement, index: number) => form.getAttribute("id") || form.getAttribute("action") || `#${index}`;
const fields = (form: HTMLFormElement) =>
  ([...form.elements] as HTMLInputElement[]).filter((el) => el.name && !el.matches(secret) && !el.matches("button,fieldset,output"));
const nth = (all: HTMLInputElement[], el: HTMLInputElement) => all.filter((other) => other.name === el.name).indexOf(el);
const here = () => location.pathname + location.search;

export const stash = () => {
  const forms = [...document.forms].map((form, i): Form => {
    const all = fields(form);
    return {
      form: called(form, i),
      fields: all.filter(edited).map((el) => ({
        name: el.name,
        at: nth(all, el),
        value: el.value,
        ...(ticks(el) && { on: el.checked }),
        ...(el instanceof HTMLSelectElement && el.multiple && { values: [...el.selectedOptions].map((o) => o.value) }),
      })),
    };
  });
  const kept = forms.filter(({ fields }) => fields.length);
  if (!kept.length) return;
  try {
    sessionStorage.setItem(KEY, JSON.stringify({ of: here(), when: Date.now(), kept }));
  } catch {}
};

export const restore = () => {
  let raw: string | null = null;
  try {
    raw = sessionStorage.getItem(KEY);
    sessionStorage.removeItem(KEY);
  } catch {
    return;
  }
  const { of, when, kept } = JSON.parse(raw ?? "{}");
  if (of !== here() || Date.now() - when > 60_000 || !Array.isArray(kept)) return;
  const allForms = [...document.forms];
  for (const { form: name, fields: typed } of kept as Form[]) {
    const form = allForms.find((form, i) => called(form, i) === name);
    if (!form) continue;
    for (const { name, at, value, on, values } of typed) {
      const el = fields(form).filter((el) => el.name === name)[at];
      if (!el || edited(el)) continue;
      if (values && el instanceof HTMLSelectElement && el.multiple) for (const o of el.options) o.selected = values.includes(o.value);
      else if (on === undefined) el.value = value;
      else el.checked = on;
      for (const type of ["input", "change"]) el.dispatchEvent(new Event(type, { bubbles: true }));
    }
  }
};
