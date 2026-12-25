import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from engine import NAME, browser, faults, front, phone
from harness import App, built, check, finish

SEAT = "#seat-{} button"


def guest(app, **options):
    q = app.watched(**options)
    q.goto("/supper")
    q.wait_for_selector("#here >> text=(you)")
    return q, q.inner_text("main header strong")


def sat(q, n, name):
    q.wait_for_selector(f'#seat-{n} [role=img][aria-label^="{name}"]')


def together(app):
    a, ann = guest(app)
    b, ben = guest(app)
    a.wait_for_selector(f"#here >> text={ben}")
    check("each person sees who else is here", a.locator("#here li").count() == b.locator("#here li").count() == 2)

    a.route("**/supper/seats/7*", lambda r: (a.wait_for_timeout(500), r.continue_()))
    a.click(SEAT.format(7))
    a.wait_for_selector("#seat-7 [data-mine], #seat-7 [name=leave]", timeout=300)
    check("a seat is taken on the page before the server answers", b.locator(SEAT.format(7)).count() == 1)
    sat(b, 7, ann)
    b.wait_for_selector("#here >> text=At table 2")
    check("and then on everyone else's page", b.locator("#here").inner_text().count("35 seats free") == 1)

    a.click(SEAT.format(20))
    a.wait_for_selector("#seat-20 [name=leave]")
    sat(b, 20, ann)
    b.wait_for_selector("#seat-7 [aria-label^=Sit]")
    check("taking another seat gives the first one back", True)

    b.route("**/supper/live*", lambda r: r.abort())
    b.evaluate("document.querySelector('main').dataset.stream=''; document.dispatchEvent(new Event('surface:shown'))")
    a.click(SEAT.format(3))
    a.wait_for_selector("#seat-3 [name=leave]")
    b.wait_for_timeout(200)
    b.click(SEAT.format(3))
    b.wait_for_selector(f"text={ann} sat there first.")
    sat(b, 3, ann)
    check("the second of two people to press a seat is told who has it", True)
    b.context.close()
    a.wait_for_selector('#here li[data-away="true"]')
    check("someone who leaves is shown as away, and keeps their place for a while", ben in a.inner_text('#here li[data-away="true"]'))
    a.click("#seat-3 button")
    a.wait_for_selector("#seat-3 [aria-label^=Sit]")
    check("pressing your own seat leaves it", "36 seats free" in a.inner_text("#here"))
    a.context.close()


def pointing(app):
    a, ann = guest(app)
    b, _ = guest(app)
    asked = []
    a.on("request", lambda r: "/supper/at" in r.url and asked.append(r.post_data))
    table = a.locator('[data-table="0"]').bounding_box()
    a.mouse.move(table["x"] + 2, table["y"] + 2)
    a.wait_for_selector("plan-room:defined")
    started = time.monotonic()
    for i in range(60):
        a.mouse.move(table["x"] + table["width"] * i / 80, table["y"] + table["height"] / 2)
        a.wait_for_timeout(10)
    b.wait_for_selector("#over-0 [id^=at-]", state="attached")
    b.wait_for_function("()=>+document.querySelector('#over-0 [id^=at-]').getAttribute('x').slice(0, -1) >= 70")
    took = time.monotonic() - started
    check("a pointer is followed on the other page, and says whose it is", b.locator("#over-0 text").text_content() == ann)
    check("nobody is shown their own pointer", a.locator("[id^=at-]").count() == 0)
    check("moves are sent a few times a second, however many there are", 2 <= len(asked) <= took / 0.12 + 2, (len(asked), took))
    front(a)
    a.focus(SEAT.format(33))
    b.wait_for_selector("#over-5 [id^=at-]", state="attached")
    check("moving between seats with the keyboard shows too, at the table it is at", b.locator("[id^=at-]").count() == 1)
    a.close()
    b.wait_for_selector("[id^=at-]", state="detached")
    check("a pointer goes when its page does", True)
    b.context.close()


def crowd(app):
    for _ in range(30):
        app.ask("/supper").read()
    q = app.watched()
    q.goto("/supper")
    q.wait_for_selector("text=24 guests here")
    q.click(SEAT.format(1))
    q.wait_for_selector("text=The room is full")
    check("a full room is still open to watch, and holds no more than it should", q.locator("#seat-1 [aria-label^=Sit]").count() == 1)
    q.context.close()


def widths(app):
    broad, small = [], []
    q = app.watched(**phone(viewport={"width": 320, "height": 700}))
    for w in (320, 390, 820, 1280):
        q.set_viewport_size({"width": w, "height": 800})
        q.goto("/supper")
        over = q.evaluate("document.documentElement.scrollWidth-innerWidth")
        over > 0 and broad.append((w, over))
        small += q.evaluate(
            """() => {
              const all = [...document.querySelectorAll('[id^=seat-]')].map((s) => s.getBoundingClientRect());
              return all.filter((a, i) => all.some((b, j) => i < j && a.x < b.right && b.x < a.right && a.y < b.bottom && b.y < a.bottom)).length ? [innerWidth] : [];
            }"""
        )
    check("no page is wider than its screen", not broad, str(broad))
    check("no two seats overlap", not small, str(small))
    q.context.close()


def no_script(app):
    q = app.page(java_script_enabled=False)
    q.goto("/supper")
    with q.expect_navigation():
        q.click(SEAT.format(9))
    check("with no script a seat is taken by an ordinary form", q.locator("#seat-9 [name=leave]").count() == 1)
    q.context.close()


def programs(app):
    q = app.watched()
    q.goto("/supper")
    q.wait_for_selector("[id^=at-]", state="attached")
    check("the guests that are programs say so", q.locator("#here li:has-text('Program')").count() == 3)
    q.context.close()


if __name__ == "__main__":
    with built("seating") as program, browser() as b:
        for sections in ([together, pointing], [widths, *([] if NAME == "firefox" else [no_script])], [crowd]):
            with program.serve() as server:
                app = App(b, server)
                for section in sections:
                    section(app)
                errors = faults(app.errors, "422", "409", "ERR_FAILED", "NetworkError")
                check("no page error", not errors, errors[:3])
        del program.env["SURFACE_TEST"]
        with program.serve() as server:
            programs(App(b, server))
    finish("every seating check passes")
