import re
import sys
from pathlib import Path
from urllib.parse import urlencode

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from engine import NAME, browser, faults, phone, write
from harness import App, built, check, finish

SOLD_OUT = "canal.ink.table"


def bag(q):
    return q.locator("#bag")


def add(q, many=1):
    if many != 1:
        q.fill('[name="many"]', str(many))
    q.click("text=Add to bag")
    q.wait_for_selector("#bag-drawer[open] #bag [data-key]")


def close(q):
    q.keyboard.press("Escape")
    q.wait_for_selector("dialog[open]", state="detached")


def shop(app):
    q = app.watched()
    asked = []
    q.on("request", lambda r: asked.append(r.url))
    q.goto("/shop")
    q.click("text=Canal lamp")
    q.wait_for_url("**/shop/canal")
    q.wait_for_selector("text=Sign in")
    page = app.ask("/shop/canal")
    check(
        "a product page is one that anyone may keep, with no cookie and nothing personal",
        "set-cookie" not in page.headers and "public" in page.headers["cache-control"] and b"Sign in" not in page.read(),
        str(page.headers),
    )
    q.click("nav[aria-label=Finish] >> text=Moss")
    q.wait_for_url("**finish=moss**")
    q.wait_for_selector("text=Only a few left")
    q.click("nav[aria-label=Size] >> text=Floor")
    q.wait_for_url("**size=floor**")
    q.wait_for_selector("text=Sold out")
    check(
        "each finish and size has its own address, price and stock",
        q.locator("button:has-text('Sold out')").is_disabled() and "236" in q.inner_text("#main"),
    )
    q.go_back()
    q.wait_for_selector("text=Only a few left")
    add(q)
    before = next(c["value"] for c in q.context.cookies() if c["name"] == "session")
    q.wait_for_selector("#yours >> text=1")
    close(q)
    add(q, 5)
    q.wait_for_selector("#bag >> text=There are 2 of that canal lamp left")
    check("more than there are is refused, and the bag holds what there is", bag(q).locator("input[inputmode]").input_value() == "2")
    q.click("text=Place the order")
    q.wait_for_selector("#account-drawer[open] >> text=Sign in to place your order")
    q.click("#account >> text=Bronte Hollis")
    q.wait_for_selector("#bag-drawer[open] >> text=Trade prices save you")
    q.wait_for_selector("#account-drawer:not([open])", state="attached")
    kept = next(c for c in q.context.cookies() if c["name"] == "session")
    check("signing in keeps the bag and changes the session's id", kept["value"] != before and bag(q).locator("[data-key]").count() == 1)
    old = app.ask("/shop/yours?_format=patch", cookie=f"session={before}").read()
    check("the id from before signing in opens nothing", b"Sign out" not in old and b"Bag, empty" in old)
    check("the page behind shows the trade price", "Your price" in q.inner_text("#your-price") and "125.80" in q.inner_text("#your-price"))
    q.click("text=Place the order")
    q.wait_for_selector("text=Order 1001 is placed")
    q.wait_for_selector("dialog[open]", state="detached")
    check("placing an order empties the bag and closes it", "There is nothing in your bag" in q.locator("#bag").text_content())
    q.click("#yours >> text=Bronte Hollis")
    q.wait_for_selector("#account >> text=Order 1001")
    q.click("text=Sign out")
    q.wait_for_selector("#yours >> text=Sign in")
    check(
        "signing out forgets the person, the prices and the cookie",
        "Your price" not in q.inner_text("#your-price") and not q.context.cookies(),
    )
    gone = app.ask("/shop/yours?_format=patch", cookie=f"session={kept['value']}").read()
    check("the id from before signing out opens nothing", b"Sign out" not in gone)
    check("no address holds a session", not [a for a in asked if before in a or kept["value"] in a])


def changing_mind(app):
    q = app.watched()
    q.goto("/shop/account")
    q.click("#account-here >> text=Bronte Hollis")
    q.wait_for_selector("#yours >> text=Bronte Hollis")
    q.goto("/shop/stair")
    q.wait_for_selector("#your-price >> text=Your price")
    table = q.inner_text("#your-price")
    held = []
    q.route("**/shop/bag?_format=patch", held.append)
    q.click("text=Add to bag")
    q.click("nav[aria-label=Size] >> text=Floor")
    q.wait_for_function("was=>{const now=document.querySelector('#your-price').innerText;return now&&now!==was}", arg=table)
    floor = q.inner_text("#your-price")
    held[0].continue_()
    q.wait_for_selector("#yours >> text=1")
    q.wait_for_timeout(200)
    check("an answer about one size leaves the price of the next alone", q.inner_text("#your-price") == floor, q.inner_text("#your-price"))


