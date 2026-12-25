import { idle, page } from "@surface/core";
import { doc, on, patch, touch } from "./shared/dom.ts";

const nav = self.navigation;
const near = ({ target }: Event) => {
  const el = target instanceof Element && target.closest<HTMLElement>("a[href],form");
  if (el) void (el.dataset.guess === undefined ? patch() : import("@surface/guess"));
};

on("pointerover focusin", near, { passive: true });
if (touch) idle(() => void (doc.querySelector("[data-guess]") ? import("@surface/guess") : patch()));

nav?.addEventListener("navigate", (event) => {
  if (
    page.leaving ||
    event.navigationType === "reload" ||
    !event.canIntercept ||
    event.hashChange ||
    event.downloadRequest !== null ||
    event.formData ||
    event.sourceElement?.closest("a[data-native]")
  )
    return;
  if (page.guard(event)) return;
  const quiet = event.info === "quiet";
  const over = doc.querySelectorAll("dialog[open],:popover-open");
  const move = quiet ? "manual" : "after-transition";
  event.intercept({
    focusReset: move,
    scroll: move,
    handler: async () => {
      const landed = await patch()
        .then((m) => m.visit(event.destination.url, event.signal, quiet, over))
        .catch(() => 0);
      if (landed || event.signal.aborted) return;
      page.leaving = true;
      location.reload();
    },
  });
});

addEventListener("pageshow", (event) => event.persisted && patch().then((m) => m.refresh()));
