import { hover } from "@surface/hover";
import { island } from "@surface/island";

island("tip-over", (host, parts, signal) => {
  hover(host, parts.content, { open: parts.content.dataset.side === "top" ? 500 : 150, close: 100 }, signal);
  return {};
});
