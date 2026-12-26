import { doc } from "./shared/dom.ts";

const { timeZone } = Intl.DateTimeFormat().resolvedOptions();
if (timeZone && !` ${doc.cookie};`.includes(` surface-zone=${timeZone};`))
  doc.cookie = `surface-zone=${timeZone}; path=/; max-age=31536000; samesite=lax${location.protocol === "https:" ? "; secure" : ""}`;
