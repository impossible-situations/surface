import json, os, re, shutil, signal, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import PORTS, launch, result

ROOT = Path(__file__).resolve().parent.parent
PORT = 4891 + PORTS
B = f"http://127.0.0.1:{PORT}"
bad = []


def check(n, c, d=""):
    said, failed = result(n, c, d)
    print(said, flush=True)
    failed and bad.append(n)


TAPS = """import { island } from "@surface/island";
import { chord } from "@surface/keys";

void chord;
island("tap-count", (_host, parts) => {
  let taps = 0;
  return {
    tap() {
      parts.sum.textContent = String(++taps);
    },
  };
});
"""


def main(at):
    own, keep = at / "framework", ROOT / "target/portable"
    keep.mkdir(parents=True, exist_ok=True)
    shutil.copytree(ROOT / "crates", own / "crates", ignore=shutil.ignore_patterns("target", "tests", "build"))
    (own / "tests/apps").mkdir(parents=True)
    shutil.copy(ROOT / "Cargo.toml", own)
    shutil.copy(ROOT / "Cargo.lock", own)
    said = subprocess.run(
        [ROOT / "target/debug/cargo-surface", "surface", "new", "corner", "--path", own], cwd=at, capture_output=True, text=True
    )
    app = at / "corner"
    check("a new app is written", said.returncode == 0 and (app / "Cargo.toml").exists(), said.stdout + said.stderr)
    again = subprocess.run([ROOT / "target/debug/cargo-surface", "new", "corner"], cwd=at, capture_output=True, text=True)
    check("and never over another", again.returncode != 0 and "there already" in again.stderr, again.stderr)
    shutil.copy(ROOT / "Cargo.lock", app)
    t = time.time()
    made = subprocess.run(
        ["cargo", "build", "--offline", "-q"], cwd=app, env={**os.environ, "CARGO_TARGET_DIR": str(keep)}, capture_output=True, text=True
    )
    check("it compiles", made.returncode == 0, made.stderr[-1500:])
    print(f"  {time.time() - t:.0f} s")
    if made.returncode:
        return
    bare = {"HOME": os.environ["HOME"], "PATH": "/usr/bin:/bin", "PORT": str(PORT)}

    def run(*a, env=bare, **k):
        return subprocess.run([keep / "debug/corner", *a], cwd=app, capture_output=True, text=True, timeout=90, env=env, **k)

    said = run("check")
    check("its views hold", said.returncode == 0, said.stdout + said.stderr)
    view = app / "app/pages/shelf/shelf.view.html"
    good = view.read_text()
    view.write_text(good.replace("{book.author}", "{book.auther}"))
    said = run("check")
    view.write_text(good)
    check(
        "a mistake is found there too",
        said.returncode != 0 and "did you mean `author`" in said.stdout + said.stderr,
        said.stdout + said.stderr,
    )
    built = run("build")
    check("it builds with only Rust", built.returncode == 0, built.stdout + built.stderr)
    s = subprocess.Popen([keep / "debug/corner", "serve"], cwd=app, env=bare, stdout=subprocess.PIPE, text=True)
    s.stdout.readline()
    try:
        with sync_playwright() as p:
            b = launch(p)
            q = b.new_page()
            errs = []
            q.set_default_timeout(5000)
            q.on("pageerror", lambda e: errs.append(str(e)))
            q.goto(B)
            q.evaluate("window.__doc=1")
            q.fill("[name=title]", "Piranesi")
            q.fill("[name=author]", "Susanna Clarke")
            q.click("text=Add")
            q.wait_for_selector('a:has-text("Piranesi")')
            check(
                "a form changes the page without loading another", q.evaluate("window.__doc") == 1 and q.input_value("[name=title]") == ""
            )
            q.fill("[name=title]", "kindred")
            q.fill("[name=author]", "Someone")
            q.click("text=Add")
            q.wait_for_selector("[role=alert]")
            check("a refusal keeps what was typed", q.input_value("[name=author]") == "Someone")
            q.click('a:has-text("Piranesi")')
            q.wait_for_url("**/books/4")
            q.fill("textarea", "A house of tides")
            q.check("[name=read]")
            q.click("text=Save")
            q.wait_for_timeout(200)
            q.reload()
            check("and it is saved", q.input_value("textarea") == "A house of tides" and q.is_checked("[name=read]"))
            check("no page has an error", not errs, str(errs))
            sizes = q.evaluate(
                "performance.getEntriesByType('resource').filter(e=>/js|css/.test(e.name)).map(e=>[e.name.split('/').pop(),e.encodedBodySize])"
            )
            print("  sent:", ", ".join(f"{n.split('.')[0]} {z} B" for n, z in sizes))
            b.close()
    finally:
        s.terminate()
        s.wait()
    lines = (
        "\n".join(
            json.dumps(x)
            for x in (
                {"view": "book", "data": {"id": "9", "title": "<Rye>", "author": "A", "note": "", "read": False}},
                {"view": "book", "data": {"title": 3}},
            )
        )
        + "\n"
    )
    out = [json.loads(l) for l in run("draw", input=lines).stdout.splitlines()]
    check(
        "another language can draw with it", len(out) == 2 and "&lt;Rye&gt;" in out[0].get("html", "") and "error" in out[1], str(out)[:600]
    )
    view.write_text(
        good.replace("<h1>", '<tap-count><button type="button" on-click="tap()">Taps <b data-part="sum">0</b></button></tap-count>\n  <h1>')
    )
    (view.parent / "tap-count.ts").write_text(TAPS)
    said = run("build")
    check(
        "a script says that it needs esbuild", said.returncode != 0 and "esbuild is not installed" in said.stderr, said.stdout + said.stderr
    )
    env = {**bare, "ESBUILD": str(ROOT / "node_modules/.bin/esbuild"), "PATH": os.environ["PATH"]}
    said = run("build", env=env)
    check("and builds once it has it", said.returncode == 0 and "tap-count.js" in said.stdout, said.stdout + said.stderr)
    (view.parent / "tap-count.ts").write_text(TAPS.replace("@surface/keys", "@surface/kees"))
    said = run("build", env=env)
    check("a wrong import is named", said.returncode != 0 and "there is no @surface/kees" in said.stderr, said.stdout + said.stderr)
    (view.parent / "tap-count.ts").write_text(TAPS.replace('import { chord } from "@surface/keys";\n\nvoid chord;\n', ""))
    if (tsc := ROOT / "node_modules/.bin/tsc").exists():
        said = subprocess.run([tsc, "-p", app], capture_output=True, text=True)
        check("an editor finds the types", said.returncode == 0, said.stdout + said.stderr)
    said = run("add", "dialog")
    check(
        "a component can be copied in and owned",
        said.returncode == 0 and (app / "app/ui/dialog/dialog.view.html").exists() and run("check").returncode == 0,
        said.stdout + said.stderr,
    )
    names = [
        m
        for f in [*own.glob("crates/surface/**/*"), *own.glob("crates/surface-view/**/*")]
        if f.suffix in (".rs", ".ts", ".json")
        for m in re.findall(r"surface-kit|surface_kit|blocks/\w+|examples/\w+", f.read_text())
    ]
    check("the framework names no app and no part of the kit", not names, str(names[:5]))
    dev(at, app, own, keep, env)


