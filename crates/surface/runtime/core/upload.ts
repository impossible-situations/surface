const size = (bytes: number) => (bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} kB` : `${(bytes / 1e6).toFixed(1).replace(/\.0$/, "")} MB`);

/** Says which file is larger than its field takes, before any of it is sent. */
export const fits = (form: HTMLFormElement) => {
  for (const field of form.querySelectorAll<HTMLInputElement>('input[type="file"][data-most]')) {
    const most = Number(field.dataset.most);
    const large = [...field.files!].find((file) => file.size > most);
    field.setCustomValidity(large ? `${large.name} is ${size(large.size)}. The most a file can be is ${size(most)}.` : "");
    field.addEventListener("change", () => field.setCustomValidity(""), { once: true });
  }
  return form.reportValidity();
};

/** Posts a form as `fetch` would, and shows how much has gone in any `<progress data-sent>` it holds, which `fetch` cannot tell. */
export const post = (form: HTMLFormElement) => (to: URL, { body, headers }: RequestInit) =>
  new Promise<Response>((done, fail) => {
    const bars = [...form.querySelectorAll<HTMLProgressElement>("progress[data-sent]")];
    const ask = new XMLHttpRequest();
    ask.open("POST", to);
    for (const [name, value] of Object.entries(headers as Record<string, string>)) ask.setRequestHeader(name, value);
    ask.upload.onprogress = ({ loaded, total }) => {
      for (const bar of bars) loaded < total ? (bar.value = loaded / total) : bar.removeAttribute("value");
    };
    ask.onload = () => {
      const heads = ask.getAllResponseHeaders().trim().split("\r\n").map((line) => line.split(/: (.*)/s, 2) as [string, string]);
      done(new Response(ask.responseText, { status: ask.status, headers: heads }));
    };
    ask.onerror = ask.onabort = () => fail(TypeError("the upload was cut off"));
    ask.onloadend = () => bars.forEach((bar) => (bar.value = 0));
    ask.send(body as FormData);
  });
