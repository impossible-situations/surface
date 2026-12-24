import { page } from "@surface/core";
import { on, patch } from "./shared/dom.ts";

on("submit", (event: SubmitEvent) => {
  const form = event.target as HTMLFormElement;
  const by = event.submitter as HTMLButtonElement | HTMLInputElement | null;
  if (event.defaultPrevented || (by?.formMethod || form.method) !== "post" || by?.formTarget || form.target || form.matches("[data-native]")) return;
  event.preventDefault();
  const { draft, guess } = form.dataset;
  const sent = guess !== undefined ? (page.guess?.(form, by) ?? import("@surface/guess").then((m) => m.guess(form, by))) : draft && by?.getAttribute("formaction") === draft ? import("@surface/draft").then((m) => m.draft(form, by)) : patch().then((m) => m.send(form, by));
  sent.catch(() => {
    form.dataset.native = "";
    page.leaving = true;
    form.requestSubmit(by);
  });
});
export {};
