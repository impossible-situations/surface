import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from engine import browser
from harness import ROOT, App, built

SENT = """(own) => {
    const sent = { page: performance.getEntriesByType("navigation")[0].encodedBodySize, styles: 0, scripts: 0, fonts: 0 };
    const kinds = { css: "styles", js: "scripts", woff2: "fonts" };
    for (const e of performance.getEntriesByType("resource")) {
        const file = new URL(e.name).pathname.split("/").pop();
        const kind = kinds[file.split(".").pop()];
        if (kind && !own.includes(file)) sent[kind] += e.encodedBodySize;
    }
    return sent;
}"""


def scripts(app, build):
    sizes = {}
    for file in build.rglob("assets/*.js"):
        parts = file.name.split(".")
        name = ".".join([*parts[:-2], parts[-1]]) if len(parts) > 2 else file.name
        sizes[name] = max(sizes.get(name, 0), len(app.ask(f"/assets/{file.name}", accept_encoding="br").read()))
    return dict(sorted(sizes.items()))


def pages(app):
    for file in (ROOT / "apps/site/tour").glob("*.json"):
        tour = json.loads(file.read_text())
        page = app.page()
        page.goto(tour["href"], wait_until="load")
        page.wait_for_timeout(1500)
        own = (page.get_attribute("site-dock", "data-own") or "").split(" ")
        yield {"site": tour["site"], "path": tour["href"], **page.evaluate(SENT, own)}
        page.context.close()


if __name__ == "__main__":
    with built("site", release=True) as program, program.serve() as server, browser() as b:
        app = App(b, server)
        sent = sorted(pages(app), key=lambda p: p["page"] + p["styles"] + p["scripts"] + p["fonts"])
        files = scripts(app, program.at / "build")
    (ROOT / "apps/site/measures.json").write_text(json.dumps({"pages": sent, "files": files}, indent=1) + "\n")
    for p in sent:
        print(f"{p['site']:10} {p['page']:>7} html {p['styles']:>6} css {p['scripts']:>6} js {p['fonts']:>6} fonts")
