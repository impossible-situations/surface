import { refresh } from "@surface/patch";

export const mount = (el: HTMLElement) => {
  const gone = new AbortController();
  let timer = 0;
  const interval = () => {
    const secs = Number(el.dataset.refresh);
    return Number.isFinite(secs) && secs > 0 ? secs * 1000 : 0;
  };
  const stop = () => {
    clearTimeout(timer);
    gone.abort();
  };
  const beat = () => {
    clearTimeout(timer);
    const ms = interval();
    if (!ms || !el.isConnected) return stop();
    timer = setTimeout(async () => {
      if (!el.isConnected) return stop();
      if (!document.hidden) await refresh();
      if (el.isConnected) beat();
      else stop();
    }, ms);
  };
  beat();
  document.addEventListener(
    "visibilitychange",
    () => {
      if (!el.isConnected) return stop();
      if (!document.hidden) {
        void refresh();
        beat();
      }
    },
    { signal: gone.signal },
  );
  document.addEventListener("surface:shown", () => !el.isConnected && stop(), { signal: gone.signal });
};
