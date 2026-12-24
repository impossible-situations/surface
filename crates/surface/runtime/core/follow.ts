import { hear, holding, refresh, released } from "@surface/patch";

/** Keeps the open page up to date. What the page holds goes with each connection, so a message that never arrives is made good by the next one. */
export const mount = (el: HTMLElement) => {
  let source: EventSource | undefined;
  let of = "";
  let over = "";
  let due = "";
  let tries = 0;
  let soon: ReturnType<typeof setTimeout>;
  const here = () => location.pathname + location.search;
  const close = () => {
    source?.close();
    source = undefined;
    of = "";
  };
  const again = (wait: number) => {
    close();
    clearTimeout(soon);
    due = here();
    soon = setTimeout(open, wait);
  };
  const open = () => {
    due = "";
    const holds = holding()["surface-holds"];
    // Without HTTP/2 a browser allows a site six connections, which a page of frames would use up.
    if (self !== top || source || document.hidden || over === here() || !holds?.includes("~")) return;
    over = "";
    of = here();
    const now = (source = new EventSource(`${el.dataset.at}?${new URLSearchParams({ of, holds })}`));
    now.onmessage = async ({ data }) => {
      await released();
      if (now === source && of === here()) hear(data);
    };
    now.addEventListener("over", () => {
      over = of;
      close();
    });
    now.addEventListener("build", ({ data }) => {
      tries = 0;
      if (data === document.documentElement.dataset.build) return;
      close();
      void refresh();
    });
    now.onerror = () => again(2 ** Math.min(tries++, 5) * 1000 * (0.5 + Math.random()));
  };
  open();
  document.addEventListener("shown", () => of !== here() && due !== here() && again(200));
  document.addEventListener("visibilitychange", () => (document.hidden ? close() : again(0)));
};
