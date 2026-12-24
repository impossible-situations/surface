export const calm = matchMedia("(prefers-reduced-motion: reduce)");
const time = { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" };

export const tops = (els: Iterable<Element>) => new Map([...els].map((el) => [el, el.getBoundingClientRect().top]));
export const slide = (el: Element, from: number) => {
  const by = from - el.getBoundingClientRect().top;
  if (by) el.animate({ translate: [`0 ${by}px`, "0"] }, time);
};
export const arrive = (el: Element) => el.animate({ opacity: [0, 1], scale: [0.98, 1] }, time);
