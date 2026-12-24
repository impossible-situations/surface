import { island } from "@surface/island";
import { tree } from "@surface/tree";

island("tree-view", (host, _, signal) => {
  tree(host, signal);
  return {};
});
