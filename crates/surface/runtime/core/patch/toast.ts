const makePlace = () => {
  const el = document.createElement("div");
  el.dataset.toasts = "";
  el.role = "status";
  el.popover = "manual";
  document.body.append(el);
  return el;
};

export const toast = (words: string, tone = "") => {
  const box = document.querySelector<HTMLElement>("[data-toasts]") ?? makePlace();
  const el = document.createElement("output");
  el.textContent = words;
  el.dataset.tone = tone;
  if (tone === "bad") el.role = "alert";
  if (box.matches(":popover-open")) box.hidePopover();
  box.showPopover();
  box.append(el);
  const leave = () => {
    if (document.hidden || box.matches(":hover")) return setTimeout(leave, 1000);
    el.dataset.leaving = "";
    void Promise.allSettled(el.getAnimations().map((a) => a.finished)).then(() => {
      el.remove();
      if (!box.childElementCount && box.matches(":popover-open")) box.hidePopover();
    });
  };
  setTimeout(leave, 5000);
};
