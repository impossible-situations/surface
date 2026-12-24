import json, os, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import PORTS, copied, launch, result

ROOT = Path(__file__).resolve().parent.parent
PORT = int(os.environ.get("LAYOUT_PORT", 4480 + PORTS + sum(map(ord, (sys.argv[1:] or ["workbench"])[0])) % 17))
B = f"http://127.0.0.1:{PORT}"
bad = []


def check(n, c, d=""):
    said, failed = result(n, c, d)
    print(said, flush=True)
    failed and bad.append(n)


def look(b, only="", site=""):
    q = b.new_page(viewport={"width": 1600, "height": 1000})
    t = time.time()
    at = site + "/dev/layout"
    q.goto(f"{B}{at}{only}")
    q.wait_for_selector("body[data-flaws]", timeout=30000)
    flaws = json.loads(q.evaluate("document.body.dataset.flaws"))
    said = q.inner_text("h1")
    print(f"  {said}, {time.time() - t:.1f} s")
    if "SHOT" in os.environ:
        q.screenshot(path=os.environ["SHOT"], full_page=True)
    q.close()
    return flaws


def project(name, at):
    env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")}
    s = subprocess.Popen(
        [ROOT / f"target/debug/{name}", "dev"],
        cwd=ROOT,
        env={**env, "PORT": str(PORT), "SURFACE_BUILD": str(at / "build")},
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    try:
        while "http" not in (l := s.stdout.readline()):
            if not l:
                sys.exit("dev did not start")
        with sync_playwright() as p:
            b = launch(p)
            flaws = [f for x in (["/home", "/kit"] if name == "site" else [""]) for f in look(b, site=x)]
            check(
                f"every page of {name} holds at every width, with each menu and dialog open",
                not flaws,
                "\n" + "\n".join(f"  {f['page']} at {f['width']}: {f['what']} is {f['rule']}. {f['why']}" for f in flaws),
            )
            b.close()
    finally:
        s.terminate()
        s.wait()


def main(at):
    copied(at / "source")
    env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")}
    s = subprocess.Popen(
        [ROOT / "target/debug/workbench", "dev"],
        cwd=ROOT,
        env={**env, "PORT": str(PORT), "SURFACE_SOURCE": str(at / "source/tests/apps/workbench"), "SURFACE_BUILD": str(at / "build")},
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    try:
        while "http" not in (l := s.stdout.readline()):
            if not l:
                sys.exit("dev did not start")
        with sync_playwright() as p:
            b = launch(p)
            flaws = look(b)
            check(
                "every page holds at every width, with each menu and dialog open",
                not flaws,
                "\n" + "\n".join(f"  {f['page']} at {f['width']}: {f['what']} is {f['rule']}. {f['why']}" for f in flaws),
            )
            css = at / "source/tests/apps/workbench/app/pages/services/services.css"
            css.write_text(css.read_text().replace(".table {", ".table {\n  min-inline-size: var(--size-sheet);", 1))
            s.stdout.readline()
            time.sleep(0.3)
            caught = {(f["page"], f["rule"]) for f in look(b, "?page=/services/identity")}
            check(
                "a table that pushes its row menus out of sight is caught", any(x[0] == "/services/identity" for x in caught), str(caught)
            )
            b.close()
    finally:
        s.terminate()
        s.wait()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as t:
        project(sys.argv[1], Path(t)) if len(sys.argv) > 1 else main(Path(t))
    print("failed: " + ", ".join(bad) if bad else "every layout check passes")
    sys.exit(bool(bad))
