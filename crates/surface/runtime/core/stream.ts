import { hear, refresh, unpressed } from "@surface/patch";

export const mount = (el: HTMLElement) => {
  let source: EventSource | undefined;
  let last = "";
  let waiting: string[] = [];

  const show = async () => {
    await unpressed();
    const html = waiting.join("");
    waiting = [];
    if (html && el.isConnected) hear(html);
  };
  const close = () => {
    source?.close();
    source = undefined;
  };
  const open = () => {
    if (self !== top || source || document.hidden || !el.isConnected || !el.dataset.stream) return;
    const url = new URL(el.dataset.stream!, location.href);
    if (last) url.searchParams.set("at", last);
    source = new EventSource(url);
    source.onmessage = ({ data, lastEventId }) => {
      if (!el.isConnected) return close();
      last = lastEventId;
      if (waiting.push(data) === 1) requestAnimationFrame(show);
    };
    source.addEventListener("again", ({ lastEventId }) => {
      last = lastEventId;
      waiting = [];
      void refresh(true);
    });
    source.addEventListener("build", ({ data }) => {
      if (data === document.documentElement.dataset.build) return;
      close();
      void refresh();
    });
    source.onerror = () => source?.readyState === 2 && (close(), setTimeout(open, 5000));
  };
  open();
  const path = () => el.dataset.stream?.split("?")[0];
  let from = path();
  document.addEventListener("shown", () => {
    if (el.isConnected && path() === from) return;
    close();
    from = path();
    last = "";
    if (from) open();
  });
  document.addEventListener("visibilitychange", () => (document.hidden ? close() : open()));
};
