export const ask = async (url: string, signal?: AbortSignal) => {
  const { apply, fetchPatch } = await import("@surface/patch");
  const got = await fetchPatch(url, { signal: signal ?? null });
  if (!got) return;
  if (got.ok || got.status === 401) apply(got.html);
  if (!got.ok) throw Error(`${url} answered ${got.status}`);
};
