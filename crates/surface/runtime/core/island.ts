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
        const owns = (el: Element) => el.closest(`[data-island],${name}`) === this;
        const parts = new Proxy<Record<PropertyKey, any>>(
          {},
          {
            get: (cache, part) =>
              this.contains(cache[part])
                ? cache[part]
                : (cache[part] = [...this.querySelectorAll(`[data-part="${String(part)}"]`)].find(owns) ?? null),
          },
        );
        const acts = start(this, parts, signal);
        if (!acts) return;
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
