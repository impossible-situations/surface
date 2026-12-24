import { island } from "@surface/island";
import { roving } from "@surface/roving";

island("ui-tabs", (_, parts, signal) => {
  const tabs = () => ([...parts.tabs.children] as HTMLElement[]).filter((tab) => !tab.matches(":disabled,[aria-disabled='true']"));
  const pick = (picked: HTMLElement | null) => {
    const all = tabs();
    if (!picked || !all.includes(picked)) return;
    for (const tab of all) {
      const on = tab === picked;
      tab.ariaSelected = String(on);
      tab.tabIndex = on ? 0 : -1;
      const panel = document.getElementById(tab.getAttribute("aria-controls") ?? "");
      if (panel) panel.hidden = !on;
    }
  };
  roving(parts.tabs, tabs, signal, pick);
  return {
    pick(event) {
      pick((event.target as Element).closest("[role=tab]"));
    },
  };
});
