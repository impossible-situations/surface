export const chord = (event: KeyboardEvent) => event.altKey || event.ctrlKey || event.metaKey;
export const composing = (event: KeyboardEvent) => event.isComposing || event.keyCode === 229;
export const mirrored = (el: Element) => getComputedStyle(el).direction === "rtl";

export const along = (el: Element, key: string, upright = false) =>
  upright ? +(key === "ArrowDown") - +(key === "ArrowUp") : (+(key === "ArrowRight") - +(key === "ArrowLeft")) * (mirrored(el) ? -1 : 1);

export const stop = (items: HTMLElement[], item?: HTMLElement) => {
  for (const one of items) one.tabIndex = one === item ? 0 : -1;
};
