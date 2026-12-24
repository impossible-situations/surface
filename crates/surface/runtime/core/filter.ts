const nav = (self as any).navigation;
let typing = 0;

export const mount = (form: HTMLFormElement) =>
  form.addEventListener("input", () => {
    clearTimeout(typing);
    typing = setTimeout(() => {
      const query = new URLSearchParams(new FormData(form) as any);
      if (nav) nav.navigate(`${form.action}?${query}`, { info: "quiet", history: "replace" });
      else form.requestSubmit();
    }, 120);
  });
