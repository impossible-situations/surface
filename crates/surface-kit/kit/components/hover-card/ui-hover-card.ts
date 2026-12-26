import { ask } from "@surface/ask";
import { hover } from "@surface/hover";
import { island } from "@surface/island";

island("ui-hover-card", (host, parts, signal) => {
  const { content } = parts;
  let asked = !content.dataset.ask;
  const load = async () => {
    if (asked) return;
    asked = true;
    try {
      await ask(content.dataset.ask, signal);
      delete content.dataset.ask;
    } catch (error) {
      asked = false;
      if (!signal.aborted) reportError(error);
    }
  };
  hover(host, content, { open: 600, close: 300 }, signal, load);
});
