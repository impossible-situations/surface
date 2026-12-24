import { apply, request } from "@surface/patch";

export const ask = async (url: string, signal?: AbortSignal) => {
  const answer = await request(url, { signal: signal ?? null });
  const html = await answer.text();
  if (signal?.aborted) return;
  if (answer.ok || answer.status === 401) apply(html);
  if (!answer.ok) throw Error(`${url} answered ${answer.status}`);
};
