import asyncio, re, statistics, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pressure import ROOT, Desk, start
from playwright.sync_api import sync_playwright

PORT = 4620
BUILT = ROOT / "target/release/pressure"


def med(x):
    return statistics.median(x)


HAND = """()=>{const main=document.querySelector('.page_body');main.innerHTML='<table class="table_table"><tbody></tbody></table>';const body=main.querySelector('tbody');const one=document.createElement('template');
one.innerHTML='<tr class="row_root"><td class="row_cell"><input type="checkbox"></td><td class="row_cell"></td><td class="row_main"></td><td class="row_cell"><button class="button_root" data-kind="icon">x</button></td></tr>';let n=0;
const add=k=>{const f=document.createDocumentFragment();for(let i=0;i<k;i++){const r=one.content.firstChild.cloneNode(true);r.children[1].textContent=++n;r.children[2].textContent='row '+n;f.append(r)}body.append(f)};add(1000);
window.hand={'Replace all':()=>{body.textContent='';add(1000)},'Change every tenth':()=>{for(let i=0;i<body.children.length;i+=10)body.children[i].children[2].firstChild.data+=' !'},'Swap two':()=>{const a=body.children[1],b=body.children[998],c=b.nextSibling;body.insertBefore(b,a);body.insertBefore(a,c)},'Remove one':()=>body.children[5].remove(),'Add 1,000':()=>add(1000)}}"""
PAINTED = "new Promise(r=>requestAnimationFrame(()=>setTimeout(r)))"
RUN = """async ([name,how])=>{const at=[...document.querySelectorAll('main button')];const go=how==='hand'?hand[name]:name==='Remove one'?()=>document.querySelectorAll('[aria-label^=Remove]')[5].click():()=>at.find(b=>b.textContent===name).click();
let from=performance.now();if(how==='server'&&name!=='Remove one'){performance.clearResourceTimings();const shown=new Promise(r=>document.addEventListener('shown',()=>r(),{once:true}));go();await shown;await PAINTED;const e=performance.getEntriesByType('resource').findLast(e=>e.name.includes('/table'));from=e?.responseEnd??NaN;return [performance.now()-from,e?.encodedBodySize]}
go();await PAINTED;return [performance.now()-from,0]}""".replace("PAINTED", PAINTED)


def table(d, slow):
    q = d.person(bypass_csp=True)
    cdp = q.context.new_cdp_session(q)
    cdp.send("Emulation.setCPUThrottlingRate", {"rate": slow})
    q.set_default_timeout(60000)
    out = {}
    for how, path in (
        ("by hand", "/table?rows=1"),
        ("drawn in the browser", "/sheet?rows=1000"),
        ("patched by row", "/table?rows=1000"),
        ("patched whole", "/table?rows=1000&whole=1"),
    ):
        for name in ("Change every tenth", "Swap two", "Remove one", "Replace all", "Add 1,000"):
            if how == "patched whole" and name == "Remove one":
                continue
            took = []
            for _ in range(3 if slow > 1 else 5):
                q.goto(d.B + path)
                how == "by hand" and q.evaluate(HAND)
                how.startswith("patched") and q.hover("main form >> nth=0")
                q.wait_for_timeout(150)
                took.append(q.evaluate(RUN, [name, {"by hand": "hand", "drawn in the browser": "here"}.get(how, "server")]))
            out.setdefault(name, {})[how] = (med([t[0] for t in took]), took[0][1])
    hows = ["by hand", "drawn in the browser", "patched by row", "patched whole"]
    print(f"\n1,000 rows, ms from answer or press to painted, {slow}x slower processor")
    print(f"{'':20}" + "".join(f"{h:>22}" for h in hows))
    for n, r in out.items():
        print(
            f"{n:20}"
            + "".join(
                f"{r[h][0]:>14.1f}{(str(round(r[h][1] / 1000, 1)) + ' kB') if r[h][1] else '':>8}" if h in r else f"{'-':>22}" for h in hows
            )
        )


