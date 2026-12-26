import { island } from "@surface/island";

island("ui-side-toggle", (host) => {
  const button = host.querySelector("button");
  const sync = () => {
    if (button) button.ariaExpanded = String(!document.documentElement.hasAttribute("data-rail"));
  };
  sync();
  return {
    toggle() {
      const rail = document.documentElement.toggleAttribute("data-rail");
      document.cookie = `rail=${rail ? 1 : 0}; path=/; max-age=31536000; samesite=lax${location.protocol === "https:" ? "; secure" : ""}`;
      sync();
    },
  };
});
