import { along, chord, stop } from "@surface/keys";
import { typeahead } from "@surface/typeahead";

export const tree = (root: HTMLElement, signal: AbortSignal) => {
  const role = "[role=treeitem]";
  const all = () => [...root.querySelectorAll<HTMLElement>(role)];
  const over = (item: Element) => item.parentElement!.closest<HTMLElement>(role);
  const seen = () => all().filter((item) => !item.parentElement!.closest('[aria-expanded="false"]'));
  const row = (item: HTMLElement) => item.firstElementChild as HTMLElement;
  const search = typeahead();

  const go = (item?: HTMLElement | null) => {
    if (!item) return;
    stop(all(), item);
    item.focus();
  };
  const fold = (item: HTMLElement, open: boolean) => {
    if (!open && item !== document.activeElement && item.contains(document.activeElement)) go(item);
    item.ariaExpanded = String(open);
    if (!all().some((one) => one.tabIndex === 0 && one.checkVisibility())) item.tabIndex = 0;
  };

  const fix = () => {
    const here = seen();
    stop(
      all(),
      here.find((item) => item === document.activeElement) ??
        here.find((item) => item.ariaCurrent && item.ariaCurrent !== "false") ??
        here[0],
    );
  };

  root.addEventListener(
    "keydown",
    (event) => {
      const item = (event.target as Element).closest<HTMLElement>(role);
      if (!item || !root.contains(item) || chord(event)) return;
      const rows = seen();
      const at = rows.indexOf(item);
      const by = along(root, event.key);
      const open = item.ariaExpanded;
      if (by > 0) {
        if (open === "false") fold(item, true);
        else if (open === "true" && item.contains(rows[at + 1] ?? null)) go(rows[at + 1]);
      } else if (by < 0) open === "true" ? fold(item, false) : go(over(item));
      else if (event.key === "ArrowDown") go(rows[at + 1]);
      else if (event.key === "ArrowUp") go(rows[at - 1]);
      else if (event.key === "Home") go(rows[0]);
      else if (event.key === "End") go(rows.at(-1));
      else if (event.key === "Enter" || (event.key === " " && !event.repeat)) (row(item).querySelector("a") ?? row(item)).click();
      else if (event.key === "*") rows.filter((one) => over(one) === over(item) && one.ariaExpanded).forEach((one) => fold(one, true));
      else {
        const hit = search(event, rows.map(row), at);
        if (!hit) return;
        go(hit.parentElement);
      }
      event.preventDefault();
    },
    { signal },
  );
  root.addEventListener(
    "click",
    ({ target }) => {
      const item = (target as Element).closest<HTMLElement>(role);
      if (!item || !row(item).contains(target as Node)) return;
      go(item);
      if (item.ariaExpanded && !(target as Element).closest("a")) fold(item, item.ariaExpanded === "false");
    },
    { signal },
  );
  document.addEventListener("surface:shown", fix, { signal });
  fix();
};
