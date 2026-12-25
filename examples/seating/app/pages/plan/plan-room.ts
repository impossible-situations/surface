import { island } from "@surface/island";

const REST = 120;

island("plan-room", (host, _, signal) => {
  let next: Record<string, string> | undefined;
  let busy = false;
  const send = async () => {
    if (busy || !next) return;
    busy = true;
    const body = new URLSearchParams(next);
    next = undefined;
    await Promise.allSettled([fetch(host.dataset.to!, { method: "POST", body }), new Promise((done) => setTimeout(done, REST))]);
    busy = false;
    if (!signal.aborted) void send();
  };
  const at = (target: Element, x: number, y: number) => {
    const table = target.closest<HTMLElement>("[data-table]");
    if (!table) return;
    const box = table.getBoundingClientRect();
    const part = (n: number) => `${Math.round(100 * Math.min(Math.max(n, 0), 1))}`;
    next = { table: table.dataset.table!, x: part((x - box.x) / box.width), y: part((y - box.y) / box.height) };
    void send();
  };
  host.addEventListener("pointermove", (event) => at(event.target as Element, event.clientX, event.clientY), { signal });
  host.addEventListener(
    "focusin",
    ({ target }) => {
      const box = (target as Element).getBoundingClientRect();
      at(target as Element, box.x + box.width / 2, box.y + box.height / 2);
    },
    { signal },
  );
  host.addEventListener(
    "pointerleave",
    () => {
      next = {};
      void send();
    },
    { signal },
  );
  host.addEventListener(
    "focusout",
    (e) => {
      if (!host.contains(e.relatedTarget as Node | null)) {
        next = {};
        void send();
      }
    },
    { signal },
  );
});
