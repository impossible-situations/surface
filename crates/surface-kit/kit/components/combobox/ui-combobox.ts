import { island } from "@surface/island";
import { listbox } from "@surface/listbox";

island("ui-combobox", (_, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const pick = (value: string) => {
    if (input.value === value) return;
    input.value = value;
    for (const type of ["input", "change"]) input.dispatchEvent(new Event(type, { bubbles: true }));
  };
  listbox(input, parts.list, pick, signal);
});
