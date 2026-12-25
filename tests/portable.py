import json
import os
import re
import shutil
import subprocess
import time

from engine import browser, faults
from harness import ROOT, App, Server, check, finish, plain_env, told, tool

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


BROKEN = "\nfn broken( {"
WAITS = "waiting for a .rs file"
OWN_BOOK = "The Lamp Room"
DRAWN = [
    {"view": "book", "data": {"id": "9", "title": "<Rye>", "author": "A", "note": "", "read": False}},
    {"view": "book", "data": {"title": 3}},
]


class Corner:
    def __init__(self, at):
        self.at, self.app, self.framework = at, at / "corner", at / "framework"
        self.keep = ROOT / "target/portable"
        self.exe = self.keep / "debug/corner"
        self.view = self.app / "app/pages/shelf/shelf.view.html"
        self.bare = {"HOME": os.environ["HOME"], "PATH": "/usr/bin:/bin", "SURFACE_CLOSE_MS": "0"}
        self.with_esbuild = self.bare | {"ESBUILD": str(ROOT / "node_modules/.bin/esbuild"), "PATH": os.environ["PATH"]}

    def run(self, *args, env=None, given=None):
        return subprocess.run(
            [self.exe, *args], cwd=self.app, env=env or self.bare, input=given, capture_output=True, text=True, timeout=90, check=False
        )

    def serve(self):
        return Server([self.exe, "serve"], self.at / "serve.txt", self.bare, self.app)


def written(corner, cargo_surface):
    ignore = shutil.ignore_patterns("target", "tests", "build")
    shutil.copytree(ROOT / "crates", corner.framework / "crates", ignore=ignore)
    shutil.copytree(ROOT / "xtask", corner.framework / "xtask", ignore=ignore)
    (corner.framework / "apps").mkdir(parents=True)
    for file in ("Cargo.toml", "Cargo.lock"):
        shutil.copy(ROOT / file, corner.framework)

    def new(*more):
        return subprocess.run(
            [cargo_surface, "surface", "new", "corner", *more], cwd=corner.at, capture_output=True, text=True, check=False
        )

    said = new("--path", corner.framework)
    check("a new app is written", said.returncode == 0 and (corner.app / "Cargo.toml").exists(), told(said))
    again = new()
    check("and never over another", again.returncode != 0 and "there already" in again.stderr, told(again))
    shutil.copy(ROOT / "Cargo.lock", corner.app)
    at = time.time()
    env = plain_env(CARGO_TARGET_DIR=str(corner.keep))
    made = subprocess.run(["cargo", "build", "--offline", "-q"], cwd=corner.app, env=env, capture_output=True, text=True, check=False)
    check("it compiles", made.returncode == 0, made.stderr[-1500:])
    print(f"  {time.time() - at:.0f} s")
    return made.returncode == 0


def checked_and_built(corner):
    said = corner.run("check")
    check("its views hold", said.returncode == 0, told(said))
    good = corner.view.read_text()
    corner.view.write_text(good.replace("{book.author}", "{book.auther}"))
    said = corner.run("check")
    corner.view.write_text(good)
    check("a mistake is found there too", said.returncode != 0 and "did you mean `author`" in told(said), told(said))
    said = corner.run("build")
    check("it builds with only Rust", said.returncode == 0, told(said))


def used(corner):
    with corner.serve() as server, browser() as b:
        app = App(b, server)
        page = app.watched()
        page.goto("/")
        page.evaluate("window.__doc=1")
        page.fill("[name=title]", OWN_BOOK)
        page.fill("[name=author]", "Ida Example")
        page.click("text=Add")
        page.wait_for_selector(f'a:has-text("{OWN_BOOK}")')
        check(
            "a form changes the page without loading another",
            page.evaluate("window.__doc") == 1 and page.input_value("[name=title]") == "",
        )
        page.fill("[name=title]", OWN_BOOK.lower())
        page.fill("[name=author]", "Someone")
        page.click("text=Add")
        page.wait_for_selector("[role=alert]")
        check("a refusal keeps what was typed", page.input_value("[name=author]") == "Someone")
        page.click(f'a:has-text("{OWN_BOOK}")')
        page.wait_for_url("**/books/4")
        page.fill("textarea", "A house of tides")
        page.check("[name=read]")
        page.click("text=Save")
        page.wait_for_timeout(200)
        page.reload()
        check("and it is saved", page.input_value("textarea") == "A house of tides" and page.is_checked("[name=read]"))
        errors = faults(app.errors, "422", "favicon.ico")
        check("no page has an error", not errors, errors)
        sizes = page.evaluate(
            "performance.getEntriesByType('resource').filter(e=>/js|css/.test(e.name)).map(e=>[e.name.split('/').pop(),e.encodedBodySize])"
        )
        print("  sent:", ", ".join(f"{name.split('.')[0]} {size} B" for name, size in sizes))


