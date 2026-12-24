import { every } from "@surface/every";
import { island } from "@surface/island";

island("tick-all", (host, parts, signal) => {
  const all = parts.all as HTMLInputElement;
  const boxes = () => [...(all.form ?? document).querySelectorAll<HTMLInputElement>(`input[type=checkbox][name="${CSS.escape(host.dataset.name!)}"]`)];
  every(all, boxes, signal);
  return {};
});
