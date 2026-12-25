import { island } from "@surface/island";

island("ui-signature", (_, parts, signal) => {
  const pad = parts.pad as SVGSVGElement;
  const value = parts.value as HTMLInputElement;
  const label = (pad.ariaLabel ?? "Signature").replace(/, (not )?signed$/, "");
  const initial = value.value;
  const draw = (path: string) => {
    parts.ink.setAttribute("d", path);
    pad.ariaLabel = `${label}, ${path ? "signed" : "not signed"}`;
  };
  const say = (path: string) => {
    draw(path);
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
  const finish = () => {
    if (!last) return;
    last = undefined;
    say(path);
  };
  const abort = () => {
    if (!last) return;
    last = undefined;
    draw(value.value);
  };
  pad.addEventListener("pointerup", finish, { signal });
  pad.addEventListener("lostpointercapture", finish, { signal });
  pad.addEventListener("pointercancel", abort, { signal });
  value.form?.addEventListener(
    "reset",
    () =>
      setTimeout(() => {
        value.value = initial;
        draw(initial);
      }),
    { signal },
  );
  return {
    clear() {
      if (value.value) say("");
    },
  };
});
