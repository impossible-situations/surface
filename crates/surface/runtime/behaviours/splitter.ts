import { along, chord, mirrored } from "@surface/keys";

/** Moves a bar between two panes. Its size is `aria-valuenow`, the first pane's share of both in hundredths. */
export const splitter = (bar: HTMLElement, set: (size: number) => void, signal: AbortSignal) => {
  const number = (name: string) => +bar.getAttribute(`aria-value${name}`)!;
  const [min, max, start] = [number("min"), number("max"), number("now")];
  const across = bar.ariaOrientation === "vertical";
  let before = start;
  const to = (size: number) => {
    const next = Math.round(Math.min(max, Math.max(min, size)) * 10) / 10;
    if (next === number("now")) return;
    bar.ariaValueNow = String(next);
    set(next);
  };
  const collapse = () => {
    const now = number("now");
    to(now === min ? (before === min ? start : before) : min);
    before = now;
  };

  bar.addEventListener("keydown", (event) => {
    if (chord(event)) return;
    const by = along(bar, event.key, !across);
    if (by) to(number("now") + by * (event.shiftKey ? 10 : 1));
    else if (event.key === "Home") to(min);
    else if (event.key === "End") to(max);
    else if (event.key === "Enter") collapse();
    else return;
    event.preventDefault();
  }, { signal });
  bar.addEventListener("dblclick", () => to(start), { signal });
  bar.addEventListener("pointerdown", (event) => {
    if (event.button) return;
    bar.setPointerCapture(event.pointerId);
    bar.dataset.dragging = "";
  }, { signal });
  bar.addEventListener("pointermove", ({ clientX, clientY }) => {
    if (bar.dataset.dragging === undefined) return;
    const { left, top, width, height } = bar.parentElement!.getBoundingClientRect();
    const part = across ? (clientX - left) / width : (clientY - top) / height;
    to((across && mirrored(bar) ? 1 - part : part) * 100);
  }, { signal });
  bar.addEventListener("lostpointercapture", () => delete bar.dataset.dragging, { signal });
};
