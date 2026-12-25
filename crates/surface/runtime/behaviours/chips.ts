import { along, chord, composing } from "@surface/keys";

export const chips = (
  box: HTMLElement,
  input: HTMLInputElement,
  blank: HTMLTemplateElement,
  signal: AbortSignal,
  off?: (value: string, words: string) => void,
) => {
  const all = () => [...box.children] as HTMLElement[];
  const held = (chip: HTMLElement) => chip.querySelector("input")!;
  const button = (chip?: HTMLElement) => chip?.querySelector("button");
  const values = () => all().map((chip) => held(chip).value);
  const changed = () => box.dispatchEvent(new Event("change", { bubbles: true }));
  const calm = () => all().forEach((chip) => (button(chip)!.tabIndex = -1));

  const add = (value: string, words = value) => {
    if (!value || values().includes(value)) return false;
    const chip = blank.content.firstElementChild!.cloneNode(true) as HTMLElement;
    held(chip).value = value;
    chip.querySelector("[data-words]")!.textContent = words;
    const x = button(chip)!;
    x.ariaLabel = `${(x.ariaLabel ?? "").trim()} ${words}`.trim();
    x.tabIndex = -1;
    box.append(chip);
    changed();
    return true;
  };
  const drop = (chip?: HTMLElement) => {
    if (!chip) return;
    const value = held(chip).value;
    const words = chip.querySelector("[data-words]")!.textContent!;
    const next = (chip.nextElementSibling ?? chip.previousElementSibling) as HTMLElement | null;
    const inside = chip.contains(document.activeElement);
    chip.remove();
    if (inside) (button(next ?? undefined) ?? input).focus();
    off?.(value, words);
    changed();
  };

  input.addEventListener(
    "keydown",
    (event) => {
      if (input.selectionStart || input.selectionEnd || chord(event) || composing(event)) return;
      if (event.key === "Backspace" && !input.value && !event.repeat) drop(all().at(-1));
      else if (along(input, event.key) === -1) button(all().at(-1))?.focus();
      else return;
      event.preventDefault();
    },
    { signal },
  );
  box.addEventListener(
    "keydown",
    (event) => {
      const chip = all().find((one) => one.contains(event.target as Node));
      if (!chip || chord(event)) return;
      const by = along(box, event.key);
      if (event.key === "Backspace" || event.key === "Delete") drop(chip);
      else if (by) (button(all()[all().indexOf(chip) + by]) ?? (by > 0 ? input : button(chip)!)).focus();
      else {
        if (event.key.length === 1 && event.key !== " ") input.focus();
        return;
      }
      event.preventDefault();
    },
    { signal },
  );
  box.addEventListener(
    "click",
    (event) => {
      const by = (event.target as Element).closest("button");
      if (by) drop(all().find((one) => one.contains(by)));
    },
    { signal },
  );
  document.addEventListener("surface:shown", calm, { signal });
  calm();
  return { add, drop: (value: string) => drop(all().find((chip) => held(chip).value === value)), values };
};
