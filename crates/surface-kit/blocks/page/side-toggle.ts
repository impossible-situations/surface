import { island } from "@surface/island";

island("side-toggle", () => ({
  toggle() {
    const rail = document.documentElement.toggleAttribute("data-rail");
    document.cookie = `rail=${rail ? 1 : 0}; path=/; max-age=31536000; samesite=lax`;
  },
}));
