import { island } from "@surface/island";

island("copy-code", (_, parts) => ({
  async copy() {
    await navigator.clipboard.writeText(parts.source.textContent!);
    (await import("@surface/patch")).toast("Copied");
  },
}));
