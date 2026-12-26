import { ask } from "@surface/ask";
import { chips } from "@surface/chips";
import { island } from "@surface/island";
import { listbox } from "@surface/listbox";
import { say } from "@surface/say";

island("ui-picker", (host, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const { list, value, chips: box, blank } = parts;
  const { ask: from, gone } = host.dataset;
  const many = !!box && chips(box, input, blank, signal, (_, words) => say(`${words} ${gone}`, host));
  let words = input.value;
  const one = (next: string, text: string) => {
    input.value = words = text;
    if (!value || value.value === next) return;
    value.value = next;
    value.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const search = async (typed: string, given: AbortSignal) => {
    const to = new URL(from!, location.href);
    to.searchParams.set("q", typed);
    await ask(to.href, given);
  };
  let none = false;
  const paint = listbox(
    input,
    list,
    (picked, option) => {
      const text = option.dataset.words!;
      if (!many) return one(picked, text);
      many.values().includes(picked) ? many.drop(picked) : many.add(picked, text);
      if (!input.value) return;
      input.value = "";
      input.dispatchEvent(new Event("input", { bubbles: true }));
    },
    signal,
    {
      ...(from && { ask: search }),
      many: !!many,
      chosen: () => (many ? many.values() : value ? [value.value] : []),
      found(count) {
        if (!count && !none) say(list.querySelector("[data-none]").textContent, host);
        none = !count;
      },
    },
  );
  host.addEventListener("change", paint, { signal });
  if (!many) input.addEventListener("blur", () => (input.value.trim() ? (input.value = words) : one("", "")), { signal });
  input.form?.addEventListener("reset", () => setTimeout(() => ((words = input.value), paint())), { signal });
  host.addEventListener("click", ({ target }) => target === host && input.focus(), { signal });
});
