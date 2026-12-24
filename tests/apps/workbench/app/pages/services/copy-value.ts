import { island } from "@surface/island";

island("copy-value", (host) => ({
  async copy() {
    await navigator.clipboard.writeText(host.dataset.value!);
    (await import("@surface/patch")).toast(`Copied ${host.dataset.value}`);
  },
}));
