import { page } from "@surface/core";

export const load = (url: string) => {
  const [to, hash] = new URL(url, location.href).href.split("#");
  const same = hash !== undefined && to === location.href.split("#")[0];
  page.leaving = true;
  location.href = url;
  if (same) location.reload();
};
export const natively = (form: HTMLFormElement, by: HTMLElement | null) => {
  form.noValidate = true;
  page.leaving = true;
  form.requestSubmit(by);
};
