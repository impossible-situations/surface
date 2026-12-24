import { layout, settled } from "./layout.ts";

type News = { at: number; full: number; css: string; faults: string };
const seen = +document.documentElement.dataset.dev!;
let at = seen;
let reloading = false;
addEventListener("beforeunload", (event) => reloading && event.stopImmediatePropagation(), true);

const sheet = new CSSStyleSheet();
sheet.replaceSync(
  "surface-faults{position:fixed;inset:auto 0 0;z-index:9;max-height:60vh;overflow:auto;padding:1rem;background:#1b1b1f;color:#ffd9d4;font:13px/1.6 ui-monospace,monospace;white-space:pre-wrap}surface-faults:empty{display:none}",
);
document.adoptedStyleSheets.push(sheet);
const box = document.createElement("surface-faults");
box.role = "status";
document.body.append(box);

const listen = async () => {
  for (;;) {
    try {
      const news: News = await (await fetch(`${document.documentElement.dataset.from}/dev/next?seen=${at}`)).json();
      box.textContent = news.faults;
      if (news.full > seen) {
        reloading = true;
        return location.reload();
      }
      const link = document.querySelector<HTMLLinkElement>("link[data-sheet]");
      if (news.at !== at && !link && !news.faults) {
        reloading = true;
        return location.reload();
      }
      if (news.at !== at && link) link.href = `/assets/${news.css}`;
      at = news.at;
    } catch {
      await new Promise((again) => setTimeout(again, 400));
    }
  }
};
const warn = async () => {
  await settled(window);
  for (const { what, rule, why } of layout(window)) console.warn(`${what} is ${rule} at ${innerWidth} wide. ${why}`);
};
if (self === top) {
  void listen();
  let resting = 0;
  const again = () => {
    clearTimeout(resting);
    resting = setTimeout(warn, 600);
  };
  addEventListener("resize", again);
  again();
}
