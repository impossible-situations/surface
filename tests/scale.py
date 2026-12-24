import asyncio, os, re, shutil, socket, statistics, subprocess, sys, tempfile, threading, time, urllib.request
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from urllib.parse import urlencode
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
med = statistics.median


class Server:
    def __init__(s, name, port):
        s.at = tempfile.mkdtemp(prefix="surface-scale-")
        s.port = port
        s.B = f"http://127.0.0.1:{port}"
        exe = ROOT / f"target/release/{name}"
        env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")} | {
            "SURFACE_BUILD": s.at + "/build",
            "SURFACE_STORE": s.at + "/store",
            "PORT": str(port),
            "SURFACE_TEST": "1",
        }
        subprocess.run([exe, "build"], env=env, check=True, capture_output=True)
        s.p = subprocess.Popen([exe, "serve"], env=env, stdout=subprocess.PIPE, text=True)
        if not s.p.stdout.readline():
            sys.exit(f"port {port} is not free")

    def __enter__(s):
        return s

    def __exit__(s, *a):
        s.p.terminate()
        s.p.wait()
        shutil.rmtree(s.at, ignore_errors=True)

    def ps(s, what):
        return subprocess.check_output(["ps", "-o", what + "=", "-p", str(s.p.pid)], text=True).strip()

    def used(s):
        m, x = s.ps("time").split(":")[-2:]
        return int(m) * 60 + float(x)

    def rss(s):
        return int(s.ps("rss")) / 1000


def answers():
    print("\none changed answer on the workshop form, median of 12")
    with Server("workshop", 4641) as s, sync_playwright() as p:
        b = p.chromium.launch(channel="chrome")
        for slow in (1, 4):
            for how in ("whole", "short"):
                q = b.new_page()
                q.goto(f"{s.B}/jobs/j1?panel=alerts")
                q.wait_for_timeout(500)
                took = []
                if how == "whole":
                    q.route(
                        "**/draft?*", lambda r: r.continue_(headers={k: v for k, v in r.request.headers.items() if k != "surface-holds"})
                    )
                q.context.new_cdp_session(q).send("Emulation.setCPUThrottlingRate", {"rate": slow})
                for n in range(13):
                    took.append(
                        q.evaluate(
                            """async()=>{performance.clearResourceTimings();const box=document.querySelector('#job input[type=checkbox]');const shown=new Promise(r=>document.addEventListener('shown',r,{once:true}));box.click();await shown;await new Promise(r=>requestAnimationFrame(()=>setTimeout(r)));const now=performance.now(),e=performance.getEntriesByType('resource').findLast(e=>e.name.includes('/draft'));return [now-e.responseEnd,e.encodedBodySize,e.decodedBodySize,e.responseStart-e.requestStart]}"""
                        )
                    )
                    q.wait_for_timeout(120)
                t = [med(x) for x in zip(*took[1:])]
                print(
                    f"  {how}, {slow}x slower: {t[1] / 1000:.1f} kB sent ({t[2] / 1000:.1f} kB unpacked), {t[0]:.0f} ms from arrival to painted, {t[3]:.1f} ms waiting for the server",
                    flush=True,
                )
                q.close()
        b.close()


async def ask(port, path, enc, many, secs, more={}):
    req = f"GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\naccept-encoding: {enc}\r\n{''.join(f'{k}: {v}{chr(13)}{chr(10)}' for k, v in more.items())}\r\n".encode()
    took = []
    size = [0]
    end = time.time() + secs

    async def one():
        r, w = await asyncio.open_connection("127.0.0.1", port, limit=2**22)
        while time.time() < end:
            a = time.perf_counter()
            w.write(req)
            head = await r.readuntil(b"\r\n\r\n")
            assert head[9:10] == b"2", head[:60]
            if head[9:12] == b"204":
                n = 0
            elif m := re.search(rb"content-length: (\d+)", head):
                n = len(await r.readexactly(int(m[1])))
            else:
                n = 0
                while k := int(await r.readline(), 16):
                    n += len(await r.readexactly(k + 2)) - 2
                await r.readline()
            took.append(1000 * (time.perf_counter() - a))
            size[0] = n
        w.close()

    await asyncio.gather(*(one() for _ in range(many)))
    return took, size[0]


def asking(a):
    return asyncio.run(ask(*a))


