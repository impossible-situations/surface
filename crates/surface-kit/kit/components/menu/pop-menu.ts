import { island } from "@surface/island";
import { menu } from "@surface/menu";

island("pop-menu", (host, _, signal) => {
  menu(host, signal);
  return {};
});
