import os, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import Error, sync_playwright
from engine import PORTS, copied, launch, result

ROOT = Path(__file__).resolve().parent.parent
PORT = int(os.environ.get("DEV_PORT", 4470 + PORTS))
B = f"http://127.0.0.1:{PORT}"
bad = []


def check(n, c, d=""):
    said, failed = result(n, c, d)
    print(said, flush=True)
    failed and bad.append(n)


def until(q, what):
    end = time.time() + 6
    while True:
        try:
            if q.evaluate(what):
                return
        except Error as e:
            if "context was destroyed" not in str(e):
                raise
        if time.time() > end:
            sys.exit(f"never came: {what}")
        time.sleep(0.015)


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

        def edit(file, a, b):
            p = at / "source" / file
            t = p.read_text()
            assert a in t, (file, a)
            p.write_text(t.replace(a, b, 1))
            return time.time()

        with sync_playwright() as p:
            b = launch(p)
            q = b.new_page()
            q.set_default_timeout(6000)
            q.goto(f"{B}/client")
            q.wait_for_timeout(500)
            q.evaluate("window.__doc=1")
            q.fill("input[name=name]", "half typed")
            t = edit("crates/surface-kit/kit/theme/tokens.css", "--radius: 0.5rem", "--radius: 0.7rem")
            until(q, "getComputedStyle(document.documentElement).getPropertyValue('--radius').includes('.7rem')")
            check(
                "a style change reaches the open page and keeps what was typed",
                q.evaluate("window.__doc") == 1 and q.input_value("input[name=name]") == "half typed",
            )
            print(f"  style {1e3 * (time.time() - t):.0f} ms")
            t = edit("tests/apps/workbench/app/pages/client/client.view.html", "People see this when they sign in.", "{nothing}")
            until(q, "document.body.innerText.includes('nothing')")
            check("a mistake shows on the page with its file and line", "client.view.html:" in q.inner_text("body"))
            print(f"  mistake {1e3 * (time.time() - t):.0f} ms")
            t = edit("tests/apps/workbench/app/pages/client/client.view.html", "{nothing}", "Shown at sign in.")
            until(q, "document.querySelector('main')?.innerText.includes('Shown at sign in.')")
            check("the fix clears it", "client.view.html:" not in q.inner_text("body"))
            print(f"  markup {1e3 * (time.time() - t):.0f} ms")
            b.close()
        check("and leaves the last build alone", (at / "build/dev/release.json").exists() and not (at / "build/release.json").exists())
    finally:
        s.terminate()
        s.wait()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as t:
        main(Path(t))
    print("failed: " + ", ".join(bad) if bad else "every dev check passes")
    sys.exit(bool(bad))
