import { island } from "@surface/island";

island("sign-here", (_, parts, signal) => {
  const pad = parts.pad as SVGSVGElement;
  const value = parts.value as HTMLInputElement;
  const say = (path: string) => {
    parts.ink.setAttribute("d", path);
    value.value = path;
    value.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const at = ({ clientX, clientY }: PointerEvent) => {
    const { left, top, width } = pad.getBoundingClientRect();
    return [clientX - left, clientY - top].map((n) => Math.round((n * 600) / width)) as [number, number];
  };
  let last: [number, number] | undefined;
  let path = "";

  pad.addEventListener(
    "pointerdown",
    (event) => {
      if (event.button || last || pad.closest("fieldset:disabled")) return;
      event.preventDefault();
      pad.setPointerCapture(event.pointerId);
      last = at(event);
      path = `${value.value}M${last.join(" ")}h0`;
      parts.ink.setAttribute("d", path);
    },
    { signal },
  );
  pad.addEventListener(
    "pointermove",
    (event) => {
      if (!last) return;
      for (const one of event.getCoalescedEvents?.() ?? [event]) {
        const [x, y] = at(one);
        const [dx, dy] = [x - last[0], y - last[1]];
        if (Math.abs(dx) + Math.abs(dy) < 3) continue;
        path += `l${dx} ${dy}`;
        last = [x, y];
      }
      parts.ink.setAttribute("d", path);
    },
    { signal },
  );
  for (const type of ["pointerup", "pointercancel"] as const)
    pad.addEventListener(
      type,
      () => {
        if (last) say(path);
        last = undefined;
      },
      { signal },
    );
  return {
    clear() {
      if (value.value) say("");
    },
  };
});