def load(s, path, enc, secs=2, many=32, more={}):
    a = s.used()
    with ProcessPoolExecutor(4) as pool:
        got = list(pool.map(asking, [(s.port, path, enc, many // 4, secs, more)] * 4))
    used = s.used() - a
    took = sorted(t for g in got for t in g[0])
    n = len(took)
    print(
        f"  {path:26} {enc or 'plain':6} {n / secs:7.0f} a second, half within {med(took):5.1f} ms, 99% within {took[int(n * 0.99)]:5.1f} ms, {1000 * used / n:6.2f} ms of processor each, {got[0][1] / 1000:6.1f} kB",
        flush=True,
    )


def pages():
    print("\nwhole pages, 32 people asking as fast as they are answered")
    with Server("pressure", 4642) as s:
        for path in ("/shop/mug", "/board", "/ledger", "/ledger?shown=2000"):
            for enc in ("", "br"):
                load(s, path, enc)
        urllib.request.urlopen(s.B + "/table?rows=10000").read()
        for enc in ("", "br"):
            load(s, "/table", enc, many=4)
        print(f"  memory after it all: {s.rss():.0f} MB")
    with Server("workshop", 4643) as s:
        for enc in ("", "br"):
            load(s, "/jobs/j1", enc)


def lists():
    print("\na long list on a processor 4x slower")
    with Server("pressure", 4644) as s, sync_playwright() as p:
        b = p.chromium.launch(channel="chrome", args=["--enable-precise-memory-info"])
        for shown in (100, 1000, 2000):
            for how, css in (("as built", ""), ("all drawn", ".entry_root{content-visibility:visible!important}")):
                got = []
                for _ in range(3):
                    c = b.new_context(bypass_csp=True, viewport={"width": 1280, "height": 800})
                    q = c.new_page()
                    cdp = c.new_cdp_session(q)
                    cdp.send("Emulation.setCPUThrottlingRate", {"rate": 4})
                    cdp.send("Performance.enable")
                    if css:
                        q.add_init_script(
                            "addEventListener('DOMContentLoaded',()=>{const s=document.createElement('style');s.textContent='"
                            + css
                            + "';document.head.append(s)})"
                        )
                    q.goto(f"{s.B}/ledger?shown={shown}")
                    q.wait_for_timeout(300)
                    m = {x["name"]: x["value"] for x in cdp.send("Performance.getMetrics")["metrics"]}
                    turn = q.evaluate(
                        "()=>new Promise(r=>{const t=performance.now();document.documentElement.style.fontSize='17px';document.body.offsetHeight;requestAnimationFrame(()=>setTimeout(()=>r(performance.now()-t)))})"
                    )
                    got.append((1000 * m["LayoutDuration"], 1000 * m["RecalcStyleDuration"], m["Nodes"], turn))
                    c.close()
                t = [med(x) for x in zip(*got)]
                print(
                    f"  {shown:5} rows, {how:9}: layout {t[0]:4.0f} ms, styles {t[1]:4.0f} ms, {t[2]:6.0f} nodes, {t[3]:4.0f} ms to lay it out again",
                    flush=True,
                )
        b.close()


def body(size):
    return (
        b'--x\r\ncontent-disposition: form-data; name="files"; filename="a.pdf"\r\ncontent-type: application/pdf\r\n\r\n%PDF-1.4\n'
        + b"x" * size
        + b"\r\n--x--\r\n"
    )


def upload(s, size, step, pause=0):
    c = socket.create_connection(("127.0.0.1", s.port))
    full = body(min(size, 4_900_000))
    length = len(full) + max(0, size - 4_900_000)
    sent = 0
    c.sendall(
        f"POST /jobs/j1/files?_format=patch HTTP/1.1\r\nhost: 127.0.0.1:{s.port}\r\nsec-fetch-site: same-origin\r\nconnection: close\r\ncontent-type: multipart/form-data; boundary=x\r\ncontent-length: {length}\r\n\r\n".encode()
    )
    chunk = b"x" * step
    try:
        while sent < length:
            c.sendall(full[sent : sent + step] if length == len(full) else (full[sent : sent + step] if sent < 4_000_000 else chunk))
            sent += step
            pause and time.sleep(pause)
    except OSError:
        pass
    try:
        said = c.recv(200).decode(errors="replace").split("\r\n")[0]
    except OSError:
        said = "cut off"
    c.close()
    return min(sent, length), said


def uploads():
    print("\nfiles")
    with Server("workshop", 4645) as s:
        urllib.request.urlopen(s.B + "/jobs/j1").read()
        first = s.rss()
        most = [first]
        on = True

        def watch():
            while on:
                most[0] = max(most[0], s.rss())
                time.sleep(0.05)

        t = threading.Thread(target=watch)
        t.start()
        sent, said = upload(s, 1_000_000_000, 1_000_000)
        print(f'  one file of 1 GB: stopped after {sent / 1e6:.0f} MB with "{said}", memory {first:.0f} to {most[0]:.0f} MB', flush=True)
        most[0] = 0
        wait = []
        ends = []
        crowd = [threading.Thread(target=lambda: ends.append(upload(s, 4_800_000, 60_000, 0.03)[1])) for _ in range(40)]
        [c.start() for c in crowd]
        while any(c.is_alive() for c in crowd):
            a = time.time()
            urllib.request.urlopen(s.B + "/").read()
            wait.append(1000 * (time.time() - a))
            time.sleep(0.02)
        on = False
        t.join()
        print(
            f"  40 people sending 4.8 MB each at once, kept in memory: {sum('200' in e for e in ends)} taken, memory to {most[0]:.0f} MB for {40 * 4.8:.0f} MB of files, other pages answered in {med(wait):.0f} ms, at worst {max(wait):.0f}"
        )


def holding(s, path, who="ada"):
    r = urllib.request.urlopen(urllib.request.Request(s.B + path, headers={"cookie": f"name={who}"}))
    return re.search(r'data-holds="([^"]*)"', r.read().decode())[1]


async def watching(port, many, n0, until):
    late = []
    size = [0, 0]
    ready = asyncio.Semaphore(25)

    async def one(n):
        async with ready:
            r, w = await asyncio.open_connection("127.0.0.1", port, limit=2**20)
            w.write(f"GET /stock HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\ncookie: name=p{n0 + n}\r\n\r\n".encode())
            head = await r.readuntil(b"\r\n\r\n")
            page = await r.readexactly(int(re.search(rb"content-length: (\d+)", head)[1]))
            holds = re.search(r'data-holds="([^"]*)"', page.decode())[1]
            w.write(
                f"GET /surface/live?{urlencode(dict(of='/stock', holds=holds))} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\naccept-encoding: gzip\r\nsec-fetch-site: same-origin\r\ncookie: name=p{n0 + n}\r\n\r\n".encode()
            )
            await r.readuntil(b"\r\n\r\n")
        try:
            while True:
                x = await asyncio.wait_for(r.read(65536), max(0.01, until - time.time()))
                now = time.time()
                if not x:
                    break
                if now > until - 5:
                    late.append(1000 * (now % 0.5))
                    size[0] += len(x)
                    size[1] += 1
        except TimeoutError:
            pass
        w.close()

    await asyncio.gather(*(one(n) for n in range(many)))
    return late, size


def watched(a):
    return asyncio.run(watching(*a))


def take(s, who, n):
    urllib.request.build_opener(urllib.request.HTTPCookieProcessor()).open(
        urllib.request.Request(
            f"{s.B}/stock/{n % 12}/{'return' if n // 12 % 2 else 'take'}?_format=patch",
            b"",
            {"cookie": f"name={who}", "sec-fetch-site": "same-origin"},
        )
    ).read()


def work():
    print("\na page of four parts, 32 people asking as fast as they are answered")
    with Server("pressure", 4646) as s:
        load(s, "/stock", "br")
        h = {"cookie": "name=ada", "sec-fetch-site": "same-origin", "surface-holds": holding(s, "/stock")}
        load(s, "/stock?_format=patch", "br", more=h)
        load(s, "/stock?_format=patch", "br", more={**h, "surface-holds": re.sub("goods=[^,]*", "goods=0", h["surface-holds"])})
        first = s.rss()
        print(f"  memory {first:.0f} MB; after 20,000 more people have asked, ", end="", flush=True)
        with ProcessPoolExecutor(4) as pool:
            list(pool.map(crowding, [(s.port, n * 5000) for n in range(4)]))
        print(f"{s.rss():.0f} MB")
    print("\npages kept open while someone takes something twice a second")
    for many in (100, 1000):
        with Server("pressure", 4647) as s:
            first = s.rss()
            until = time.time() // 1 + 13
            with ProcessPoolExecutor(4) as pool:
                got = [pool.submit(watched, (s.port, many // 4, k * many // 4, until)) for k in range(4)]
                n = 0
                used = None
                while time.time() < until - 1:
                    time.sleep(0.5 - time.time() % 0.5)
                    if used is None and time.time() > until - 5:
                        used = (s.used(), time.time())
                    take(s, "zed", n)
                    n += 1
                cpu = 100 * (s.used() - used[0]) / (time.time() - used[1])
                held = s.rss()
                got = [g.result() for g in got]
            late = sorted(x for g in got for x in g[0])
            print(
                f"  {many:5} pages: told within {med(late):.0f} ms, 99% within {late[int(len(late) * 0.99)]:.0f} ms, {sum(g[1][0] for g in got) / sum(g[1][1] for g in got):.0f} bytes a message, {len(late) / many:.1f} messages each, {cpu:.0f}% of one processor, memory {first:.0f} to {held:.0f} MB",
                flush=True,
            )


def crowding(a):
    async def go():
        async def one(n0):
            r, w = await asyncio.open_connection("127.0.0.1", a[0], limit=2**20)
            for n in range(n0, n0 + 500):
                w.write(f"GET /stock HTTP/1.1\r\nhost: 127.0.0.1:{a[0]}\r\ncookie: name=q{n}\r\n\r\n".encode())
                head = await r.readuntil(b"\r\n\r\n")
                await r.readexactly(int(re.search(rb"content-length: (\d+)", head)[1]))
            w.close()

        await asyncio.gather(*(one(a[1] + 500 * i) for i in range(10)))

    asyncio.run(go())


PARTS = {"work": work, "answers": answers, "pages": pages, "lists": lists, "uploads": uploads}
if __name__ == "__main__":
    for name in sys.argv[1:] or PARTS:
        PARTS[name]()
