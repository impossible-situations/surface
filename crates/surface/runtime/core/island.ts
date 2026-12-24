import { served } from "@surface/core";

type Parts = Record<string, any>;
type Acts = Record<string, (event: any) => void>;

export const island = (name: string, start: (host: HTMLElement, parts: Parts, signal: AbortSignal) => Acts | void) =>
  customElements.define(
    name,
    class extends HTMLElement {
      #life?: AbortController;
      connectedCallback() {
        if (!served.has(this)) served.set(this, this.cloneNode(true) as Element);
        const { signal } = (this.#life = new AbortController());
        const owns = (el: Element | null) => el?.closest("[data-island]") === this || el?.closest(name) === this;
        const parts = new Proxy(
          {},
          {
            get: (_, part) => {
              for (const el of this.querySelectorAll(`[data-part="${String(part)}"]`)) if (owns(el)) return el;
              return null;
            },
          },
        );
        const acts = start(this, parts, signal);
        if (!acts || !Object.keys(acts).length) return;
        for (const type of ["click", "input", "change", "keydown", "submit"])
          this.addEventListener(
            type,
            (event) => {
              if (!(event.target instanceof Element)) return;
              const hit = event.target.closest<HTMLElement>(`[data-on^="${type}:"]`);
              if (hit && owns(hit)) acts[hit.dataset.on!.slice(type.length + 1)]?.(event);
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
