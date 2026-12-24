import { hover } from "@surface/hover";
import { island } from "@surface/island";

island("link-peek", (host, parts, signal) => {
  const { content } = parts;
  let asked = !content.dataset.ask;
  const load = async () => {
    if (asked) return;
    asked = true;
    try {
      await (await import("@surface/ask")).ask(content.dataset.ask, signal);
    } catch (error) {
      asked = false;
      reportError(error);
    }
  };
  hover(host, content, { open: 600, close: 300 }, signal, load);
  return {};
});
