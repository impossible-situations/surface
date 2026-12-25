import { page } from "@surface/core";
import { island } from "@surface/island";

type Entry = PerformanceResourceTiming & { value: number; hadRecentInput: boolean; startTime: number; duration: number };

const kinds = ["page", "styles", "scripts", "fonts", "images"] as const;
type Kind = (typeof kinds)[number];
const size = (bytes: number) => (bytes < 1000 ? `${bytes} B` : `${(bytes / 1000).toFixed(bytes < 100_000 ? 1 : 0)} kB`);
const time = (ms: number) => (ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`);
const watch = (type: string, each: (entry: Entry) => void) => {
  try {
    new PerformanceObserver((list) => list.getEntries().forEach((entry) => each(entry as Entry))).observe({
      type,
      buffered: true,
      durationThreshold: 16,
    } as PerformanceObserverInit);
  } catch {}
};

island("site-dock", (host, parts, signal) => {
  const own = new Set((host.dataset.own ?? "").split(" "));
  const sums: Record<Kind, number> = { page: 0, styles: 0, scripts: 0, fonts: 0, images: 0 };
  let kept = 0;
  let moves = 0;
  let moved = 0;
  let slowest = 0;
  let shift = 0;
  let of = "";

  const show = () => {
    const sent = kinds.reduce((sum, kind) => sum + sums[kind], 0);
    parts.weight.textContent = size(sent);
    parts.sent.textContent = size(sent);
    parts.scripts.textContent = size(sums.scripts);
    parts.said.textContent =
      kinds
        .filter((kind) => sums[kind])
        .map((kind) => `${kind} ${size(sums[kind])}`)
        .join(", ") +
      (kept ? `. ${kept} ${kept === 1 ? "file was" : "files were"} already here.` : ".") +
      (moves ? ` Since then, ${moves} ${moves === 1 ? "answer" : "answers"}, ${size(moved)} in all.` : "");
    parts.split.replaceChildren(
      ...kinds
        .filter((kind) => sums[kind])
        .map((kind, i) => {
          const bar = document.createElement("span");
          bar.style.flex = `${sums[kind]} 0 2px`;
          bar.style.background = `oklch(${0.86 - i * 0.13} ${0.16 - i * 0.02} ${158 + i * 28})`;
          return bar;
        }),
    );
  };
  const add = (kind: Kind, entry: Entry) => {
    if (entry.transferSize && entry.transferSize < 400 && entry.encodedBodySize > 400) kept++;
    if (!entry.transferSize) kept++;
    sums[kind] += entry.encodedBodySize;
  };
  watch("navigation", (entry) => {
    add("page", entry);
    show();
  });
  watch("resource", (entry) => {
    const { pathname, searchParams } = new URL(entry.name);
    const file = pathname.split("/").pop()!;
    if (own.has(file) || pathname.startsWith("/tour/") || pathname.includes("/dev/")) return;
    if (file.endsWith(".css")) add("styles", entry);
    else if (file.endsWith(".js")) add("scripts", entry);
    else if (file.endsWith(".woff2")) add("fonts", entry);
    else if (/\.(svg|png|jpg|webp|avif)$/.test(file)) add("images", entry);
    else if (searchParams.get("_format") === "patch") {
      moves++;
      moved += entry.encodedBodySize;
      parts.last.textContent = `${size(entry.encodedBodySize)} in ${time(entry.duration)}`;
    }
    show();
  });
  watch("largest-contentful-paint", (entry) => (parts.paint.textContent = time(entry.startTime)));
  watch("layout-shift", (entry) => {
    if (entry.hadRecentInput) return;
    shift += entry.value;
    parts.shift.textContent = shift.toFixed(shift < 0.001 ? 0 : 3);
  });
  watch("event", (entry) => {
    if (!(entry as any).interactionId || host.contains((entry as any).target)) return;
    slowest = Math.max(slowest, entry.duration);
    parts.press.textContent = time(slowest);
  });

  const about = document.getElementById("dock-about")!;
  const explain = async () => {
    if (of === location.pathname) return;
    of = location.pathname;
    const answer = await fetch(`${host.dataset.notes}?${new URLSearchParams({ of, _format: "patch" })}`);
    const { apply } = await import("@surface/patch");
    if (answer.ok) apply(await answer.text());
  };
  about.addEventListener("toggle", () => about.matches(":popover-open") && void explain(), { signal });
  document.addEventListener("surface:shown", () => about.matches(":popover-open") && void explain(), { signal });
  const again = document.getElementById(sessionStorage.getItem("dock-open") ?? "");
  sessionStorage.removeItem("dock-open");
  if (again) {
    again.style.transition = "none";
    again.showPopover();
    requestAnimationFrame(() => again.style.removeProperty("transition"));
  }
  return {
    leave(event) {
      page.leaving = !event.metaKey && !event.ctrlKey && !event.shiftKey;
      if (page.leaving && matchMedia(document.getElementById("dock-sites")!.dataset.stays!).matches)
        sessionStorage.setItem("dock-open", "dock-sites");
    },
  };
});
