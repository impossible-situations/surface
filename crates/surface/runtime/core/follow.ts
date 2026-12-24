import { hear, holding, unpressed } from "@surface/patch";
import { watchBuild } from "./shared/sse.ts";

export const mount = (el: HTMLElement) => {
  let source: EventSource | undefined;
  let of = "";
  let watched = "";
  let over = "";
  let due = "";
  let tries = 0;
  let soon: ReturnType<typeof setTimeout> | undefined;
  const here = () => location.pathname + location.search;
  const keys = () =>
    (holding()["surface-holds"] ?? "")
      .split(",")
      .filter((h) => h.includes("~"))
      .map((h) => h.split("=")[0])
      .sort()
      .join(",");
  const close = () => {
    clearTimeout(soon);
    source?.close();
    source = undefined;
    of = "";
    watched = "";
  };
  const again = (wait: number) => {
    close();
    due = here();
    soon = setTimeout(open, wait);
  };
  const open = () => {
    due = "";
    const holds = holding()["surface-holds"];
    if (self !== top || source || document.hidden || over === here() || !holds?.includes("~")) return;
    over = "";
    of = here();
    watched = keys();
    const now = (source = new EventSource(`${el.dataset.at}?${new URLSearchParams({ of, holds })}`));
    now.onmessage = async ({ data }) => {
      await unpressed();
      if (now === source && of === here()) hear(data);
    };
    now.addEventListener("over", () => {
      over = of;
      close();
    });
    watchBuild(now, close, () => (tries = 0));
    now.onerror = () => again(2 ** Math.min(tries++, 5) * 1000 * (0.5 + Math.random()));
  };
  open();
  document.addEventListener("surface:shown", () => {
    const changed = of !== here() || (source && watched !== keys());
    if (changed && due !== here()) again(200);
  });
  document.addEventListener("visibilitychange", () => (document.hidden ? close() : again(0)));
};
