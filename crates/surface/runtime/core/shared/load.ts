import { page } from "@surface/core";

export const load = (url: string) => {
  const dest = new URL(url, location.href);
  if (dest.protocol !== "http:" && dest.protocol !== "https:") return;
  const [to, hash] = dest.href.split("#");
  const same = hash !== undefined && to === location.href.split("#")[0];
  page.leaving = true;
  location.href = dest.href;
  if (same) location.reload();
};
export const natively = (form: HTMLFormElement, by: HTMLElement | null) => {
  form.noValidate = true;
  page.leaving = true;
  form.requestSubmit(by);
};
