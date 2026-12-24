import { target as of } from "@surface/core";
import { on } from "./shared/dom.ts";

if (!("commandForElement" in HTMLButtonElement.prototype))
  on("click", ({ target }: MouseEvent) => {
    const button = (target as Element).closest?.("[commandfor]");
    const dialog = button && (of(button) as HTMLDialogElement | null);
    if (dialog?.localName !== "dialog") return;
    const cmd = button!.getAttribute("command");
    if (cmd === "show-modal") dialog.open || dialog.showModal();
    else if (cmd === "close") dialog.close();
  });
