import { formParams } from "./shared/form.ts";

const nav = self.navigation;

export const mount = (form: HTMLFormElement) => {
  let typing = 0;
  form.addEventListener("input", () => {
    clearTimeout(typing);
    typing = setTimeout(() => {
      if (!form.isConnected) return;
      const to = new URL(form.getAttribute("action") ?? "", location.href);
      to.search = formParams(new FormData(form)).toString();
      to.hash = "";
      if (nav) nav.navigate(to.href, { info: "quiet", history: "replace" });
      else form.requestSubmit();
    }, 120);
  });
};
