from pathlib import Path

from engine import NAME, faults
from harness import check, finish, running

PDF = b"%PDF-1.4\n"
FILES = "input[type=file]"
SEND = "aside button[type=submit]"
SEEN = """() => {
    window.seen = [];
    const bar = document.querySelector("[data-sent]");
    const look = () => {
        if (getComputedStyle(bar).visibility === "visible") seen.push(bar.value);
        requestAnimationFrame(look);
    };
    look();
}"""
FORGED = """async () => {
    const body = new URLSearchParams({ "approval.signature": 'M1 1"><script>' });
    const said = await (await fetch("/jobs/j2/draft?_format=patch", { method: "POST", body })).text();
    return said.includes("could not be read") && !said.includes("<script>");
}"""


def pdf(name, size, holds=PDF):
    return {"name": name, "mimeType": "application/pdf", "buffer": holds + b"x" * (size - len(holds))}


def send(page, *files):
    page.set_input_files(FILES, files)
    page.click(SEND)


def names(page):
    return page.locator("aside li a").all_inner_texts()


def listed(page, many):
    page.wait_for_function("many=>document.querySelectorAll('aside li').length===many", arg=many)


def files(app):
    page = app.watched()
    posts = []
    page.on("request", lambda r: r.method == "POST" and posts.append(r))
    page.goto("/jobs/j1?panel=files")
    page.wait_for_timeout(300)
    send(page, pdf('Scan "one".pdf', 300_000), pdf("Überweisung.pdf", 2_000))
    listed(page, 4)
    check("two files are attached, by the names they had", names(page)[:2] == ["Überweisung.pdf", 'Scan "one".pdf'], names(page))
    other = app.page()
    other.goto("/jobs/j1?panel=files")
    with other.expect_download() as got:
        other.click("aside li a >> nth=1")
    check("what comes back is what was sent", Path(got.value.path()).read_bytes() == pdf("", 300_000)["buffer"])
    send(page, pdf("page.pdf", 0, b"<script>alert(1)</script>"))
    page.wait_for_selector("aside [role=alert]")
    said = page.inner_text("aside.panel_root")
    check("a file is judged by what it holds, not its name", "page.pdf is not a PDF or a photo." in said and len(names(page)) == 4, said)
    before = len(posts)
    send(page, pdf("huge.pdf", 6_000_000))
    page.wait_for_timeout(300)
    words = page.eval_on_selector(FILES, "x=>x.validationMessage")
    check("a file that is too large is refused before it is sent", len(posts) == before and "huge.pdf" in words, words)
    page.eval_on_selector(FILES, "x=>delete x.dataset.most")
    send(page, pdf("huge.pdf", 12_000_000))
    page.wait_for_selector("aside.panel_root >> text=too large")
    check("a server that refuses part of the way through is still heard", len(names(page)) == 4)
    if NAME == "chrome":
        slow_and_lost(page)


def slow_and_lost(page):
    net = page.context.new_cdp_session(page)

    def network(up=-1, offline=False):
        net.send("Network.emulateNetworkConditions", {"offline": offline, "latency": 0, "downloadThroughput": -1, "uploadThroughput": up})

    network(up=2_000_000)
    page.evaluate(SEEN)
    send(page, pdf("slow.pdf", 3_000_000))
    listed(page, 5)
    seen = page.evaluate("seen")
    check("progress shows how much has gone", any(0 < v < 1 for v in seen) and seen[:-1] == sorted(seen[:-1]), seen[::20])
    network(offline=True)
    send(page, pdf("lost.pdf", 2_000))
    page.wait_for_selector("text=did not go through")
    kept = page.eval_on_selector(FILES, "x=>x.files.length")
    network()
    page.click(SEND)
    listed(page, 6)
    check("an upload that is cut off keeps its files, and can be sent again", kept == 1)


def signature(app):
    page = app.watched()
    page.goto("/jobs/j1?panel=files")
    pad = page.locator("ui-signature svg")
    pad.scroll_into_view_if_needed()
    pad.hover()
    page.wait_for_timeout(200)
    at = pad.bounding_box()

    def ink():
        return page.get_attribute("ui-signature [data-part=ink]", "d") or ""

    def draw(first, *rest):
        page.mouse.move(at["x"] + first[0], at["y"] + first[1])
        page.mouse.down()
        for x, y in rest:
            page.mouse.move(at["x"] + x, at["y"] + y, steps=8)
        page.mouse.up()

    draw((40, 60), (120, 100), (200, 40))
    page.wait_for_function("()=>document.querySelector('ui-signature svg').getAttribute('aria-label').includes(', signed')")
    one = ink()
    draw((210, 40), (250, 90))
    page.wait_for_timeout(400)
    two = ink()
    check(
        "a signature is drawn, and a second stroke adds to it",
        one.startswith("M") and len(one) < 600 and two.startswith(one) and two.count("M") == 2,
        two,
    )
    page.reload()
    page.wait_for_timeout(300)
    check("it is there when the page is loaded again", ink() == two)
    page.locator("ui-signature").hover()
    page.wait_for_timeout(200)
    page.click("ui-signature button")
    page.wait_for_timeout(400)
    check("it can be cleared", ink() == "" and "not signed" in page.get_attribute("ui-signature svg", "aria-label"))
    check("nothing drawn can be anything but a line", page.evaluate(FORGED))


def no_script(app):
    page = app.page(java_script_enabled=False)
    page.goto("/jobs/j3?panel=files")
    page.set_input_files(FILES, pdf("plain.pdf", 2_000))
    with page.expect_navigation():
        page.click(SEND)
    check("files are attached with no script", names(page)[0] == "plain.pdf", names(page))


if __name__ == "__main__":
    with running("workshop") as app:
        files(app)
        signature(app)
        if NAME != "firefox":
            no_script(app)
        errors = faults(app.errors, "ERR_INTERNET_DISCONNECTED", "ERR_CONNECTION", "422", "413", "cut off")
        check("no page error", not errors, errors[:3])
    finish("every upload holds")
