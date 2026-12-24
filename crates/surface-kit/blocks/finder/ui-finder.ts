import { island } from "@surface/island";
import { listbox } from "@surface/listbox";

island("ui-finder", (host, parts, signal) => {
  const dialog = host.closest("dialog")!;
  listbox(
    parts.input,
    parts.list,
    (value) => {
      dialog.close();
      location.href = value;
    },
    signal,
  );
  const clear = () => {
    parts.input.value = "";
    parts.input.dispatchEvent(new Event("input"));
  };
  dialog.addEventListener("close", clear, { signal });
});
