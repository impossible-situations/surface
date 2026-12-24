import { page } from "@surface/core";
import { apply, fetchPatch } from "@surface/patch";

const doc = document;
const LONG = 30_000;
const asked = new Map<string, { answer: Promise<string | undefined>; by: Set<Element> }>();

const fill = (url: string, by: Element) => {
  let one = asked.get(url);
  if (!one) {
    const at = performance.now();
    const answer = fetchPatch(url, { signal: AbortSignal.timeout(LONG) }).then((got) => {
      if (!got) return;
      if (got.status === 401) apply(got.html);
      if (!got.ok) throw Error(`${url} answered ${got.status}`);
      if (![...one!.by].some((el) => el.isConnected && (el as HTMLElement).dataset.from === url)) return;
      apply(got.html, at);
      return got.html;
    });
    one = { answer, by: new Set() };
    asked.set(url, one);
    void answer.catch((error) => setTimeout(reportError, 500, error)).finally(() => asked.delete(url));
  }
  one.by.add(by);
  return one.answer;
};

const arrived = (href: string) => {
  page.leaving = true;
  try {
    history.replaceState(history.state, "", href);
  } finally {
    page.leaving = false;
  }
};

export const mount = (el: HTMLElement) => {
  const gone = new AbortController();
  let url = el.dataset.from!;
  const go = async () => {
    const want = (url = el.dataset.from ?? url);
    delete el.dataset.state;
    const here = location.href;
    const focused = el.contains(doc.activeElement);
    try {
      const html = await fill(want, el);
      if (html === undefined || url !== want) return;
      el.dataset.own = want;
      if (el.dataset.arrives && location.href === here) arrived(el.dataset.arrives);
      const first = focused && doc.getElementById(/<template data-into[^>]*><[^>]* id="([^"]+)"/.exec(html)?.[1] ?? "");
      if (!first || el.isConnected) return;
      first.tabIndex = -1;
      first.focus({ preventScroll: true });
    } catch {
      if (url === want) el.dataset.state = "failed";
    }
  };
  void go();
  el.addEventListener("click", (event) => {
    if (!(event.target as Element).closest("[data-again]")) return;
    event.preventDefault();
    if (el.dataset.state === "failed") void go();
  });
  const { signal } = gone;
  addEventListener("pageshow", (event) => event.persisted && void go(), { signal });
  doc.addEventListener(
    "surface:shown",
    () => {
      if (!el.isConnected) gone.abort();
      else if ((el.dataset.from ?? url) !== url) void go();
    },
    { signal },
  );
};
