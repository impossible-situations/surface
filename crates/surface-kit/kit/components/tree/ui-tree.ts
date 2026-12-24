import { island } from "@surface/island";
import { tree } from "@surface/tree";

island("ui-tree", (host, _, signal) => {
  tree(host, signal);
});
