import { refresh } from "@surface/patch";

export const watchBuild = (source: EventSource, close: () => void, onMatch?: () => void) => {
  source.addEventListener("build", ({ data }) => {
    onMatch?.();
    if (data === document.documentElement.dataset.build) return;
    close();
    void refresh();
  });
};
