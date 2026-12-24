export const held = (button: HTMLElement, signal: AbortSignal) => {
  let timer = 0;
  let times = 0;
  const again = () => {
    if (button.matches(":disabled")) return;
    times++;
    button.click();
    timer = setTimeout(again, 60) as unknown as number;
  };
  const stop = () => clearTimeout(timer);
  button.addEventListener("pointerdown", (event) => {
    if (event.button) return;
    stop();
    times = 0;
    timer = setTimeout(again, 400) as unknown as number;
  }, { signal });
  for (const type of ["pointerup", "pointerleave", "pointercancel"]) button.addEventListener(type, stop, { signal });
  button.addEventListener("contextmenu", (event) => event.preventDefault(), { signal });
  button.addEventListener("click", (event) => {
    // The click that ends a hold is one more than was asked for.
    if (event.isTrusted && event.detail && times) {
      event.stopImmediatePropagation();
      event.preventDefault();
      times = 0;
    }
  }, { signal, capture: true });
  signal.addEventListener("abort", stop);
};
