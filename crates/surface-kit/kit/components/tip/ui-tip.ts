import { hover } from "@surface/hover";
import { island } from "@surface/island";

island("ui-tip", (host, parts, signal) => {
  hover(host, parts.content, { open: parts.content.dataset.side === "top" ? 500 : 150, close: 100 }, signal);
});
