import { served } from "@surface/core";

type Parts = Record<string, any>;
type Acts = Record<string, (event: any) => void>;

export const island = (name: string, start: (host: HTMLElement, parts: Parts, signal: AbortSignal) => Acts) =>
  customElements.define(
    name,
    class extends HTMLElement {
      #life?: AbortController;
      connectedCallback() {
        if (!served.has(this)) served.set(this, this.cloneNode(true) as Element);
        const { signal } = (this.#life = new AbortController());
        const parts = new Proxy({}, { get: (_, part) => this.querySelector(`[data-part="${String(part)}"]`) });
        const acts = start(this, parts, signal);
        for (const type of ["click", "input", "change", "keydown", "submit"])
          this.addEventListener(
            type,
            (event) => {
              const on = (event.target as Element).closest<HTMLElement>(`[data-on^="${type}:"]`)?.dataset.on;
              if (on) acts[on.slice(type.length + 1)]?.(event);
            },
            { signal },
          );
      }
      connectedMoveCallback() {}
      disconnectedCallback() {
        this.#life?.abort();
      }
    },
  );
