import { island } from "@surface/island";
import { splitter } from "@surface/splitter";

island("split-view", (host, parts, signal) => {
  splitter(parts.bar, (size) => host.style.setProperty("--first", `${size}%`), signal);
  return {};
});