def lines(app):
    q = app.watched()
    q.goto("/shop/stair")
    add(q)
    close(q)
    q.goto("/shop/reading?finish=moss&size=table")
    add(q, 2)
    row = q.locator('#bag [data-key="reading.moss.table"]')
    one = q.inner_text("#bag footer strong")
    write(row.locator("input[inputmode]"), "3")
    q.keyboard.press("Tab")
    q.wait_for_function("was=>document.querySelector('#bag footer strong').innerText!==was", arg=one)
    check("a new count changes the total with no button pressed", q.inner_text("#yours").strip().endswith("4"), q.inner_text("#yours"))
    q.click("[aria-label^='Remove Stair lamp']")
    q.wait_for_selector('#bag [data-key="stair.brass.table"]', state="detached")
    check("a line is removed and the others stay", row.count() == 1)


def posts(app):
    def post(path, more=None, **headers):
        return app.ask(path, urlencode(more or {}).encode(), follow=False, **headers)

    r = post("/shop/bag", {"item": SOLD_OUT, "many": 1})
    cookie = r.headers["set-cookie"].split(";")[0]
    bag = app.ask("/shop/bag", cookie=cookie).read()
    check("what is sold out does not go in the bag, whatever the form says", r.status == 303 and b"nothing in your bag" in bag, r.status)
    check("an item that does not exist is refused", post("/shop/bag", {"item": "canal.gold.table"}).status == 400)
    check("a post from another site is refused", post("/shop/session", {"person": "bronte"}, sec_fetch_site="cross-site").status == 403)
    twice = [post("/shop/bag?_format=patch", {"item": "stair.brass.table"}, cookie=cookie, idempotency_key="k1").read() for _ in range(2)]
    check("the same press sent twice adds one", b"Bag, 1 lamp" in twice[1], twice[1][:400])
    post("/shop/bag", {"item": "reading.moss.table"}, cookie=cookie, idempotency_key="k2")
    late = post("/shop/bag?_format=patch", {"item": "stair.brass.table"}, cookie=cookie, idempotency_key="k1").read()
    check("nor does it add another when something else was added in between", b"Bag, 2 lamps" in late, late[:400])
    made = post("/shop/session", {"person": "darcy"}).headers["set-cookie"]
    check(
        "over http the cookie is kept from scripts and other sites",
        "HttpOnly" in made and "SameSite=Lax" in made and "Path=/" in made,
        made,
    )


def secure(program):
    with program.serve(PUBLIC_HOST="lamps.test") as server:
        r = App(None, server).ask("/shop/session", b"person=bronte", follow=False, host="lamps.test")
        made = r.headers["set-cookie"] or ""
        check(
            "over https the cookie is Secure, HttpOnly, Lax and held to this host",
            re.fullmatch(r"__Host-session=[0-9a-f]{32}; Path=/; HttpOnly; SameSite=Lax; Secure", made),
            f"{r.status} {made}",
        )


def no_script(app):
    q = app.page(java_script_enabled=False)
    q.goto("/shop/canal")
    q.click("text=Add to bag")
    q.wait_for_url("**/shop/bag")
    q.click("text=Place the order")
    q.wait_for_url("**/shop/account?then=bag")
    q.click("text=Narelle Marsh")
    q.wait_for_url("**/shop/bag")
    q.click("text=Place the order")
    q.wait_for_url("**/shop/account")
    check("with no script a lamp is still chosen, signed for and ordered", "Order 10" in q.inner_text("main"))


def widths(app):
    broad = []
    q = app.watched(**phone(viewport={"width": 320, "height": 700}))
    for w in (320, 390, 820, 1280):
        q.set_viewport_size({"width": w, "height": 800})
        for a in ("/shop", "/shop/canal", "/shop/bag", "/shop/account", "/shop/none"):
            q.goto(a)
            q.wait_for_selector("#yours >> text=Bag")
            over = q.evaluate("document.documentElement.scrollWidth-innerWidth")
            over > 0 and broad.append((w, a, over))
    check("no page is wider than its screen", not broad, str(broad))


if __name__ == "__main__":
    with built("storefront") as program:
        with program.serve() as server, browser() as b:
            app = App(b, server)
            shop(app)
            changing_mind(app)
            lines(app)
            posts(app)
            if NAME != "firefox":
                no_script(app)
            widths(app)
            errors = faults(app.errors, "404")
            check("no page error", not errors, errors[:3])
        secure(program)
    finish("every storefront check passes")
