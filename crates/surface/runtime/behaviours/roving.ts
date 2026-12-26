import { along, chord, stop } from "@surface/keys";

const typing = (el: Element) => el.matches("textarea,input:not([type=checkbox],[type=radio],[type=button])") && (el as HTMLInputElement);

export const roving = (list: HTMLElement, items: () => HTMLElement[], signal: AbortSignal, moved?: (item: HTMLElement) => void) => {
  const holding = (all: HTMLElement[], at: EventTarget | null) => all.findIndex((item) => item.contains(at as Node));

  const fix = () => {
    const all = items();
    if (all.filter((item) => item.tabIndex === 0).length !== 1) stop(all, all[Math.max(holding(all, document.activeElement), 0)]);
  };

  list.addEventListener(
    "focusin",
    ({ target }) => {
      const all = items();
      const item = all[holding(all, target)];
      if (item) stop(all, item);
    },
    { signal },
  );
  list.addEventListener(
    "keydown",
    (event) => {
      const all = items();
      const at = holding(all, event.target);
      const by = along(list, event.key, list.ariaOrientation === "vertical");
      const field = typing(event.target as Element);
      if (at < 0 || chord(event) || event.shiftKey) return;
      if (
        field &&
        (!by ||
          field.selectionStart === null ||
          field.selectionStart !== field.selectionEnd ||
          field.selectionStart !== (by > 0 ? field.value.length : 0))
      )
        return;
      const item = by ? all.at((at + by) % all.length) : event.key === "Home" ? all[0] : event.key === "End" ? all.at(-1) : undefined;
      if (!item) return;
      event.preventDefault();
      item.focus();
      moved?.(item);
    },
    { signal },
  );
  document.addEventListener("surface:shown", fix, { signal });
  fix();
};
