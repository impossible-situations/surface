import { doc } from "../shared/dom.ts";

const makePlace = () => {
  const el = doc.createElement("div");
  el.dataset.toasts = "";
  el.role = "status";
  el.popover = "manual";
  doc.body.append(el);
  return el;
};

export const toast = (words: string, tone = "") => {
  const box = doc.querySelector<HTMLElement>("[data-toasts]") ?? makePlace();
  const el = doc.createElement("output");
  el.textContent = words;
  el.dataset.tone = tone;
  if (tone === "bad") el.role = "alert";
  if (box.matches(":popover-open")) box.hidePopover();
  box.showPopover();
  box.append(el);
  const leave = () => {
    if (doc.hidden || box.matches(":hover")) return setTimeout(leave, 1000);
    el.dataset.leaving = "";
    void Promise.allSettled(el.getAnimations().map((a) => a.finished)).then(() => {
      el.remove();
      if (!box.childElementCount && box.matches(":popover-open")) box.hidePopover();
    });
  };
  setTimeout(leave, 5000);
};
