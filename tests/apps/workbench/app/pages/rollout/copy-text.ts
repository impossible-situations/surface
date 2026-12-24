import { island } from "@surface/island";

island("copy-text", (_, parts) => ({
  async copy() {
    await navigator.clipboard.writeText(parts.source.textContent);
    parts.said.textContent = "Copied";
  },
}));
