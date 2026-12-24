const doc = document;
const notify = (el: any, words: string) => el.ariaNotify?.(words, { priority: "high" });

export const say = (words: string, near: Element) => {
  if ("ariaNotify" in doc) return notify(doc, words);
  const place = near.closest("dialog") ?? doc.body;
  let box = place.querySelector<HTMLElement>(":scope > [data-say]");
  if (!box) {
    box = doc.createElement("div");
    box.dataset.say = "";
    box.ariaLive = "assertive";
    Object.assign(box.style, { position: "fixed", inlineSize: "1px", blockSize: "1px", overflow: "hidden", clipPath: "inset(50%)" });
    place.append(box);
  }
  box.textContent = "";
  setTimeout(() => (box.textContent = words), 100);
};
