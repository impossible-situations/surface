export type Limits = { min: number; max: number; step: number };

export const places = (n: number | string) => String(n).split(".")[1]?.length ?? 0;

/** The number that text says, written plainly. Nothing when it is not one, or could be two: `1,000` is one or a thousand where parts of one are allowed. */
export const read = (text: string, parts: number) => {
  const plain = text
    .normalize("NFKC")
    .trim()
    .replace(/[٠-٩۰-۹]/g, (digit) => String(digit.charCodeAt(0) & 15))
    .replace(/^[−–]/, "-");
  if (!plain) return "";
  const [, sign, whole, by, point, part] = /^(-?)([1-9]\d{0,2}(?:([ .,'’])(?:\d\d\3)*\d{3}(?:\3\d{3})*)|\d*)(?:([.,])(\d+))?$/.exec(plain) ?? [];
  if (whole === undefined || !(whole || part) || (by && by === point)) return;
  const pieces = by ? whole.split(by) : [whole];
  const either = parts && !point && pieces.length === 2 && /[.,]/.test(by!);
  if (either && parts < 3) return;
  const [front, back] = either ? pieces : [pieces.join(""), part];
  return `${sign}${front!.replace(/^0+(?=\d)/, "") || 0}${back ? `.${back}` : ""}`;
};

export const next = (now: string, by: number, { min, max, step }: Limits) => {
  const from = Number.isFinite(min) ? min : 0;
  // A sum of tenths is a hair off, and would count as one step more or less.
  const steps = (n: number) => +((n - from) / step).toFixed(6);
  const at = steps(Number(now));
  const to = now ? (by > 0 ? Math.floor(at) : Math.ceil(at)) + by : steps(0);
  const held = Math.max(Math.min(to, Math.floor(steps(max))), steps(min));
  if (now && (by > 0 ? held <= at : held >= at)) return;
  return (from + held * step).toFixed(Math.max(places(step), places(from)));
};
