export const doc = document;
export const touch = /* @__PURE__ */ (() => matchMedia("(hover: none)").matches)();
export const on = (types: string, fn: (event: any) => void, options?: boolean | AddEventListenerOptions) => {
  for (const type of types.split(" ")) doc.addEventListener(type, fn, options);
};
export const patch = () => import("@surface/patch");
