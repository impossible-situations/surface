import { target as of } from "@surface/core";
import { doc, on } from "./shared/dom.ts";

on("keydown", (event: KeyboardEvent) => {
  const { key, target } = event;
  const held = event.metaKey || event.ctrlKey;
  if (event.isComposing || event.shiftKey || event.altKey || !/^\w$/.test(key)) return;
  if (
    !held &&
    ((target as HTMLElement).isContentEditable ||
      (target as Element).matches("input,select,textarea,[role=menuitem]") ||
      doc.querySelector("dialog:modal"))
  )
    return;
  const el = doc.querySelector<HTMLElement>(`[aria-keyshortcuts~="${held ? "Control+" : ""}${key.toUpperCase()}"]`);
  if (!el || el.closest(":disabled,[inert]")) return;
  event.preventDefault();
  const dialog = of(el) as HTMLDialogElement | null;
  if (dialog?.open) dialog.close();
  else el.click();
});
