import { island } from "@surface/island";
import { menu } from "@surface/menu";

island("ui-menu", (host, _, signal) => {
  menu(host, signal);
});
