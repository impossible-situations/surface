import { island } from "@surface/island";
import { splitter } from "@surface/splitter";

island("ui-split", (host, parts, signal) => {
  splitter(parts.bar, (size) => host.style.setProperty("--first", `${size}%`), signal);
});
