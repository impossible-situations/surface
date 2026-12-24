import json, os, subprocess, sys, tempfile, urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from engine import PORTS, launch

PORT = 4861 + PORTS
B = f"http://127.0.0.1:{PORT}"
OUT = ROOT / "site/measures.json"
TOUR = ROOT / "site/tour"
COUNT = """own => { const all={page:performance.getEntriesByType('navigation')[0].encodedBodySize,styles:0,scripts:0,fonts:0};
 for (const e of performance.getEntriesByType('resource')) { const f=new URL(e.name).pathname.split('/').pop(); if (own.has?.(f)||own.includes(f)) continue;
  const k=f.endsWith('.css')?'styles':f.endsWith('.js')?'scripts':f.endsWith('.woff2')?'fonts':''; if(k) all[k]+=e.encodedBodySize } return all }"""


def main(at):
    exe = ROOT / "target/release/site"
    env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")} | {
        "PORT": str(PORT),
        "SURFACE_BUILD": str(at / "build"),
        "SURFACE_STORE": str(at / "store"),
    }
    subprocess.run([exe, "build"], env=env, check=True, capture_output=True)
    s = subprocess.Popen([exe, "serve"], env=env, stdout=subprocess.PIPE, text=True)
    s.stdout.readline()
    try:
        files = {}
        for f in sorted((at / "build").rglob("assets/*.js")):
            sent = len(urllib.request.urlopen(urllib.request.Request(f"{B}/assets/{f.name}", headers={"Accept-Encoding": "br"})).read())
            name = f.name.split(".")[0] + ".js"
            files[name] = max(sent, files.get(name, 0))
        with sync_playwright() as p:
            b = launch(p)
            pages = []
            order = [json.loads(f.read_text()) for f in sorted(TOUR.glob("*.json"))]
            for t in order:
                q = b.new_context(viewport={"width": 1280, "height": 800}).new_page()
                q.goto(B + t["href"], wait_until="load")
                q.wait_for_timeout(1500)
                own = (q.get_attribute("site-dock", "data-own") or "").split(" ")
                pages.append({"site": t["site"], "path": t["href"], **q.evaluate(COUNT, own)})
                q.context.close()
            b.close()
    finally:
        s.terminate()
    pages.sort(key=lambda p: p["page"] + p["styles"] + p["scripts"] + p["fonts"])
    OUT.write_text(json.dumps({"pages": pages, "files": dict(sorted(files.items()))}, indent=1) + "\n")
    for p in pages:
        print(f"{p['site']:10} {p['page']:>7} html {p['styles']:>6} css {p['scripts']:>6} js {p['fonts']:>6} fonts")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="surface-weigh-") as t:
        main(Path(t))
