import { layout, overlays, settled, type Flaw } from "./layout.ts";

const one = new URLSearchParams(location.search).getAll("page");
const { pages: every, widths } = JSON.parse(document.body.dataset.layout!) as { pages: string[]; widths: number[] };
const pages = one.length ? one : every;
const HEIGHT = 800;
const SCALE = 0.3;

const style = new CSSStyleSheet();
style.replaceSync(
  `body{margin:2rem;font:14px/1.5 system-ui;color-scheme:light dark}h1,h2{font-size:1rem;margin:1.5rem 0 .5rem}.row{display:flex;gap:1rem;align-items:start;overflow:auto}figure{margin:0}figcaption{opacity:.7}figure[data-bad] figcaption{color:light-dark(#b3261e,#ffb4ab);opacity:1;font-weight:600}.frame{overflow:clip;border:1px solid #8886}iframe{border:0;transform-origin:0 0;scale:${SCALE}}li{margin:.25rem 0}`,
);
document.adoptedStyleSheets.push(style);

const make = (tag: string, words = "", into: Element = document.body) => {
  const el = document.createElement(tag);
  el.textContent = words;
  into.append(el);
  return el;
};
const title = make("h1", "Checking");
title.role = "status";
const list = make("ol");
const flaws: (Flaw & { page: string; width: number })[] = [];

const look = async (row: Element, page: string, width: number) => {
  const figure = make("figure", "", row);
  const caption = make("figcaption", `${width}`, figure);
  const box = make("div", "", figure);
  box.className = "frame";
  box.style.cssText = `inline-size:${width * SCALE}px;block-size:${HEIGHT * SCALE}px`;
  const frame = document.createElement("iframe");
  frame.title = `${page} at ${width}`;
  frame.style.cssText = `inline-size:${width}px;block-size:${HEIGHT}px`;
  frame.src = page;
  const loaded = new Promise<void>((done, fail) => {
    const timer = setTimeout(() => fail(Error(`timed out loading ${page}`)), 15_000);
    const end = (fn: () => void) => () => {
      clearTimeout(timer);
      fn();
    };
    frame.addEventListener("load", end(done), { once: true });
    frame.addEventListener(
      "error",
      end(() => fail(Error(`failed loading ${page}`))),
      { once: true },
    );
  });
  box.append(frame);
  let found: Flaw[];
  try {
    await loaded;
    const win = frame.contentWindow as Window & typeof globalThis;
    await settled(win);
    found = [...layout(win, win.document, true), ...(await overlays(win))];
  } catch (error) {
    found = [{ what: page, rule: "broken", why: error instanceof Error ? error.message : String(error) }];
  }
  if (!found.length) return;
  figure.dataset.bad = "";
  caption.textContent = `${width}: ${found.length} to fix`;
  for (const flaw of found) {
    flaws.push({ ...flaw, page, width });
    make("li", `${page} at ${width}: ${flaw.what} is ${flaw.rule}. ${flaw.why}`, list);
  }
};

const jobs = pages.flatMap((page) => {
  make("h2", page);
  const row = make("div");
  row.className = "row";
  return widths.map((width) => () => look(row, page, width));
});
const all = jobs.length;
const next = async (): Promise<void> => {
  const job = jobs.shift();
  if (!job) return;
  await job();
  title.textContent = `Checking, ${all - jobs.length} of ${all}`;
  return next();
};
await Promise.all(Array.from({ length: 8 }, next));
title.textContent = flaws.length ? `${flaws.length} to fix` : `${pages.length} pages hold at ${widths.length} widths`;
document.body.dataset.flaws = JSON.stringify(flaws);
