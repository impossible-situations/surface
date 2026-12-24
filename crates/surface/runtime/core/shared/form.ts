export const formParams = (data: FormData) =>
  new URLSearchParams([...data].flatMap(([k, v]) => (typeof v === "string" ? [[k, v]] : [])));

export const formKey = (data: FormData) =>
  new URLSearchParams([...data].map(([k, v]) => [k, typeof v === "string" ? v : `${v.name} ${v.size} ${v.lastModified}`])).toString();
