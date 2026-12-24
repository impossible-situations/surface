import { island } from "@surface/island";

island("ui-copyable", (_, parts) => ({
  async copy() {
    try {
      await navigator.clipboard.writeText(parts.source.textContent!);
      (await import("@surface/patch")).toast("Copied");
    } catch {
      (await import("@surface/patch")).toast("Could not copy", "bad");
    }
  },
}));
