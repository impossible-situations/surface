import { chord, composing } from "@surface/keys";

const plain = (words: string) => words.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export const typeahead = () => {
  let typed = "";
  let last = 0;
  return (event: KeyboardEvent, items: HTMLElement[], at: number) => {
    if (event.key.length > 1 || chord(event) || composing(event)) return;
    const waiting = event.timeStamp - last < 600 && typed !== "";
    if (event.key === " " && !waiting) return;
    typed = (waiting ? typed : "") + plain(event.key);
    last = event.timeStamp;
    const words = items.map((item) => plain(item.textContent!.trim()));
    const repeats = [...typed].every((letter) => letter === typed[0]) && !(typed[1] && words.some((name) => name.startsWith(typed)));
    const want = repeats ? typed[0]! : typed;
    const from = repeats ? at + 1 : Math.max(at, 0);
    const hit = items.findIndex((_, i) => words[(from + i) % items.length]!.startsWith(want));
    return items[hit < 0 ? at : (from + hit) % items.length];
  };
};
