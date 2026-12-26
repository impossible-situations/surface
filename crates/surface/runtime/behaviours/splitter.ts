import { along, chord, mirrored } from "@surface/keys";

export const splitter = (bar: HTMLElement, set: (size: number) => void, signal: AbortSignal) => {
  const number = (name: string, fallback: number) => {
    const raw = bar.getAttribute(`aria-value${name}`);
    const value = raw === null || raw === "" ? NaN : +raw;
    return Number.isFinite(value) ? value : fallback;
  };
  const [min, max] = [number("min", 0), number("max", 100)];
  bar.dataset.start ||= String(number("now", (min + max) / 2));
  const start = +bar.dataset.start;
  const across = bar.ariaOrientation === "vertical";
  let before = number("now", start);
  const to = (size: number) => {
    const next = Math.round(Math.min(max, Math.max(min, size)) * 10) / 10;
    if (next === number("now", start)) return;
    bar.ariaValueNow = String(next);
    set(next);
  };
  const collapse = () => {
    const now = number("now", start);
    to(now === min ? (before === min ? start : before) : min);
    before = now;
  };

  bar.addEventListener(
    "keydown",
    (event) => {
      if (chord(event)) return;
      const by = along(bar, event.key, !across);
      if (by) to(number("now", start) + by * (event.shiftKey ? 10 : 1));
      else if (event.key === "Home") to(min);
      else if (event.key === "End") to(max);
      else if (event.key === "Enter") collapse();
      else return;
      event.preventDefault();
    },
    { signal },
  );
  bar.addEventListener("dblclick", () => to(start), { signal });
  let drag: { left: number; top: number; width: number; height: number; rtl: boolean } | undefined;
  const stop = () => {
    drag = undefined;
    delete bar.dataset.dragging;
  };
  bar.addEventListener(
    "pointerdown",
    (event) => {
      if (event.button) return;
      bar.setPointerCapture(event.pointerId);
      bar.dataset.dragging = "";
      const { left, top, width, height } = bar.parentElement!.getBoundingClientRect();
      drag = { left, top, width, height, rtl: across && mirrored(bar) };
    },
    { signal },
  );
  bar.addEventListener(
    "pointermove",
    ({ clientX, clientY }) => {
      if (!drag) return;
      const { left, top, width, height, rtl } = drag;
      if (!width || !height) return;
      const part = across ? (clientX - left) / width : (clientY - top) / height;
      to((rtl ? 1 - part : part) * 100);
    },
    { signal },
  );
  bar.addEventListener("lostpointercapture", stop, { signal });
  signal.addEventListener("abort", stop);
};
