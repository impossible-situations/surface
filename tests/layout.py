import json
import os
import sys
import time

from engine import browser
from harness import WORKBENCH, App, check, compiled, copied, finish, replace

SITES = {"site": ["/home", "/kit"]}


def flaws(app, at="/dev/layout"):
    page = app.page(viewport={"width": 1600, "height": 1000})
    since = time.time()
    page.goto(at)
    page.wait_for_selector("body[data-flaws]", timeout=30000)
    print(f"  {page.inner_text('h1')}, {time.time() - since:.1f} s")
    if "SHOT" in os.environ:
        page.screenshot(path=os.environ["SHOT"], full_page=True)
    found = json.loads(page.evaluate("document.body.dataset.flaws"))
    page.context.close()
    return found


def every_page(app, name):
    found = [f for site in SITES.get(name, [""]) for f in flaws(app, f"{site}/dev/layout")]
    check(
        f"every page of {name} holds at every width, with each menu and dialog open",
        not found,
        "\n" + "\n".join(f"  {f['page']} at {f['width']}: {f['what']} is {f['rule']}. {f['why']}" for f in found),
    )


def a_table_too_wide(app, source):
    replace(source / "app/pages/services/services.css", ".table {", ".table {\n  min-inline-size: var(--size-sheet);")
    app.server.heard("ready in", 2)
    found = {(f["page"], f["rule"]) for f in flaws(app, "/dev/layout?page=/services/identity")}
    check("a table that pushes its row menus out of sight is caught", any(page == "/services/identity" for page, _ in found), str(found))


def main(name, program):
    ours = name == WORKBENCH.name
    source = copied(program.at / "source") if ours else None
    with program.serve("dev", **({"SURFACE_SOURCE": str(source)} if ours else {})) as server, browser() as b:
        app = App(b, server)
        every_page(app, name)
        if ours:
            a_table_too_wide(app, source)


if __name__ == "__main__":
    name = (sys.argv[1:] or [WORKBENCH.name])[0]
    with compiled(name) as program:
        main(name, program)
    finish("every layout check passes")
