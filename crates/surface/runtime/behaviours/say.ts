const doc = document;

export const say = (words: string, near: Element) => {
  if ("ariaNotify" in doc) return (doc as any).ariaNotify(words, { priority: "high" });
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
