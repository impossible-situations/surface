import { hear, refresh, unpressed } from "@surface/patch";
import { watchBuild } from "./shared/sse.ts";

export const mount = (el: HTMLElement) => {
  const gone = new AbortController();
  let source: EventSource | undefined;
  let last = "";
  let waiting: string[] = [];
  let retry = 0;

  const show = async () => {
    await unpressed();
    const html = waiting.join("");
    waiting = [];
    if (html && el.isConnected) hear(html);
  };
  const close = () => {
    clearTimeout(retry);
    source?.close();
    source = undefined;
  };
  const open = () => {
    if (self !== top || source || document.hidden || !el.isConnected || !el.dataset.stream) return;
    const url = new URL(el.dataset.stream, location.href);
    if (last) url.searchParams.set("at", last);
    source = new EventSource(url);
    source.onmessage = ({ data, lastEventId }) => {
      if (!el.isConnected) return close();
      if (lastEventId) last = lastEventId;
      if (waiting.push(data) === 1) requestAnimationFrame(show);
    };
    source.addEventListener("again", ({ lastEventId }) => {
      if (lastEventId) last = lastEventId;
      waiting = [];
      void refresh(true);
    });
    watchBuild(source, close);
    source.onerror = () => {
      if (source?.readyState !== 2) return;
      close();
      if (el.isConnected) retry = setTimeout(open, 5000);
    };
  };
  open();
  let from = el.dataset.stream;
  const { signal } = gone;
  document.addEventListener(
    "surface:shown",
    () => {
      if (!el.isConnected) {
        close();
        return gone.abort();
      }
      if (el.dataset.stream === from) return;
      close();
      from = el.dataset.stream;
      last = "";
      if (from) open();
    },
    { signal },
  );
  document.addEventListener("visibilitychange", () => (document.hidden ? close() : open()), { signal });
};
