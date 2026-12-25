import { held } from "@surface/held";
import { island } from "@surface/island";
import { chord, composing } from "@surface/keys";
import { next, places, read } from "@surface/number";
import { say } from "@surface/say";

const BY: Record<string, number> = { ArrowUp: 1, ArrowDown: -1, PageUp: 10, PageDown: -10 };

island("ui-number-field", (host, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const { min, max, step, odd } = input.dataset;
  const limits = { min: min ? +min : -Infinity, max: max ? +max : Infinity, step: +step! };
  const parted = Math.max(places(step!), places(min ?? ""));
  const judge = Object.assign(document.createElement("input"), { type: "number", min, max, step });
  const check = () => {
    const now = read(input.value, parted);
    judge.value = now ?? "";
    input.setCustomValidity(now === undefined ? odd! : judge.validationMessage);
  };
  const later = () => setTimeout(check);
  const go = (by: number) => {
    const now = read(input.value, parted);
    if (now === undefined || input.readOnly || input.disabled) return;
    const to = next(now, by, limits);
    if (to === undefined) return;
    input.value = to;
    say(to, host);
    for (const type of ["input", "change"]) input.dispatchEvent(new Event(type, { bubbles: true }));
  };
  const normalize = () => {
    input.value = read(input.value, parted) ?? input.value;
    check();
  };
  held(parts.less, signal);
  held(parts.more, signal);
  input.addEventListener("input", check, { signal });
  input.addEventListener("change", normalize, { signal });
  input.form?.addEventListener("submit", normalize, { signal, capture: true });
  input.form?.addEventListener("formdata", ({ formData }) => {
    const clean = read(input.value, parted);
    if (clean === undefined || !input.name || !formData.has(input.name)) return;
    const { name, form } = input;
    const all = formData.getAll(name);
    const rows = [...form!.elements].filter((el) => (el as HTMLInputElement).name === name && !el.matches(":disabled"));
    all[rows.indexOf(input)] = clean;
    formData.delete(name);
    for (const one of all) formData.append(name, one as string);
  }, { signal });
  input.addEventListener("keydown", (event) => {
    const by = BY[event.key];
    if (!by || chord(event) || event.shiftKey || composing(event)) return;
    event.preventDefault();
    go(by);
  }, { signal });
  for (const type of ["reset", "surface:settled"]) input.form?.addEventListener(type, later, { signal });
  document.addEventListener("surface:shown", later, { signal });
  check();
  return {
    less() {
      go(-1);
    },
    more() {
      go(1);
    },
  };
});
