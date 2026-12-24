import { refresh } from "@surface/patch";

export const mount = (el: HTMLElement) => {
  const again = () => el.isConnected && !document.hidden && refresh();
  const beat = () => setTimeout(async () => (await again(), el.isConnected && beat()), +el.dataset.refresh! * 1000);
  beat();
  document.addEventListener("visibilitychange", again);
};
