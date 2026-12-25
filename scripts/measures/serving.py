import asyncio
import os
import re
import statistics
import struct
import subprocess
import sys
import threading
import time
from concurrent.futures import ProcessPoolExecutor
from multiprocessing.shared_memory import SharedMemory
from pathlib import Path
from urllib.parse import urlencode

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from harness import App, built
from pressure import Crowd

CORES = 4


class Load:
    def __init__(self, server):
        self.server = server

    def figure(self, what):
        return subprocess.check_output(["ps", "-o", f"{what}=", "-p", str(self.server.process.pid)], text=True).strip()

    def seconds(self):
        stat = Path(f"/proc/{self.server.process.pid}/stat")
        if stat.exists():
            fields = stat.read_text().rsplit(")", 1)[1].split()
            return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")
        minutes, seconds = self.figure("time").split(":")[-2:]
        return int(minutes) * 60 + float(seconds)

    def megabytes(self):
        return int(self.figure("rss")) / 1000


class Line:
    @classmethod
    async def to(cls, port):
        self = cls()
        self.port = port
        self.hears, self.says = await asyncio.open_connection("127.0.0.1", port, limit=2**22)
        return self

    async def ask(self, path, **headers):
        named = "".join(f"{k.replace('_', '-')}: {v}\r\n" for k, v in headers.items() if v)
        self.says.write(f"GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{self.port}\r\n{named}\r\n".encode())
        head = await self.hears.readuntil(b"\r\n\r\n")
        if head[9:10] != b"2":
            sys.exit(f"{path} answered {head[9:12].decode()}")
        return head

    async def read(self, path, **headers):
        head = await self.ask(path, **headers)
        if head[9:12] == b"204":
            return b""
        if length := re.search(rb"content-length: (\d+)", head):
            return await self.hears.readexactly(int(length[1]))
        body = b""
        while size := int(await self.hears.readline(), 16):
            body += (await self.hears.readexactly(size + 2))[:-2]
        await self.hears.readline()
        return body


def percentile(sorted_times, share):
    if not sorted_times:
        return 0.0
    return sorted_times[min(len(sorted_times) - 1, int(len(sorted_times) * share))]


async def ask_for(port, path, headers, many, seconds):
    took, size, end = [], 0, time.time() + seconds

    async def one():
        nonlocal size
        line = await Line.to(port)
        while time.time() < end:
            at = time.perf_counter()
            size = len(await line.read(path, **headers))
            took.append(1000 * (time.perf_counter() - at))
        line.says.close()

    await asyncio.gather(*(one() for _ in range(many)))
    return took, size


def asking(args):
    return asyncio.run(ask_for(*args))


