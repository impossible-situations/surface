import { idle, page } from "@surface/core";

const nav = (self as any).navigation;
const patch = () => import("@surface/patch");
const near = ({ target }: Event) => {
  const el = target instanceof Element && target.closest<HTMLElement>("a[href],form");
  if (el) void (el.dataset.guess === undefined ? patch() : import("@surface/guess"));
};

for (const type of ["pointerover", "focusin"]) document.addEventListener(type, near, { passive: true });
if (matchMedia("(hover: none)").matches) idle(() => void (document.querySelector("[data-guess]") ? import("@surface/guess") : patch()));

nav?.addEventListener("navigate", (event: any) => {
  if (page.leaving || event.navigationType === "reload" || !event.canIntercept || event.hashChange || event.downloadRequest !== null || event.formData) return;
  if (page.holds(event)) return;
  const { url } = event.destination;
  const quiet = event.info === "quiet";
  const over = document.querySelectorAll("dialog[open],:popover-open");
  const move = quiet ? "manual" : "after-transition";
  event.intercept({
    focusReset: move,
    scroll: move,
    handler: async () => {
      const landed = await patch().then((m) => m.visit(url, event.signal, quiet, over)).catch(() => 0);
      if (landed || event.signal.aborted) return;
      page.leaving = true;
      location.href = url;
    },
  });
});

addEventListener("pageshow", (event) => event.persisted && patch().then((m) => m.refresh()));
