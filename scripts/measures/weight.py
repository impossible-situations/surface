import argparse
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from engine import browser
from harness import ROOT, App, built

SHOWN = ROOT / "apps/site/measures.json"
NEAR = 0.05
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


def runtime():
  made = subprocess.run(["cargo", "run", "-q", "-p", "xtask", "--", "sizes"], cwd=ROOT, capture_output=True, text=True, check=False)
  if made.returncode:
    sys.exit(made.stdout + made.stderr)
  sizes, inside = {}, False
  for line in made.stdout.splitlines():
    if not line.startswith("  "):
      inside = line.startswith("runtime ")
    elif inside:
      parts = line.split()
      if len(parts) == 3 and "." not in parts[0]:
        sizes[f"{parts[0]}.js"] = int(parts[1])
  return sizes


def scripts(app, build):
  sizes = {}
  for file in build.rglob("assets/*.js"):
    parts = file.name.split(".")
    name = ".".join([*parts[:-2], parts[-1]]) if len(parts) > 2 else file.name
    answer = app.ask(f"/assets/{file.name}", accept_encoding="br")
    if answer.status != 200:
      raise RuntimeError(f"/assets/{file.name} answered {answer.status}")
    sizes[name] = max(sizes.get(name, 0), len(answer.read()))
  for name, size in runtime().items():
    sizes.setdefault(name, size)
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


def figures(said):
  kinds = ("page", "styles", "scripts", "fonts")
  return {f"{p['site']} {kind}": p[kind] for p in said["pages"] for kind in kinds} | said["files"]


def both(was, now):
  was, now = figures(was), figures(now)
  return {name: (was.get(name, 0), now.get(name, 0)) for name in was | now}


if __name__ == "__main__":
  asked = argparse.ArgumentParser()
  asked.add_argument("--check", action="store_true", help="check that the measures page is up to date")
  asked = asked.parse_args()
  with built("site") as program, program.serve() as server, browser() as b:
    app = App(b, server)
    sent = sorted(pages(app), key=lambda p: p["page"] + p["styles"] + p["scripts"] + p["fonts"])
    files = scripts(app, program.at / "build")
  now = {"pages": sent, "files": files}
  if asked.check:
    stale = [name for name, (was, is_) in both(json.loads(SHOWN.read_text()), now).items() if abs(is_ - was) > max(NEAR * was, 40)]
    sys.exit(f"run {sys.argv[0]}, because the measures page is out of date for {', '.join(stale)}" if stale else 0)
  SHOWN.write_text(json.dumps(now, indent=1) + "\n")
  for p in sent:
    print(f"{p['site']:10} {p['page']:>7} html {p['styles']:>6} css {p['scripts']:>6} js {p['fonts']:>6} fonts")
