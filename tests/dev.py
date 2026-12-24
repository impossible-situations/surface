import time

from engine import browser
from harness import KIT, WORKBENCH, App, check, compiled, copied, finish, replace

CLIENT = WORKBENCH / "app/pages/client/client.view.html"


def shows(page, what):
    page.wait_for_function(what, polling=15)


def timed(kind, since):
    print(f"  {kind} {1000 * (time.time() - since):.0f} ms")


def main(program):
    source = program.at / "source"
    with program.serve("dev", SURFACE_SOURCE=str(copied(source))) as server, browser() as b:
        page = App(b, server).page()
        page.goto("/client")
        page.wait_for_timeout(500)
        page.evaluate("window.__doc=1")
        page.fill("input[name=name]", "half typed")

        at = time.time()
        replace(source / KIT / "theme/tokens.css", "--radius: 0.5rem", "--radius: 0.7rem")
        shows(page, "()=>getComputedStyle(document.documentElement).getPropertyValue('--radius').includes('.7rem')")
        timed("style", at)
        check(
            "a style change reaches the open page and keeps what was typed",
            page.evaluate("window.__doc") == 1 and page.input_value("input[name=name]") == "half typed",
        )

        at = time.time()
        replace(source / CLIENT, "People see this when they sign in.", "{nothing}")
        shows(page, "()=>document.body?.innerText.includes('nothing')")
        timed("mistake", at)
        check("a mistake shows on the page with its file and line", "client.view.html:" in page.inner_text("body"))

        at = time.time()
        replace(source / CLIENT, "{nothing}", "Shown at sign in.")
        shows(page, "()=>document.querySelector('main')?.innerText.includes('Shown at sign in.')")
        timed("markup", at)
        check("the fix clears it", "client.view.html:" not in page.inner_text("body"))
    kept = program.at / "build"
    check("and leaves the last build alone", (kept / "dev/release.json").exists() and not (kept / "release.json").exists())


if __name__ == "__main__":
    with compiled("workbench") as program:
        main(program)
    finish("every dev check passes")
