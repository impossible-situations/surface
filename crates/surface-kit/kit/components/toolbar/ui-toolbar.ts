import { island } from "@surface/island";
import { roving } from "@surface/roving";

island("ui-toolbar", (host, _, signal) => {
  const items = () => [
    ...host.querySelectorAll<HTMLElement>(":is(button,a,input,select):not(:disabled,[popover] *,dialog:not([open]) *,[hidden] *)"),
  ];
  roving(host, items, signal);
});