def live(d, slow):
    for path, rates in (("/desk", (100, 400)), ("/board", (60, 200))):
        q = d.person()
        cdp = q.context.new_cdp_session(q)
        cdp.send("Performance.enable")
        cdp.send("Network.enable")
        got = [0]
        cdp.on("Network.dataReceived", lambda e: got.__setitem__(0, got[0] + e["encodedDataLength"]))
        q.goto(d.B + path)
        q.wait_for_timeout(400)
        cdp.send("Emulation.setCPUThrottlingRate", {"rate": slow})
        for rate in rates:
            d.chaos(others=rate)
            q.wait_for_timeout(400)

            def m():
                return {x["name"]: x["value"] for x in cdp.send("Performance.getMetrics")["metrics"]}

            a, b0 = m(), got[0]
            fps = q.evaluate(
                "()=>new Promise(r=>{let n=0,worst=0,was=performance.now(),end=was+2500;const f=t=>{n++;worst=Math.max(worst,t-was);was=t;t<end?requestAnimationFrame(f):r([n/2.5,worst])};requestAnimationFrame(f)})"
            )
            z, b1 = m(), got[0]
            d.chaos()
            print(
                f"{path:7} {rate:4} changes a second, {slow}x slower: {fps[0]:.0f} frames a second, longest {fps[1]:.0f} ms, processor {100 * (z['TaskDuration'] - a['TaskDuration']) / (z['Timestamp'] - a['Timestamp']):.0f}% busy, {(b1 - b0) / 2500:.1f} kB a second"
            )
        q.context.close()


def memory(d, slow):
    q = d.person()
    cdp = q.context.new_cdp_session(q)
    q.goto(d.B + "/desk")
    q.wait_for_timeout(500)

    def heap():
        return (
            cdp.send("HeapProfiler.collectGarbage"),
            q.evaluate("performance.memory.usedJSHeapSize") / 1e6,
            cdp.send("Memory.getDOMCounters")["nodes"],
        )[1:]

    a = heap()
    d.chaos(others=500)
    q.wait_for_timeout(10000)
    d.chaos()
    q.wait_for_timeout(300)
    b = heap()
    print(f"\nafter 40,000 price changes: memory {a[0]:.1f} to {b[0]:.1f} MB, nodes {a[1]} to {b[1]}")


async def watch(port, path, n, secs, others, d, enc):
    req = f"GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\ncookie: name=ada\r\naccept-encoding: {enc}\r\n\r\n".encode()
    size = [0]
    beats = [0]
    cons = []

    async def one():
        r, w = await asyncio.open_connection("127.0.0.1", port, limit=2**20)
        w.write(req)
        cons.append(w)
        while x := await r.read(65536):
            size[0] += len(x)
            beats[0] += 1

    tasks = []
    for i in range(0, n, 100):
        tasks += [asyncio.create_task(one()) for _ in range(min(100, n - i))]
        await asyncio.sleep(0.05)
    await asyncio.sleep(1)

    def used():
        return sum(
            float(x)
            for x in re.findall(r"(\d+):(\d+\.\d+)", subprocess.check_output(["ps", "-o", "time=", "-p", str(d.server.pid)], text=True))[
                0:1
            ]
            for x in (float(x[0]) * 60 + float(x[1]),)
        )

    await asyncio.to_thread(d.chaos, 0, 0, others)
    await asyncio.sleep(0.3)
    a, s, k, t = used(), size[0], beats[0], time.time()
    await asyncio.sleep(secs)
    b, e, k2, t2 = used(), size[0], beats[0], time.time()
    at = time.time()
    await asyncio.to_thread(d.truth)
    wait = (time.time() - at) * 1000
    await asyncio.to_thread(d.chaos)
    rss = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(d.server.pid)], text=True)) / 1000
    for w in cons:
        w.close()
    for x in tasks:
        x.cancel()
    print(
        f"{n:5} on {path.split('?')[0]:12} {others:3} changes a second, {'compressed' if enc else 'plain':10}: {100 * (b - a) / (t2 - t):4.0f}% of one core, {(e - s) / (t2 - t) / n / 1000:6.2f} kB a second each, {(k2 - k) / (t2 - t) / n:4.1f} deliveries a second each, {rss:.0f} MB, another request answered in {wait:.0f} ms",
        flush=True,
    )


def crowds(d, slow):
    print()
    for path, n, others in (("/board/live", 1000, 20), ("/desk/live", 1000, 20)):
        for enc in ("", "br, gzip"):
            d.server.terminate()
            d.server.wait()
            d.server = start(PORT, BUILT)
            ThreadPoolExecutor(1).submit(asyncio.run, watch(PORT, path + "?at=x", n, 3, others, d, enc)).result()


PARTS = {"table": table, "live": live, "memory": memory, "crowds": crowds}
if __name__ == "__main__":
    server = start(PORT, BUILT)
    with sync_playwright() as p:
        b = p.chromium.launch(channel="chrome", args=["--enable-precise-memory-info"])
        d = Desk(b, PORT)
        d.server = server
        try:
            for name in sys.argv[1:] or PARTS:
                for slow in (1, 4) if name in ("table", "live") else (1,):
                    PARTS[name](d, slow)
        finally:
            b.close()
            d.server.terminate()
