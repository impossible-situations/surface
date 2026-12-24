import { island } from "@surface/island";
import { reorder } from "@surface/reorder";
import { say } from "@surface/say";

island("re-order", (host, parts, signal) => {
  const { list } = parts;
  const moved = (_: HTMLElement, at: number, count: number) => say(host.dataset.said!.replace("%", String(at)).replace("%", String(count)), host);
  const done = () => list.querySelector("input").dispatchEvent(new Event("change", { bubbles: true }));
  reorder(list, moved, done, signal);
  return {};
});
