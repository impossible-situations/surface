import { held } from "@surface/held";
import { island } from "@surface/island";
import { chord } from "@surface/keys";
import { next, places, read } from "@surface/number";
import { say } from "@surface/say";

const BY: Record<string, number> = { ArrowUp: 1, ArrowDown: -1, PageUp: 10, PageDown: -10 };

island("step-by", (host, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const { min, max, step, odd } = input.dataset;
  const limits = { min: min ? +min : -Infinity, max: max ? +max : Infinity, step: +step! };
  const parted = Math.max(places(step!), places(min ?? ""));
  // A number input that is never shown says what is wrong in the browser's own words.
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
  held(parts.less, signal);
  held(parts.more, signal);
  input.addEventListener("input", check, { signal });
  input.addEventListener("change", () => {
    input.value = read(input.value, parted) ?? input.value;
    check();
  }, { signal });
  input.addEventListener("keydown", (event) => {
    const by = BY[event.key];
    if (!by || chord(event) || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    go(by);
  }, { signal });
  for (const type of ["reset", "settled"]) input.form?.addEventListener(type, later, { signal });
  document.addEventListener("shown", later, { signal });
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
