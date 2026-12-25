import { on, patch } from "./shared/dom.ts";

let resting = 0;
const go = ({ target, type }: Event) => {
  clearTimeout(resting);
  const link = target instanceof Element && target.closest<HTMLAnchorElement>("a[href]");
  if (
    type === "click" ||
    !link ||
    link.origin !== location.origin ||
    link.target ||
    link.matches("[download],[data-native]") ||
    link.href.split("#")[0] === location.href.split("#")[0]
  )
    return;
  resting = setTimeout(() => patch().then((m) => m.ahead(link.href)), type === "pointerover" ? 80 : 0);
};
on("pointerover pointerdown click", go, { passive: true });
