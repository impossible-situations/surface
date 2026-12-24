import { island } from "@surface/island";
import { roving } from "@surface/roving";

island("tab-set", (host, parts, signal) => {
  const tabs = () => [...parts.tabs.children] as HTMLElement[];
  const pick = (picked: HTMLElement) => {
    for (const tab of tabs()) {
      const on = tab === picked;
      tab.ariaSelected = String(on);
      tab.tabIndex = on ? 0 : -1;
      host.querySelector<HTMLElement>(`#${tab.getAttribute("aria-controls")}`)!.hidden = !on;
    }
  };
  roving(parts.tabs, tabs, signal, pick);
  return {
    pick(event) {
      pick(event.target.closest("[role=tab]"));
    },
  };
});
