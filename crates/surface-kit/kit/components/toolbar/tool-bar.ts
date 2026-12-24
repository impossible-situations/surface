import { island } from "@surface/island";
import { roving } from "@surface/roving";

island("tool-bar", (host, _, signal) => {
  const items = () => [...host.querySelectorAll<HTMLElement>(":is(button,a,input,select):not(:disabled,[popover] *)")];
  roving(host, items, signal);
  return {};
});
