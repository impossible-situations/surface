const size = (bytes: number) => (bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} kB` : `${(bytes / 1e6).toFixed(1).replace(/\.0$/, "")} MB`);

export const fits = (form: HTMLFormElement) => {
  for (const field of form.querySelectorAll<HTMLInputElement>('input[type="file"][data-most]')) {
    const most = Number(field.dataset.most);
    const large = [...field.files!].find((file) => file.size > most);
    field.setCustomValidity(large ? `${large.name} is ${size(large.size)}. The most a file can be is ${size(most)}.` : "");
    field.addEventListener("change", () => field.setCustomValidity(""), { once: true });
  }
  return form.reportValidity();
};

export const post = (form: HTMLFormElement) => (to: URL, { body, headers, signal }: RequestInit) =>
  new Promise<Response>((done, fail) => {
    const bars = [...form.querySelectorAll<HTMLProgressElement>("progress[data-sent]")];
    const ask = new XMLHttpRequest();
    ask.open("POST", to);
    for (const [name, value] of Object.entries((headers ?? {}) as Record<string, string>)) ask.setRequestHeader(name, value);
    const cancel = () => ask.abort();
    signal?.addEventListener("abort", cancel, { once: true });
    ask.upload.onprogress = ({ loaded, total }) => {
      for (const bar of bars) loaded < total ? (bar.value = loaded / total) : bar.removeAttribute("value");
    };
    ask.onload = () => {
      const heads: [string, string][] = [];
      for (const line of ask.getAllResponseHeaders().split("\r\n")) {
        const at = line.indexOf(":");
        if (at > 0) heads.push([line.slice(0, at).trim(), line.slice(at + 1).trim()]);
      }
      const empty = ask.status === 204 || ask.status === 205 || ask.status === 304;
      done(new Response(empty ? null : ask.responseText, { status: ask.status, headers: heads }));
    };
    ask.onerror = ask.onabort = () => fail(TypeError("the upload was cut off"));
    ask.onloadend = () => {
      signal?.removeEventListener("abort", cancel);
      bars.forEach((bar) => (bar.value = 0));
    };
    ask.send(body as FormData);
  });
