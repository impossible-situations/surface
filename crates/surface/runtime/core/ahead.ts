let resting = 0;
const go = ({ target, type }: Event) => {
  clearTimeout(resting);
  const link = target instanceof Element && target.closest<HTMLAnchorElement>("a[href]");
  if (type === "click" || !link || link.origin !== location.origin || link.target || link.href.split("#")[0] === location.href.split("#")[0]) return;
  resting = setTimeout(() => import("@surface/patch").then((m) => m.ahead(link.href)), type === "pointerover" ? 80 : 0);
};
for (const type of ["pointerover", "pointerdown", "click"]) document.addEventListener(type, go, { passive: true });
export {};
