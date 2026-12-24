document.addEventListener("keydown", (event) => {
  const { key, target } = event;
  const held = event.metaKey || event.ctrlKey;
  if (event.shiftKey || event.altKey || !/^\w$/.test(key) || (!held && ((target as HTMLElement).matches("input,select,textarea,[role=menuitem]") || document.querySelector("dialog:modal")))) return;
  const el = document.querySelector<HTMLElement>(`[aria-keyshortcuts~="${held ? "Control+" : ""}${key.toUpperCase()}"]`);
  if (!el) return;
  event.preventDefault();
  const dialog = document.getElementById(el.getAttribute("commandfor") ?? "") as HTMLDialogElement | null;
  if (dialog?.open) dialog.close();
  else el.click();
});
export {};
