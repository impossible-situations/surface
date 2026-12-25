import type { Sheet } from "./sheet.types.ts";

let next = 100_000;
const made = (n: number) => Array.from({ length: n }, () => ({ id: `${++next}`, label: `row ${next}` }));

export const fill = (sheet: Sheet) => (sheet.lines = made(1000));
export const more = (sheet: Sheet) => sheet.lines.push(...made(1000));
export const clear = (sheet: Sheet) => (sheet.lines = []);
export const tenth = (sheet: Sheet) => sheet.lines.forEach((line, i) => i % 10 || (line.label += " !"));
export const swap = ({ lines }: Sheet) => {
  if (lines.length > 998) [lines[1], lines[998]] = [lines[998]!, lines[1]!];
};
