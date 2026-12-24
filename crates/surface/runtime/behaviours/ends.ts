import { mirrored } from "@surface/keys";

export const ends = (host: HTMLElement, inputs: HTMLInputElement[], draw: (values: number[]) => void, signal: AbortSignal) => {
  const [low, high] = [inputs[0]!, inputs.at(-1)!];
  const [min, max] = [+low.min || 0, +low.max || 100];
  const show = () => {
    draw(inputs.map((input) => input.valueAsNumber));
    // At the far end the two lie on top of each other, and only the low one can move.
    host.toggleAttribute("data-far", low.valueAsNumber > (min + max) / 2);
  };
  const keep = (input: HTMLInputElement) => {
    if (low.valueAsNumber > high.valueAsNumber) input.value = (input === low ? high : low).value;
    show();
  };
  for (const input of inputs) input.addEventListener("input", () => keep(input), { signal });
  host.addEventListener("click", ({ target, clientX }) => {
    if (inputs.includes(target as HTMLInputElement) || !(target as Element).closest("[data-track]") || low.disabled) return;
    const { left, width } = low.getBoundingClientRect();
    const part = (clientX - left) / width;
    const value = min + (mirrored(host) ? 1 - part : part) * (max - min);
    const near = Math.abs(value - low.valueAsNumber) < Math.abs(value - high.valueAsNumber) || value < low.valueAsNumber ? low : high;
    near.value = String(value);
    near.focus();
    for (const type of ["input", "change"]) near.dispatchEvent(new Event(type, { bubbles: true }));
  }, { signal });
  document.addEventListener("shown", show, { signal });
  low.form?.addEventListener("reset", () => setTimeout(show), { signal });
  show();
};