def drawn_for_another_language(corner):
    given = "".join(json.dumps(x) + "\n" for x in DRAWN)
    out = [json.loads(line) for line in corner.run("draw", given=given).stdout.splitlines()]
    check(
        "another language can draw with it",
        len(out) == 2 and "&lt;Rye&gt;" in out[0].get("html", "") and "error" in out[1],
        str(out)[:600],
    )


def a_script_of_its_own(corner):
    taps = '<tap-count><button type="button" on-click="tap()">Taps <b data-part="sum">0</b></button></tap-count>'
    corner.view.write_text(corner.view.read_text().replace("<h1>", f"{taps}\n  <h1>"))
    script = corner.view.parent / "tap-count.ts"
    script.write_text(TAPS)
    said = corner.run("build")
    check("a script says that it needs esbuild", said.returncode != 0 and "esbuild is not installed" in said.stderr, told(said))
    said = corner.run("build", env=corner.with_esbuild)
    check("and builds once it has it", said.returncode == 0 and "tap-count.js" in said.stdout, told(said))
    script.write_text(TAPS.replace("@surface/keys", "@surface/kees"))
    said = corner.run("build", env=corner.with_esbuild)
    check("a wrong import is named", said.returncode != 0 and "there is no @surface/kees" in said.stderr, told(said))
    script.write_text(TAPS)
    said = subprocess.run([ROOT / "node_modules/.bin/tsc", "-p", corner.app], capture_output=True, text=True, check=False)
    check("an editor finds the types", said.returncode == 0, told(said))


def a_component_of_its_own(corner):
    said = corner.run("add", "dialog")
    check(
        "a component can be copied in and owned",
        said.returncode == 0 and (corner.app / "app/ui/dialog/dialog.view.html").exists() and corner.run("check").returncode == 0,
        told(said),
    )


def names_nothing(corner):
    kit = corner.framework / "crates/surface-kit"
    parts = {part for view in kit.rglob("*.view.html") for part in re.findall(r'<part name="([A-Z][\w.]*)"', view.read_text())}
    named = re.compile(rf'surface-kit|surface_kit|blocks/\w+|examples/\w+|"(?:{"|".join(map(re.escape, parts))})"')
    names = [
        f"{file.name}: {name}"
        for crate in ("surface", "surface-view")
        for folder in ("src", "runtime")
        for file in (corner.framework / "crates" / crate / folder).rglob("*")
        if file.suffix in (".rs", ".ts", ".json")
        for name in named.findall(file.read_text().split("#[cfg(test)]")[0])
    ]
    check("the framework names no app and no part of the kit", not names, names[:5])


def developed(corner, cargo_surface):
    env = plain_env(**corner.with_esbuild, CARGO_TARGET_DIR=str(corner.keep), CARGO_NET_OFFLINE="true", OPEN="0")
    code = corner.app / "src/main.rs"
    was = code.read_text()
    with Server([cargo_surface, "surface", "dev"], corner.at / "dev.txt", env, corner.app, group=0) as dev:

        def hears(name, *what):
            check(name, all(dev.heard(*each, within=90) for each in what), dev.said()[-900:])

        check("`cargo surface dev` serves it", True)
        code.write_text(was.replace("on the list already", "here already"))
        hears("it compiles again when Rust changes", ("compiling",), ("http://", 2))
        code.write_text(was + BROKEN)
        hears("it waits out code that does not compile", (WAITS,))
        code.write_text(was)
        hears("and goes on once it does", ("http://", 3))
        code.write_text(was + "\n")
        hears("a save compiles again", ("Finished", 4))
        code.write_text(was + BROKEN)
        hears("and waits when it is saved between compiling and starting", (WAITS, 2))


if __name__ == "__main__":
    with tool() as (cargo_surface, at):
        corner = Corner(at)
        if written(corner, cargo_surface):
            checked_and_built(corner)
            used(corner)
            drawn_for_another_language(corner)
            a_script_of_its_own(corner)
            a_component_of_its_own(corner)
            names_nothing(corner)
            developed(corner, cargo_surface)
    finish("the framework stands alone")
