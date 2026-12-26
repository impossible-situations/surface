import { island } from "@surface/island";
import { along, chord } from "@surface/keys";

const DAY = 86_400_000;
const text = (day: number) => new Date(day * DAY).toISOString().slice(0, 10);
const read = (words: string) => {
  if (!/^\d{4}-\d\d-\d\d$/.test(words)) return;
  const ms = Date.parse(words);
  return Number.isFinite(ms) ? ms / DAY : undefined;
};
const month = (day: number, by: number) => {
  const at = new Date(day * DAY);
  const last = new Date(Date.UTC(at.getUTCFullYear(), at.getUTCMonth() + by + 1, 0)).getUTCDate();
  return Date.UTC(at.getUTCFullYear(), at.getUTCMonth() + by, Math.min(at.getUTCDate(), last)) / DAY;
};
const start = (day: number) => day - new Date(day * DAY).getUTCDate() + 1;
const FIRST: Record<string, number> = { sunday: 0, monday: 1, saturday: 6 };

island("ui-date-range", (host, parts, signal) => {
  const lang = document.documentElement.lang || undefined;
  const say = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(lang, { timeZone: "UTC", ...options });
  const [named, whole, short, long] = [
    say({ month: "long", year: "numeric" }),
    say({ dateStyle: "full" }),
    say({ weekday: "narrow" }),
    say({ weekday: "long" }),
  ];
  const field = (which: string) => document.getElementById(`${host.dataset.for}-${which}`) as HTMLInputElement;
  const ends = () => [read(field("start").value), read(field("end").value)] as const;
  const now = new Date();
  const today = () => read(host.dataset.today!) ?? Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / DAY;
  const week = (day: number) => (new Date(day * DAY).getUTCDay() - FIRST[host.dataset.week!]! + 7) % 7;
  const one = (name: string) => (parts[name] as HTMLTemplateElement).content.firstElementChild!.cloneNode(true) as HTMLElement;

  const { days, name: title } = parts;
  let at = ends()[0] ?? today();
  let half: number | undefined;
  let first = 0;
  const cells: HTMLElement[] = [];
  const rows = Array.from({ length: 6 }, () => {
    const row = document.createElement("tr");
    for (let n = 0; n < 7; n++) cells.push(one("day"));
    row.append(...cells.slice(-7));
    return row;
  });
  const headStart = start(at) - week(start(at));
  parts.week.replaceChildren(
    ...Array.from({ length: 7 }, (_, n) => {
      const head = one("weekday");
      head.textContent = short.format((headStart + n) * DAY);
      head.setAttribute("abbr", long.format((headStart + n) * DAY));
      return head;
    }),
  );
  days.replaceChildren(...rows);

  const mark = (over?: number) => {
    const [from, to] = half === undefined ? ends() : [Math.min(half, over ?? half), Math.max(half, over ?? half)];
    cells.forEach((cell, n) => {
      const day = first + n;
      cell.ariaSelected = String(day === from || day === to);
      cell.toggleAttribute("data-in", from !== undefined && to !== undefined && day >= from && day <= to);
    });
  };
  const draw = (over?: number) => {
    const monthStart = start(at);
    const current = today();
    first = monthStart - week(monthStart);
    const name = named.format(at * DAY);
    if (title.textContent !== name) title.textContent = name;
    cells.forEach((cell, n) => {
      const day = first + n;
      const date = new Date(day * DAY);
      const button = cell.firstElementChild as HTMLButtonElement;
      button.textContent = String(date.getUTCDate());
      button.ariaLabel = whole.format(date);
      button.value = date.toISOString().slice(0, 10);
      button.tabIndex = day === at ? 0 : -1;
      button.ariaCurrent = day === current ? "date" : null;
      cell.toggleAttribute("data-outside", day - date.getUTCDate() + 1 !== monthStart);
    });
    mark(over);
  };
  const buttonOf = (day: number) => cells[day - first]!.firstElementChild as HTMLButtonElement;
  const go = (day: number) => {
    const prev = at;
    at = day;
    if (start(at) === start(prev)) {
      buttonOf(prev).tabIndex = -1;
      buttonOf(at).tabIndex = 0;
      if (half !== undefined) mark(day);
    } else draw(half !== undefined ? day : undefined);
    buttonOf(at).focus();
  };
  const pick = (day: number) => {
    at = day;
    if (half === undefined) {
      half = day;
      return draw();
    }
    const [from, to] = [Math.min(half, day), Math.max(half, day)];
    half = undefined;
    field("start").value = text(from);
    field("end").value = text(to);
    known = ends().join();
    draw();
    for (const which of ["start", "end"])
      for (const type of ["input", "change"]) field(which).dispatchEvent(new Event(type, { bubbles: true }));
  };
  const hit = (event: Event) => read((event.target as Element).closest<HTMLButtonElement>("button[value]")?.value ?? "");
  const hear = (type: string, run: (event: any) => void, on: EventTarget = days) => on.addEventListener(type, run, { signal });

  hear("click", (event) => {
    const day = hit(event);
    if (day === undefined) return;
    pick(day);
    buttonOf(at).focus();
  });
  hear("pointerover", (event) => half !== undefined && mark(hit(event)));
  hear("pointerleave", () => half !== undefined && mark());
  hear("keydown", (event: KeyboardEvent) => {
    const day = hit(event);
    if (day === undefined || chord(event)) return;
    if (event.key === "Escape" && half !== undefined) {
      half = undefined;
      mark();
    } else {
      const across = along(host, event.key);
      const to = {
        ArrowLeft: day + across,
        ArrowRight: day + across,
        ArrowUp: day - 7,
        ArrowDown: day + 7,
        Home: day - week(day),
        End: day - week(day) + 6,
        PageUp: month(day, event.shiftKey ? -12 : -1),
        PageDown: month(day, event.shiftKey ? 12 : 1),
      }[event.key];
      if (to === undefined) return;
      go(to);
    }
    event.preventDefault();
    event.stopPropagation();
  });
  let known = ends().join();
  const follow = () => {
    if (half !== undefined || ends().join() === known) return;
    known = ends().join();
    at = ends()[0] ?? at;
    draw();
  };
  hear("surface:shown", follow, document);
  for (const which of ["start", "end"]) hear("change", follow, field(which));
  const form = field("start").form;
  if (form) hear("reset", () => setTimeout(() => ((half = undefined), follow())), form);
  draw();

  return {
    before() {
      at = month(at, -1);
      draw();
    },
    after() {
      at = month(at, 1);
      draw();
    },
  };
});
