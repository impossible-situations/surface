export const fields = "input,textarea,select";
export const first = (el: HTMLSelectElement) =>
  Math.max(
    [...el.options].findIndex((o) => o.defaultSelected),
    0,
  );
export const ticks = (el: any) => el.type === "checkbox" || el.type === "radio";
const isFile = (el: any) => el.localName === "input" && el.type === "file";
export const edited = (el: any): boolean =>
  el.localName === "select"
    ? el.multiple
      ? [...el.options].some((o: HTMLOptionElement) => o.selected !== o.defaultSelected)
      : el.selectedIndex !== first(el)
    : ticks(el)
      ? el.checked !== el.defaultChecked
      : !isFile(el) && el.localName !== "output" && "defaultValue" in el && el.value !== el.defaultValue;
export const starts = (el: any) =>
  el.localName === "select"
    ? el.multiple
      ? [...el.options].filter((o: HTMLOptionElement) => o.defaultSelected).map((o: HTMLOptionElement) => o.value)
      : el.options[first(el)]?.value
    : ticks(el)
      ? el.defaultChecked
      : el.defaultValue;
export const drawn = new WeakMap<Element, unknown>();
export const settle = (el: any, was: any) => {
  if (isFile(el) || el.localName === "output") return;
  if (!drawn.has(el)) drawn.set(el, starts(el));
  reset(el, was);
};
const reset = (el: any, was: any) => {
  if (el.localName === "select") {
    const chosen = [...el.selectedOptions];
    const want = Array.isArray(was) ? new Set(was) : null;
    for (const option of el.options) option.defaultSelected = want ? want.has(option.value) : option.value === was;
    for (const option of chosen) option.selected = true;
  } else if (ticks(el)) el.defaultChecked = was;
  else if (!isFile(el) && "defaultValue" in el && el.localName !== "output") el.defaultValue = was;
};
export const redraw = (el: any) => {
  if (!drawn.has(el)) return;
  const mine = edited(el);
  const was: any = drawn.get(el);
  drawn.delete(el);
  reset(el, was);
  if (mine || isFile(el) || el.localName === "output") return;
  if (el.localName === "select") {
    if (el.multiple) for (const option of el.options) option.selected = option.defaultSelected;
    else el.selectedIndex = first(el);
  } else if (ticks(el)) el.checked = was;
  else el.value = was;
};
export const unsent = (from: Element) => [from, ...from.querySelectorAll(fields)].forEach(redraw);
export const value = (el: any) =>
  el.localName === "select" && el.multiple
    ? [...el.selectedOptions].map((o: HTMLOptionElement) => o.value)
    : ticks(el)
      ? el.checked
      : el.value;
