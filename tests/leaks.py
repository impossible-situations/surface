from itertools import pairwise

from engine import faults
from harness import check, finish, running

# A browser keeps 50 entries of history, and each of them takes memory until then.
WARM, WINDOWS, ROUNDS = 30, 5, 8
MOST = {"Nodes": 0.5, "JSEventListeners": 0.2, "JSHeapUsedSize": 4000}


def held(cdp):
    for _ in range(3):
        cdp.send("HeapProfiler.collectGarbage")
    return {m["name"]: m["value"] for m in cdp.send("Performance.getMetrics")["metrics"]}


def keeps_nothing(app, what, path, once):
    q = app.watched()
    q.goto(path)
    q.hover("h1")
    q.evaluate("window.kept=1")
    cdp = q.context.new_cdp_session(q)
    cdp.send("Performance.enable")
    for _ in range(WARM):
        once(q)
    seen = []
    for _ in range(WINDOWS):
        for _ in range(ROUNDS):
            once(q)
        seen.append(held(cdp))
    # A leak grows in every window. The engine's own caches fill in some and not in others.
    grown = {n: min((b[n] - a[n]) / ROUNDS for a, b in pairwise(seen)) for n in MOST}
    check(what, q.evaluate("window.kept") == 1 and all(grown[n] <= most for n, most in MOST.items()), grown)
    q.context.close()


def heading(q, words):
    # wait_for_selector returns a handle, and a handle keeps its element.
    q.locator("h1", has_text=words).wait_for()


def between_pages(q):
    q.click("nav >> text=Findings")
    heading(q, "Findings")
    q.click("nav >> text=Services")
    heading(q, "Services")


def live_views(q):
    q.click("main >> text=New ship")
    q.click("text=Try it drawn in the browser")
    q.click("[aria-label='Move gateway up']")
    q.click("[aria-label='Move gateway down']")
    q.click("nav >> text=Services")
    heading(q, "Services")


def menus(q):
    q.locator("[popovertarget=row-menu]").first.click()
    q.locator("#row-menu:popover-open [role=menuitem]").first.wait_for()
    q.keyboard.press("Escape")
    q.locator("#row-menu:popover-open").wait_for(state="detached")


def streams(q):
    q.click("#sidebar >> text=Table")
    q.wait_for_url("**/table*")
    q.click("#sidebar >> text=Thread")
    q.locator("[name=words]").wait_for()


def pointers(q, guest):
    for n in [*range(12), 0]:
        guest.post("/supper/at", form={"table": str(n % 6), "x": str(5 * n), "y": "50"}, headers={"sec-fetch-site": "same-origin"})
        q.locator(f'#over-{n % 6} [id^=at-][x="{5 * n}%"]').wait_for(state="attached")


if __name__ == "__main__":
    with running("workbench") as app:
        keeps_nothing(app, "moving between pages leaves nothing behind", "/services", between_pages)
        keeps_nothing(app, "nor does a live view", "/services", live_views)
        keeps_nothing(app, "nor a menu that is opened and closed", "/services", menus)
        check("no page error in the workbench", not faults(app.errors), app.errors[:4])
    with running("pressure") as app:
        keeps_nothing(app, "nor a page that follows a stream", "/thread", streams)
        check("no page error under pressure", not faults(app.errors), app.errors[:4])
    with running("seating") as app:
        guest = app.page().request
        guest.get("/supper")
        keeps_nothing(app, "nor someone else's pointer, however often it moves", "/supper", lambda q: pointers(q, guest))
        check("no page error at the supper", not faults(app.errors), app.errors[:4])
    finish("no page holds on to what it has finished with")