BROKEN = "\nfn broken( {"
WAITS = "waiting for a .rs file"


def dev(at, app, own, keep, env):
    env = {**os.environ, **env, "CARGO_TARGET_DIR": str(keep), "CARGO_NET_OFFLINE": "true", "OPEN": "0"}
    env.pop("PUBLIC_HOST", None)
    log = open(at / "dev.txt", "w+")
    s = subprocess.Popen(
        [ROOT / "target/debug/cargo-surface", "surface", "dev"],
        cwd=app,
        env=env,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )

    def heard(what, times=1):
        end = time.time() + 90
        while time.time() < end:
            t = (at / "dev.txt").read_text()
            if t.count(what) >= times:
                return True
            if s.poll() is not None:
                return False
            time.sleep(0.002)
        return False

    try:
        check("`cargo surface dev` serves it", heard("http://"), (at / "dev.txt").read_text()[-900:])
        code = app / "src/main.rs"
        was = code.read_text()
        code.write_text(was.replace("on the list already", "here already"))
        check("it compiles again when Rust changes", heard("compiling") and heard("http://", 2), (at / "dev.txt").read_text()[-900:])
        code.write_text(was + BROKEN)
        check("it waits out code that does not compile", heard(WAITS), (at / "dev.txt").read_text()[-900:])
        code.write_text(was)
        check("and goes on once it does", heard("http://", 3), (at / "dev.txt").read_text()[-900:])
        code.write_text(was + "\n")
        heard("Finished", 4)
        code.write_text(was + BROKEN)
        check("and waits when it is saved between compiling and starting", heard(WAITS, 2), (at / "dev.txt").read_text()[-900:])
    finally:
        os.killpg(s.pid, signal.SIGTERM)
        s.wait()
        log.close()


if __name__ == "__main__":
    subprocess.run(["cargo", "build", "-q", "--offline", "-p", "cargo-surface"], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory(prefix="surface-portable-") as t:
        main(Path(t).resolve())
    print("failed: " + ", ".join(bad) if bad else "the framework stands alone")
    sys.exit(bool(bad))
