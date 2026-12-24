import { island } from "@surface/island";
import { listbox } from "@surface/listbox";

island("pick-one", (_, parts, signal) => {
  const pick = (value: string) => {
    parts.input.value = value;
  };
  listbox(parts.input, parts.list, pick, signal);
  return {};
});