def hurry(server, path, encoding="br", many=32, seconds=2, **headers):
    load = Load(server)
    before = load.seconds()
    with ProcessPoolExecutor(CORES) as pool:
        got = list(pool.map(asking, [(server.port, path, {"accept_encoding": encoding} | headers, many // CORES, seconds)] * CORES))
    used = load.seconds() - before
    took = sorted(t for times, _ in got for t in times)
    print(
        f"{path:26} {encoding or 'plain':6} {len(took) / seconds:7.0f} a second, half within {percentile(took, 0.5):5.1f} ms, "
        f"99% within {percentile(took, 0.99):5.1f} ms, {1000 * used / len(took):6.2f} ms of processor each, {got[0][1] / 1000:6.1f} kB",
        flush=True,
    )


def pages():
    with built("pressure", release=True) as program, program.serve() as server:
        for path in ("/sale/mug", "/board", "/ledger", "/ledger?shown=2000"):
            for encoding in ("", "br"):
                hurry(server, path, encoding)
        App(None, server).ask("/table?rows=10000").read()
        for encoding in ("", "br"):
            hurry(server, "/table", encoding, many=4)
        print(f"memory after it all: {Load(server).megabytes():.0f} MB")
    with built("workshop", release=True) as program, program.serve() as server:
        for encoding in ("", "br"):
            hurry(server, "/jobs/j1", encoding)


def holding(page):
    return re.search(r'data-holds="([^"]*)"', page.decode())[1]


async def ask_once_each(port, first):
    async def one(start):
        line = await Line.to(port)
        for n in range(start, start + 500):
            await line.read("/stock", cookie=f"name=q{n}")
        line.says.close()

    await asyncio.gather(*(one(first + 500 * i) for i in range(10)))


def many_people(args):
    asyncio.run(ask_once_each(*args))


def parts():
    with built("pressure", release=True) as program, program.serve() as server:
        hurry(server, "/stock")
        held = holding(App(None, server).ask("/stock", cookie="name=ada").read())
        mine = {"cookie": "name=ada", "sec_fetch_site": "same-origin"}
        hurry(server, "/stock?_format=patch", **mine, surface_holds=held)
        hurry(server, "/stock?_format=patch", **mine, surface_holds=re.sub("goods=[^,]*", "goods=0", held))
        before = Load(server).megabytes()
        with ProcessPoolExecutor(CORES) as pool:
            list(pool.map(many_people, [(server.port, n * 5000) for n in range(CORES)]))
        print(f"memory {before:.0f} MB, and {Load(server).megabytes():.0f} MB after {CORES * 5000:,} more people have asked")


async def keep_open(port, many, first, until, clock_name):
    late, sizes, opening = [], [], asyncio.Semaphore(25)
    shm = SharedMemory(name=clock_name)

    async def one(n):
        async with opening:
            line = await Line.to(port)
            who = f"name=p{first + n}"
            held = holding(await line.read("/stock", cookie=who))
            live = f"/surface/live?{urlencode({'of': '/stock', 'holds': held})}"
            await line.ask(live, accept_encoding="gzip", sec_fetch_site="same-origin", cookie=who)
        try:
            while said := await asyncio.wait_for(line.hears.read(65536), max(0.01, until - time.time())):
                now = time.time()
                sent = struct.unpack_from("d", shm.buf, 0)[0]
                if now > until - 5 and sent > 0:
                    late.append(max(0.0, 1000 * (now - sent)))
                    sizes.append(len(said))
        except TimeoutError:
            pass
        line.says.close()

    try:
        await asyncio.gather(*(one(n) for n in range(many)))
    finally:
        shm.close()
    return late, sizes


def keeping_open(args):
    return asyncio.run(keep_open(*args))


def live():
    for many in (100, 1000):
        with built("pressure", release=True) as program, program.serve() as server:
            app, load = App(None, server), Load(server)
            before, until, used = load.megabytes(), time.time() // 1 + 13, None
            shm = SharedMemory(create=True, size=8)
            struct.pack_into("d", shm.buf, 0, 0.0)
            try:
                with ProcessPoolExecutor(CORES) as pool:
                    got = [
                        pool.submit(keeping_open, (server.port, many // CORES, k * many // CORES, until, shm.name)) for k in range(CORES)
                    ]
                    n = 0
                    while time.time() < until - 1:
                        time.sleep(0.5 - time.time() % 0.5)
                        if used is None and time.time() > until - 5:
                            used = load.seconds(), time.time()
                        act = "return" if n // 12 % 2 else "take"
                        struct.pack_into("d", shm.buf, 0, time.time())
                        app.ask(f"/stock/{n % 12}/{act}?_format=patch", b"", cookie="name=zed").read()
                        n += 1
                    used = used or (load.seconds(), time.time())
                    busy = 100 * (load.seconds() - used[0]) / max(1e-6, time.time() - used[1])
                    after = load.megabytes()
                    got = [g.result() for g in got]
            finally:
                shm.close()
                shm.unlink()
        late = sorted(ms for times, _ in got for ms in times)
        sizes = [size for _, each in got for size in each]
        mean_size = statistics.mean(sizes) if sizes else 0
        print(
            f"{many:5} pages kept open while a row changes twice a second: told within {percentile(late, 0.5):.0f} ms, "
            f"99% within {percentile(late, 0.99):.0f} ms, {mean_size:.0f} bytes a message, {busy:.0f}% of one core, "
            f"memory {before:.0f} to {after:.0f} MB",
            flush=True,
        )


async def listen(crowd, path, many, others, encoding, seconds=3):
    load, sizes, lines = Load(crowd.server), [], []

    async def one():
        line = await Line.to(crowd.server.port)
        lines.append(line)
        await line.ask(path, cookie="name=ada", accept_encoding=encoding)
        while said := await line.hears.read(65536):
            sizes.append(len(said))

    listening = []
    for _ in range(0, many, 100):
        listening += [asyncio.create_task(one()) for _ in range(100)]
        await asyncio.sleep(0.05)
    await asyncio.sleep(1)
    await asyncio.to_thread(crowd.chaos, 0, 0, others)
    await asyncio.sleep(0.3)
    sizes.clear()
    before, at = load.seconds(), time.time()
    await asyncio.sleep(seconds)
    busy, long, size, count = load.seconds() - before, time.time() - at, sum(sizes), len(sizes)
    at = time.time()
    await asyncio.to_thread(crowd.truth)
    waited = 1000 * (time.time() - at)
    await asyncio.to_thread(crowd.chaos)
    memory = load.megabytes()
    for line in lines:
        line.says.close()
    for task in listening:
        task.cancel()
    await asyncio.gather(*listening, return_exceptions=True)
    print(
        f"{many:5} on {path.split('?')[0]:12} {others:3} changes a second, {encoding or 'plain':5}: {100 * busy / long:4.0f}% of one core, "
        f"{size / long / many / 1000:6.2f} kB and {count / long / many:4.1f} deliveries a second each, {memory:.0f} MB, "
        f"another request answered in {waited:.0f} ms",
        flush=True,
    )


def feeds():
    with built("pressure", release=True) as program:
        for path in ("/board/live", "/desk/live"):
            for encoding in ("", "gzip"):
                with program.serve() as server:
                    asyncio.run(listen(Crowd(None, server), f"{path}?at=x", 1000, 20, encoding))


async def send_file(port, size, step, pause):
    hears, says = await asyncio.open_connection("127.0.0.1", port)
    start = b'--x\r\ncontent-disposition: form-data; name="files"; filename="a.pdf"\r\ncontent-type: application/pdf\r\n\r\n%PDF-1.4\n'
    end = b"\r\n--x--\r\n"
    head = {
        "host": f"127.0.0.1:{port}",
        "sec-fetch-site": "same-origin",
        "connection": "close",
        "content-type": "multipart/form-data; boundary=x",
        "content-length": len(start) + size + len(end),
    }
    lines = "".join(f"{k}: {v}\r\n" for k, v in head.items())
    says.write(f"POST /jobs/j1/files?_format=patch HTTP/1.1\r\n{lines}\r\n".encode() + start)
    sent = 0
    try:
        while sent < size:
            says.write(b"x" * min(step, size - sent))
            await says.drain()
            sent += step
            await asyncio.sleep(pause)
        says.write(end)
        await says.drain()
    except OSError:
        pass
    try:
        said = (await hears.read(200)).decode(errors="replace").split("\r\n")[0]
    except OSError:
        said = "cut off"
    says.close()
    return min(sent, size), said


async def send_files(port, many, size):
    return await asyncio.gather(*(send_file(port, size, 60_000, 0.03) for _ in range(many)))


def uploads():
    with built("workshop", release=True) as program, program.serve() as server:
        app, load = App(None, server), Load(server)
        app.ask("/jobs/j1").read()
        before = load.megabytes()
        most, going = [before], threading.Event()

        def watch():
            while not going.wait(0.05):
                most.append(load.megabytes())

        watching = threading.Thread(target=watch)
        watching.start()
        sent, said = asyncio.run(send_file(server.port, 1_000_000_000, 1_000_000, 0))
        print(f'one file of 1 GB: stopped after {sent / 1e6:.0f} MB with "{said}", memory {before:.0f} to {max(most):.0f} MB', flush=True)
        most.clear()
        waited, answers = [], []
        crowd = threading.Thread(target=lambda: answers.extend(asyncio.run(send_files(server.port, 40, 4_800_000))))
        crowd.start()
        while crowd.is_alive():
            at = time.time()
            app.ask("/").read()
            waited.append(1000 * (time.time() - at))
            time.sleep(0.02)
        going.set()
        watching.join()
        print(
            f"40 people sending 4.8 MB each at once: {sum('200' in said for _, said in answers)} taken, memory to {max(most, default=before):.0f} MB, "
            f"other pages answered in {statistics.median(waited) if waited else 0:.0f} ms, at worst {max(waited, default=0):.0f}"
        )


PARTS = {"pages": pages, "parts": parts, "live": live, "feeds": feeds, "uploads": uploads}

if __name__ == "__main__":
    for name in sys.argv[1:] or PARTS:
        print(f"\n{name}")
        PARTS[name]()
