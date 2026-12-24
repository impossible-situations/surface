import { along, chord } from "@surface/keys";

const typing = (el: Element) => el.matches("textarea,input:not([type=checkbox],[type=radio],[type=button])") && (el as HTMLInputElement);

export const roving = (list: HTMLElement, items: () => HTMLElement[], signal: AbortSignal, moved?: (item: HTMLElement) => void) => {
  const stop = (item?: HTMLElement) => {
    for (const one of items()) one.tabIndex = one === item ? 0 : -1;
  };
  const holding = (at: EventTarget | null) => items().findIndex((item) => item.contains(at as Node));

  list.addEventListener("focusin", ({ target }) => {
    const item = items()[holding(target)];
    if (item) stop(item);
  }, { signal });
  list.addEventListener("keydown", (event) => {
    const all = items();
    const at = holding(event.target);
    const by = along(list, event.key, list.ariaOrientation === "vertical");
    const field = typing(event.target as Element);
    if (at < 0 || chord(event) || event.shiftKey) return;
    if (field && (!by || field.selectionStart !== field.selectionEnd || field.selectionStart !== (event.key === "ArrowRight" || event.key === "ArrowDown" ? field.value.length : 0))) return;
    const item = by ? all.at((at + by) % all.length) : event.key === "Home" ? all[0] : event.key === "End" ? all.at(-1) : undefined;
    if (!item) return;
    event.preventDefault();
    item.focus();
    moved?.(item);
  }, { signal });
  if (!items().some((item) => item.tabIndex === 0) || items().filter((item) => item.tabIndex === 0).length > 1) stop(items()[Math.max(holding(document.activeElement), 0)]);
};
