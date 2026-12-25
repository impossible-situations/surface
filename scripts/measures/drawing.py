import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from harness import running
from pressure import Crowd

SPEEDS = (1, 4)
HAND = """() => {
    const main = document.querySelector(".page_body");
    main.innerHTML = '<table class="table_table"><tbody></tbody></table>';
    const body = main.querySelector("tbody");
    const row = document.createElement("template");
    row.innerHTML =
        '<tr class="row_root"><td class="row_cell"><input type="checkbox"></td><td class="row_cell"></td><td class="row_main"></td>' +
        '<td class="row_cell"><button class="button_root" data-kind="icon">x</button></td></tr>';
    let n = 0;
    const add = (many) => {
        const all = document.createDocumentFragment();
        for (let i = 0; i < many; i++) {
            const one = row.content.firstChild.cloneNode(true);
            one.children[1].textContent = ++n;
            one.children[2].textContent = "row " + n;
            all.append(one);
        }
        body.append(all);
    };
    add(1000);
    window.hand = {
        "Replace all": () => { body.textContent = ""; add(1000); },
        "Change every tenth": () => { for (let i = 0; i < body.children.length; i += 10) body.children[i].children[2].firstChild.data += " !"; },
        "Swap two": () => { const a = body.children[1], b = body.children[998], c = b.nextSibling; body.insertBefore(b, a); body.insertBefore(a, c); },
        "Remove one": () => body.children[5].remove(),
        "Add 1,000": () => add(1000),
    };
}"""
CHANGE = """async ([name, how]) => {
    const painted = () => new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
    const press = () =>
        name === "Remove one"
            ? document.querySelectorAll("[aria-label^=Remove]")[5].click()
            : [...document.querySelectorAll("main button")].find((b) => b.textContent === name).click();
    if (how !== "patched" || name === "Remove one") {
        const from = performance.now();
        how === "by hand" ? hand[name]() : press();
        await painted();
        return [performance.now() - from, 0];
    }
    performance.clearResourceTimings();
    const shown = new Promise((r) => document.addEventListener("shown", r, { once: true }));
    press();
    await shown;
    await painted();
    const answer = performance.getEntriesByType("resource").findLast((e) => e.name.includes("/table"));
    return [performance.now() - answer.responseEnd, answer.encodedBodySize];
}"""
TICK = """async () => {
    performance.clearResourceTimings();
    const shown = new Promise((r) => document.addEventListener("shown", r, { once: true }));
    document.querySelector("#job input[type=checkbox]").click();
    await shown;
    await new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
    const now = performance.now();
    const e = performance.getEntriesByType("resource").findLast((e) => e.name.includes("/draft"));
    return [now - e.responseEnd, e.encodedBodySize, e.decodedBodySize, e.responseStart - e.requestStart];
}"""
PRESS = """async ([button, first]) => {
    const from = performance.now();
    document.querySelector(button).click();
    while (document.querySelectorAll("[data-builds] li")[1].textContent.includes("identity") !== first)
        await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    return performance.now() - from;
}"""
RESTYLED = """() => new Promise((r) => {
    const from = performance.now();
    document.documentElement.style.fontSize = "17px";
    document.body.offsetHeight;
    requestAnimationFrame(() => setTimeout(() => r(performance.now() - from)));
})"""
FRAMES = """() => new Promise((r) => {
    let n = 0, worst = 0, was = performance.now();
    const end = was + 2500;
    const next = (t) => {
        n++;
        worst = Math.max(worst, t - was);
        was = t;
        t < end ? requestAnimationFrame(next) : r([n / 2.5, worst]);
    };
    requestAnimationFrame(next);
})"""
NETWORKS = {
    "this computer": (0, -1, 1),
    "good wifi, 20 ms": (20, 4e6, 4),
    "4G, 50 ms": (50, 1.5e6, 4),
    "4G, 100 ms": (100, 1e6, 4),
    "3G, 300 ms": (300, 2e5, 4),
}


def medians(rows):
    return [statistics.median(column) for column in zip(*rows, strict=True)]


def tools(page, slow=1):
    cdp = page.context.new_cdp_session(page)
    cdp.send("Performance.enable")
    cdp.send("Network.enable")
    cdp.send("Emulation.setCPUThrottlingRate", {"rate": slow})
    return cdp


def figures(cdp):
    return {x["name"]: x["value"] for x in cdp.send("Performance.getMetrics")["metrics"]}


def rows():
    changes = ("Change every tenth", "Swap two", "Remove one", "Replace all", "Add 1,000")
    ways = {
        "by hand": "/table?rows=1",
        "drawn in the browser": "/sheet?rows=1000",
        "patched by row": "/table?rows=1000",
        "patched whole": "/table?rows=1000&whole=1",
    }
    with running("pressure", release=True) as app:
        for slow in SPEEDS:
            page = app.page(bypass_csp=True)
            page.set_default_timeout(60000)
            tools(page, slow)
            print(f"1,000 rows, ms from the answer or the press to painted, {slow}x slower")
            print(" " * 20 + "".join(f"{way:>22}" for way in ways))
            for change in changes:
                line = f"{change:20}"
                for way, path in ways.items():
                    took = []
                    for _ in range(3 if slow > 1 else 5):
                        page.goto(path)
                        if way == "by hand":
                            page.evaluate(HAND)
                        if way.startswith("patched"):
                            page.hover("main form >> nth=0")
                        page.wait_for_timeout(150)
                        took.append(page.evaluate(CHANGE, [change, way.split()[0] if way.startswith("patched") else way]))
                    ms, size = medians(took)
                    line += f"{ms:>14.1f}{f'{size / 1000:.1f} kB' if size else '':>8}"
                print(line, flush=True)
            page.context.close()


