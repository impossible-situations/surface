export const every = (all: HTMLInputElement, boxes: () => HTMLInputElement[], signal: AbortSignal) => {
  const free = () => boxes().filter((box) => !box.disabled);
  let last: HTMLInputElement | undefined;
  const show = () => {
    const on = boxes().filter((box) => box.checked).length;
    all.checked = on > 0 && on === boxes().length;
    all.indeterminate = on > 0 && !all.checked;
  };
  all.addEventListener("change", () => {
    const on = free().some((box) => !box.checked);
    for (const box of free()) box.checked = on;
    show();
  }, { signal });
  document.addEventListener("click", (event) => {
    const list = free();
    const at = list.indexOf(event.target as HTMLInputElement);
    if (at < 0) return;
    const from = last && event.shiftKey ? list.indexOf(last) : -1;
    if (from >= 0) for (const box of list.slice(Math.min(from, at), Math.max(from, at) + 1)) box.checked = list[at]!.checked;
    last = list[at];
  }, { signal });
  document.addEventListener("change", (event) => event.target !== all && boxes().includes(event.target as HTMLInputElement) && show(), { signal });
  document.addEventListener("shown", show, { signal });
  all.form?.addEventListener("reset", () => setTimeout(show), { signal });
  show();
};
