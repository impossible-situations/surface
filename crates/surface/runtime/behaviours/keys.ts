export const chord = (event: KeyboardEvent) => event.altKey || event.ctrlKey || event.metaKey;
export const mirrored = (el: Element) => getComputedStyle(el).direction === "rtl";

export const along = (el: Element, key: string, upright = false) =>
  upright ? +(key === "ArrowDown") - +(key === "ArrowUp") : (+(key === "ArrowRight") - +(key === "ArrowLeft")) * (mirrored(el) ? -1 : 1);