def feeds():
    with running("pressure", release=True) as app:
        crowd = Crowd(app.browser, app.server)
        for slow in SPEEDS:
            for path, rates in (("/desk", (100, 400)), ("/board", (60, 200))):
                page = crowd.person()
                cdp = tools(page)
                got = []
                cdp.on("Network.dataReceived", lambda e, got=got: got.append(e["encodedDataLength"]))
                page.goto(path)
                page.wait_for_timeout(400)
                cdp.send("Emulation.setCPUThrottlingRate", {"rate": slow})
                for rate in rates:
                    crowd.chaos(others=rate)
                    page.wait_for_timeout(400)
                    got.clear()
                    before = figures(cdp)
                    frames, longest = page.evaluate(FRAMES)
                    after = figures(cdp)
                    size = sum(got)
                    crowd.chaos()
                    busy = (after["TaskDuration"] - before["TaskDuration"]) / (after["Timestamp"] - before["Timestamp"])
                    print(
                        f"{path:7} {rate:4} changes a second, {slow}x slower: {frames:.0f} frames a second, longest {longest:.0f} ms, "
                        f"processor {100 * busy:.0f}% busy, {size / 2500:.1f} kB a second",
                        flush=True,
                    )
                page.context.close()


def memory():
    with running("pressure", release=True, args=["--enable-precise-memory-info"]) as app:
        crowd = Crowd(app.browser, app.server)
        page = crowd.person()
        cdp = tools(page)
        page.goto("/desk")
        page.wait_for_timeout(500)

        def held():
            cdp.send("HeapProfiler.collectGarbage")
            return page.evaluate("performance.memory.usedJSHeapSize") / 1e6, cdp.send("Memory.getDOMCounters")["nodes"]

        before = held()
        crowd.chaos(others=500)
        page.wait_for_timeout(10000)
        crowd.chaos()
        page.wait_for_timeout(300)
        after = held()
        print(f"the desk, after ten seconds at 500 changes a second: {before[0]:.1f} to {after[0]:.1f} MB, {before[1]} to {after[1]} nodes")


def lists():
    with running("pressure", release=True) as app:
        for shown in (100, 1000, 2000):
            for way, css in (("as built", ""), ("all drawn", ".entry_root{content-visibility:visible!important}")):
                took = []
                for _ in range(3):
                    page = app.page(bypass_csp=True)
                    cdp = tools(page, 4)
                    page.goto(f"/ledger?shown={shown}", wait_until="commit")
                    page.add_style_tag(content=css) if css else None
                    page.wait_for_load_state()
                    page.wait_for_timeout(300)
                    m = figures(cdp)
                    took.append((1000 * m["LayoutDuration"], 1000 * m["RecalcStyleDuration"], m["Nodes"], page.evaluate(RESTYLED)))
                    page.context.close()
                layout, styles, nodes, again = medians(took)
                print(
                    f"{shown:5} rows, {way:9}, 4x slower: layout {layout:4.0f} ms, styles {styles:4.0f} ms, "
                    f"{nodes:6.0f} nodes, {again:4.0f} ms to lay it out again",
                    flush=True,
                )


def answers():
    with running("workshop", release=True) as app:
        for slow in SPEEDS:
            for way in ("whole", "short"):
                page = app.page()
                page.goto("/jobs/j1?panel=alerts")
                page.wait_for_timeout(500)
                if way == "whole":
                    page.route(
                        "**/draft?*",
                        lambda r: r.continue_(headers={k: v for k, v in r.request.headers.items() if k != "surface-holds"}),
                    )
                tools(page, slow)
                took = []
                for _ in range(13):
                    took.append(page.evaluate(TICK))
                    page.wait_for_timeout(120)
                painted, sent, unpacked, waited = medians(took[1:])
                print(
                    f"an answer to one tick on a long form, {way}, {slow}x slower: {sent / 1000:.1f} kB sent, {unpacked / 1000:.1f} kB unpacked, "
                    f"{painted:.0f} ms from arrival to painted, {waited:.1f} ms waiting for the server",
                    flush=True,
                )
                page.context.close()


def presses():
    with running("workbench", release=True) as app:
        print(f"{'ms from a press to painted':>26}{'browser':>10}{'server':>10}")
        for network, (trip, rate, slow) in NETWORKS.items():
            line = f"{network:>26}"
            for path in ("/ship/live", "/ship"):
                page = app.page(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True, bypass_csp=True)
                page.goto(path)
                page.wait_for_timeout(500)
                tools(page, slow).send(
                    "Network.emulateNetworkConditions",
                    {"offline": False, "latency": trip, "downloadThroughput": rate, "uploadThroughput": rate},
                )
                took = []
                for i in range(14):
                    took.append(page.evaluate(PRESS, [f'button[aria-label="Move identity {"up" if i % 2 else "down"}"]', i % 2 == 0]))
                    page.wait_for_timeout(30)
                line += f"{statistics.median(took):>10.0f}"
                page.context.close()
            print(line, flush=True)


PARTS = {"rows": rows, "feeds": feeds, "memory": memory, "lists": lists, "answers": answers, "presses": presses}

if __name__ == "__main__":
    for name in sys.argv[1:] or PARTS:
        print(f"\n{name}")
        PARTS[name]()
