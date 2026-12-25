import { island } from "@surface/island";

const size = (bytes: number) => (bytes < 1000 ? `${bytes} B` : `${(bytes / 1000).toFixed(1)} kB`);
type Row = { files: Set<string>; pages: Set<string>; bytes: number };

island("byte-log", (host, parts, signal) => {
  const ready = performance.now();
  const rows = new Map<string, Row>();
  let why = "";
  let total = 0;
  const show = (name: string) => {
    const el = host.querySelector<HTMLElement>(`[data-for="${name}"]`)!;
    const { files, pages, bytes } = rows.get(name)!;
    const came = [...files, ...(name === "links" && pages.size ? [`${pages.size} page${pages.size > 1 ? "s" : ""}`] : pages)];
    el.dataset.came = "true";
    el.querySelector(":nth-child(2)")!.textContent = came.join(", ") || (name === "fold" ? "Nothing" : "Nothing new");
    el.lastElementChild!.textContent = came.length && !bytes ? "kept" : size(bytes);
  };
  const row = (name: string) => rows.get(name) ?? rows.set(name, { files: new Set(), pages: new Set(), bytes: 0 }).get(name)!;
  const heard = ({ target, type }: Event) => {
    const link = (target as Element).closest?.("a[href]");
    const name = link ? "links" : (target as Element).closest?.<HTMLElement>("[data-try]")?.dataset.try;
    if (!name) return;
    why = name;
    if (type === "click" && !link) setTimeout(() => (row(name), show(name)), 300);
  };
  for (const type of ["pointerover", "focusin", "click"]) document.addEventListener(type, heard, { capture: true, passive: true, signal });
  const seen = new PerformanceObserver((list) => {
    for (const entry of list.getEntries() as PerformanceResourceTiming[]) {
      const { pathname, search } = new URL(entry.name);
      if (!why || entry.startTime < ready || pathname.startsWith("/tour/")) continue;
      const now = row(why);
      const bytes = entry.transferSize && entry.encodedBodySize;
      if (search.includes("_format")) now.pages.add(pathname);
      else
        now.files.add(
          pathname
            .split("/")
            .pop()!
            .replace(/(\.[0-9a-f]{12})?\.js$/, ""),
        );
      now.bytes += bytes;
      total += bytes;
      show(why);
      parts.total.textContent = size(total);
    }
  });
  seen.observe({ type: "resource" });
  signal.addEventListener("abort", () => seen.disconnect());
  return {};
});
