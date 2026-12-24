import { openers, served } from "@surface/core";
import { isOpen } from "@surface/overlay";
import { apply, request, fetched } from "@surface/patch";

const blank = new WeakMap<Element, string>();
const holds = new WeakMap<Element, unknown>();

type Asked = { answer: Promise<string>; html?: string; ended?: string };
const ask = (url: string): Asked => {
  const known = fetched.get(url);
  if (known) return known;
  const asked: Asked = {
    answer: request(url).then(async (r) => {
      if (r.status === 401) asked.ended = await r.text();
      if (!r.ok) throw Error(`${url} answered ${r.status}`);
      return (asked.html = await r.text());
    }),
  };
  asked.answer.catch(() => fetched.delete(url));
  fetched.set(url, asked);
  return asked;
};

export const mount = (control: HTMLElement) => {
  const into = document.getElementById(control.getAttribute("popovertarget") ?? control.getAttribute("commandfor") ?? "")!;
  if (!blank.has(into)) {
    const empty = (served.get(into) ?? into).cloneNode(true) as Element;
    empty.removeAttribute("open");
    blank.set(into, `<template data-region="${into.id}">${empty.outerHTML}</template>`);
  }
  const fill = async () => {
    const url = control.dataset.from!;
    const whole = into.hasAttribute("data-filled");
    if (whole && holds.get(into) === fetched.get(url)) return;
    const asked = ask(url);
    const { html, answer } = asked;
    holds.set(into, asked);
    if (html) return show(html);
    if (whole) apply(blank.get(into)!);
    try {
      const late = await answer;
      if (holds.get(into) === asked) show(late);
    } catch (error) {
      holds.delete(into);
      asked.ended ? apply(asked.ended) : setTimeout(reportError, 500, error);
    }
  };
  const show = (html: string) => {
    apply(html);
    if (html.includes(`data-region="${into.id}"`)) into.dataset.filled = "";
  };
  const soon = () => void ask(control.dataset.from!);
  for (const type of ["pointerenter", "pointerdown", "keyup"]) control.addEventListener(type, soon);
  for (const type of ["click", "want"]) control.addEventListener(type, () => void fill());
  if (openers.get(into) === control && isOpen(into)) void fill();
  else if (control.matches(":hover")) soon();
};
