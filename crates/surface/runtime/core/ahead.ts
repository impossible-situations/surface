/** Asks for a page as soon as someone is about to open it: after a short rest over a link, or at once when it is pressed. */
let resting = 0;
const go = ({ target, type }: Event) => {
  clearTimeout(resting);
  const link = target instanceof Element && target.closest<HTMLAnchorElement>("a[href]");
  if (!link || link.origin !== location.origin || link.target || link.href.split("#")[0] === location.href.split("#")[0]) return;
  resting = setTimeout(() => import("@surface/patch").then((m) => m.ahead(link.href)), type === "pointerover" ? 80 : 0);
};
for (const type of ["pointerover", "pointerdown"]) document.addEventListener(type, go, { passive: true });
export {};
