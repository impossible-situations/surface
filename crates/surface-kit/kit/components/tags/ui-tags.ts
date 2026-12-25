import { chips } from "@surface/chips";
import { island } from "@surface/island";
import { composing } from "@surface/keys";
import { say } from "@surface/say";

island("ui-tags", (host, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const { add, values } = chips(parts.chips, input, parts.blank, signal, (_, words) => say(`${words} ${host.dataset.gone}`, host));
  const initial = values();
  const take = (words: string) => {
    for (const word of words.split(/[,\n]/)) add(word.trim());
    input.value = "";
  };
  input.addEventListener(
    "keydown",
    (event) => {
      if (composing(event) || !input.value.trim() || (event.key !== "Enter" && event.key !== ",")) return;
      event.preventDefault();
      take(input.value);
    },
    { signal },
  );
  input.addEventListener("input", () => /[,\n]/.test(input.value) && take(input.value), { signal });
  input.addEventListener(
    "paste",
    (event) => {
      const words = event.clipboardData!.getData("text");
      if (!/[,\n]/.test(words)) return;
      event.preventDefault();
      take(input.value + words);
    },
    { signal },
  );
  input.addEventListener("change", () => input.value.trim() && take(input.value), { signal });
  host.addEventListener("click", ({ target }) => target === host && input.focus(), { signal });
  input.form?.addEventListener(
    "formdata",
    ({ formData }) => {
      if (input.value.trim()) take(input.value);
      const seen = new Set<string>();
      const all = formData
        .getAll(input.name)
        .map((v) => String(v).trim())
        .filter((v) => v && !seen.has(v) && (seen.add(v), true));
      formData.delete(input.name);
      for (const one of all) formData.append(input.name, one);
    },
    { signal },
  );
  input.form?.addEventListener(
    "reset",
    () =>
      setTimeout(() => {
        parts.chips.replaceChildren();
        for (const word of initial) add(word);
      }),
    { signal },
  );
});
