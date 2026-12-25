export const every = (all: HTMLInputElement, boxes: () => HTMLInputElement[], signal: AbortSignal) => {
  const free = () => boxes().filter((box) => !box.disabled);
  let last: HTMLInputElement | undefined;
  let setting = false;
  const set = (box: HTMLInputElement, on: boolean) => {
    if (box.checked === on) return;
    box.checked = on;
    for (const type of ["input", "change"]) box.dispatchEvent(new Event(type, { bubbles: true }));
  };
  const show = () => {
    const on = boxes().filter((box) => box.checked).length;
    all.checked = on > 0 && on === boxes().length;
    all.indeterminate = on > 0 && !all.checked;
  };
  all.addEventListener(
    "change",
    () => {
      const on = free().some((box) => !box.checked);
      setting = true;
      try {
        for (const box of free()) set(box, on);
      } finally {
        setting = false;
      }
      show();
    },
    { signal },
  );
  document.addEventListener(
    "click",
    (event) => {
      const list = free();
      const at = list.indexOf(event.target as HTMLInputElement);
      if (at < 0) return;
      const from = last && event.shiftKey ? list.indexOf(last) : -1;
      if (from >= 0) {
        setting = true;
        try {
          for (const box of list.slice(Math.min(from, at), Math.max(from, at) + 1)) if (box !== list[at]) set(box, list[at]!.checked);
        } finally {
          setting = false;
        }
        show();
      }
      last = list[at];
    },
    { signal },
  );
  document.addEventListener(
    "change",
    (event) => !setting && event.target !== all && boxes().includes(event.target as HTMLInputElement) && show(),
    { signal },
  );
  document.addEventListener("surface:shown", show, { signal });
  all.form?.addEventListener("reset", () => setTimeout(show), { signal });
  show();
};
