import { openers, scan, served, target } from "@surface/core";
import { isOpen } from "@surface/overlay";
import { apply, fetched, fetchPatch, type Fetched } from "@surface/patch";

const blank = new WeakMap<Element, Element>();
const showing = new WeakMap<Element, unknown>();

const reset = (into: Element, empty: Element) => {
  const copy = empty.cloneNode(true) as Element;
  const was = served.get(into);
  for (const { name, value } of copy.attributes) if (into.getAttribute(name) !== value) into.setAttribute(name, value);
  for (const { name } of [...(was ?? into).attributes])
    if (!copy.hasAttribute(name) && !(name === "open" || name === "data-own" || name === "data-state")) into.removeAttribute(name);
  into.replaceChildren(...copy.childNodes);
  if (was) {
    into.removeAttribute("data-filled");
    served.set(into, empty.cloneNode(true) as Element);
  }
  scan();
  into.dispatchEvent(new Event("surface:filled"));
};

const ask = (url: string) => {
  const known = fetched.get(url);
  if (known) return known;
  const asked: Fetched = {
    answer: fetchPatch(url).then((got) => {
      if (!got) throw Error("outdated");
      if (got.status === 401) asked.ended = got.html;
      if (!got.ok) throw Error(`${url} answered ${got.status}`);
      return (asked.html = got.html);
    }),
  };
  asked.answer.catch(() => fetched.delete(url));
  fetched.set(url, asked);
  return asked;
};

export const mount = (control: HTMLElement) => {
  const into = target(control);
  if (!into) return;
  if (!blank.has(into)) {
    const empty = (served.get(into) ?? into).cloneNode(true) as Element;
    empty.removeAttribute("open");
    blank.set(into, empty);
  }
  const fill = async () => {
    const url = control.dataset.from!;
    const whole = into.hasAttribute("data-filled");
    if (whole && showing.get(into) === fetched.get(url)) return;
    const asked = ask(url);
    const { html, answer } = asked;
    showing.set(into, asked);
    if (html) return show(html);
    if (whole) reset(into, blank.get(into)!);
    try {
      const late = await answer;
      if (showing.get(into) === asked) show(late);
    } catch (error) {
      showing.delete(into);
      asked.ended ? apply(asked.ended) : setTimeout(reportError, 500, error);
    }
  };
  const show = (html: string) => {
    apply(html);
    if (html.includes(`data-region="${into.id}"`)) into.dataset.filled = "";
  };
  const soon = () => void ask(control.dataset.from!);
  for (const type of ["pointerenter", "pointerdown", "keyup"]) control.addEventListener(type, soon);
  for (const type of ["click", "surface:want"]) control.addEventListener(type, () => void fill());
  if (openers.get(into) === control && isOpen(into)) void fill();
  else if (control.matches(":hover")) soon();
};
