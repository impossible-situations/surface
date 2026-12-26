import { island } from "@surface/island";

const root = document.documentElement;
const kept = () => /(?:^|; )scheme=(light|dark)(?:;|$)/.exec(document.cookie)?.[1] ?? "";

island("scheme-pick", (host, _parts, signal) => {
  const show = () => {
    const scheme = kept();
    if (scheme) root.dataset.scheme = scheme;
    else delete root.dataset.scheme;
    for (const choice of host.querySelectorAll("input")) choice.checked = choice.value === scheme;
  };
  host.addEventListener(
    "change",
    (event) => {
      const { value } = event.target as HTMLInputElement;
      document.cookie = `scheme=${value}; Path=/; SameSite=Lax; Max-Age=${value ? 31536000 : 0}${location.protocol === "https:" ? "; Secure" : ""}`;
      show();
    },
    { signal },
  );
  addEventListener("pageshow", show, { signal });
  document.addEventListener("visibilitychange", show, { signal });
  show();
  return {};
});
