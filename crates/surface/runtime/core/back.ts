const here = location.pathname + location.search;
addEventListener("popstate", () => location.pathname + location.search !== here && location.reload());
export {};
