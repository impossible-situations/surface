/// <reference path="../env.d.ts" />
const doc = document;
const timers = new WeakMap<Element, number>();

export const say = (words: string, near: Element) => {
  if (doc.ariaNotify) return doc.ariaNotify(words, { priority: "high" });
  const place = near.closest("dialog") ?? doc.body;
  let box = place.querySelector<HTMLElement>(":scope > [data-say]");
  if (!box) {
    box = doc.createElement("div");
    box.dataset.say = "";
    box.ariaLive = "assertive";
    Object.assign(box.style, { position: "fixed", inlineSize: "1px", blockSize: "1px", overflow: "hidden", clipPath: "inset(50%)" });
    place.append(box);
  }
  clearTimeout(timers.get(box));
  box.textContent = "";
  timers.set(
    box,
    setTimeout(() => (box.textContent = words), 100),
  );
};
