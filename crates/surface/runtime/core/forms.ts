import { page } from "@surface/core";

document.addEventListener("submit", (event) => {
  const form = event.target as HTMLFormElement;
  if (event.defaultPrevented || form.method !== "post" || form.hasAttribute("data-native")) return;
  event.preventDefault();
  const by = event.submitter;
  const { draft, guess } = form.dataset;
  const sent = guess !== undefined ? (page.guess?.(form, by) ?? import("@surface/guess").then((m) => m.guess(form, by))) : draft && by?.getAttribute("formaction") === draft ? import("@surface/draft").then((m) => m.draft(form, by)) : import("@surface/patch").then((m) => m.send(form, by));
  sent.catch(() => {
    form.dataset.native = "";
    form.requestSubmit(by);
  });
});
export {};
