export const held = (button: HTMLElement, signal: AbortSignal) => {
  let timer = 0;
  let times = 0;
  let touch = false;
  const again = () => {
    if (button.matches(":disabled")) return;
    times++;
    button.click();
    timer = setTimeout(again, 60);
  };
  const stop = () => {
    clearTimeout(timer);
    touch = false;
  };
  button.addEventListener(
    "pointerdown",
    (event) => {
      if (event.button) return;
      stop();
      touch = event.pointerType === "touch";
      times = 0;
      timer = setTimeout(again, 400);
    },
    { signal },
  );
  for (const type of ["pointerup", "pointerleave", "pointercancel"]) button.addEventListener(type, stop, { signal });
  button.addEventListener("contextmenu", (event) => touch && event.preventDefault(), { signal });
  button.addEventListener(
    "click",
    (event) => {
      if (event.isTrusted && event.detail && times) {
        event.stopImmediatePropagation();
        event.preventDefault();
        times = 0;
      }
    },
    { signal, capture: true },
  );
  signal.addEventListener("abort", stop);
};
