import { page } from "@surface/core";
import { apply, request } from "@surface/patch";

const doc = document;
const LONG = 30_000;
const asked = new Map<string, { answer: Promise<string | undefined>; by: Set<Element> }>();

const fill = (url: string, by: Element) => {
  let one = asked.get(url);
  if (!one) {
    const at = performance.now();
    const answer = request(url, { signal: AbortSignal.timeout(LONG) }).then(async (r) => {
      const html = await r.text();
      if (r.status === 401) apply(html);
      if (!r.ok) throw Error(`${url} answered ${r.status}`);
      // Whoever asked may have been replaced by something that wants a different answer.
      if (![...one!.by].some((el) => el.isConnected && (el as HTMLElement).dataset.from === url)) return;
      apply(html, at);
      return html;
    });
    one = { answer, by: new Set() };
    asked.set(url, one);
    // Leaving the page ends the request too, and is not a fault.
    void answer.catch((error) => setTimeout(reportError, 500, error)).finally(() => asked.delete(url));
  }
  one.by.add(by);
  return one.answer;
};

/** The page now shows what this address would have, so going back or loading again brings the same. */
const arrived = (href: string) => {
  page.leaving = true;
  history.replaceState(history.state, "", href);
  page.leaving = false;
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
    "shown",
    () => {
      if (!el.isConnected) gone.abort();
      else if ((el.dataset.from ?? url) !== url) void go();
    },
    { signal },
  );
};
