import http.client
import os
import queue
import random
import re
import signal
import subprocess
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import urlencode

from harness import ROOT, check, suite

DATABASE = os.environ.get("STOCK_DATABASE", "postgres://postgres:surface@127.0.0.1:55432/postgres")
CONTAINER = os.environ.get("PG_CONTAINER", "surface-try-pg")


def sql(text):
    return ["docker", "exec", "-i", CONTAINER, "psql", "-qtAU", "postgres", "-c", text]


def told(text):
    return subprocess.run(sql(text), capture_output=True, text=True, check=True).stdout.strip()


class Tab:
    def __init__(self, at, cookies=None):
        self.at = at if isinstance(at, list) else [at]
        self.turn = 0
        self.held = {}
        self.here = "/"
        self.cookies = cookies if cookies is not None else {}
        self.lines = {}

    def ask(self, method, path, body=None, patch=True, to=None):
        s = self.at[to if to is not None else self.turn % len(self.at)]
        self.turn += 1
        c = self.lines.get(s.port) or self.lines.setdefault(s.port, http.client.HTTPConnection("127.0.0.1", s.port, timeout=10))
        h = {
            "sec-fetch-site": "same-origin",
            "referer": f"http://127.0.0.1:{s.port}{self.here}",
            "host": "127.0.0.1",
            "cookie": "; ".join(f"{k}={v}" for k, v in self.cookies.items()),
        }
        if patch and self.held:
            h["surface-holds"] = ",".join(f"{k}={v}" for k, v in self.held.items())
        if body is not None:
            h["content-type"] = "application/x-www-form-urlencoded"
            body = urlencode(body)
        t = time.perf_counter()
        c.request(method, path + (("&" if "?" in path else "?") + "_format=patch" if patch else ""), body, h)
        r = c.getresponse()
        d = r.read().decode()
        self.ms = (time.perf_counter() - t) * 1000
        for k, v in r.getheaders():
            if k == "set-cookie":
                n, x = v.split(";")[0].split("=", 1)
                self.cookies[n] = x
        self.took = {k: int(v) for k, v in re.findall(r"(\w+);desc=(\d+)", r.getheader("server-timing") or "")}
        self.status = r.status
        self.bytes = len(d)
        if not patch:
            self.held = dict(x.split("=", 1) for x in (re.search(r'data-holds="([^"]*)"', d) or ["", ""])[1].split(",") if x)
        self.parts = re.findall(r'data-region="([^"]+)"', d)
        self.lost = [
            i
            for i, _, was in re.findall(r'data-region="([^"]+)" data-is="([^"]+)" data-was="([^"]+)"', d)
            if self.held.get(i, "").split("~")[0] != was.split("~")[0]
        ]
        for id, rest in re.findall(r'data-region="([^"]+)"([^>]*)>', d):
            if id == "main":
                self.held = {k: v for k, v in self.held.items() if k == "sidebar"}
            elif id != "sidebar" and "~" in self.held.get("main", ""):
                self.held["main"] = "0~" + self.held["main"].split("~", 1)[1]
            self.held.pop(id, None)
            self.held.update((id, x) for x in re.findall(r'data-is="([^"]+)"', rest))
            self.held.update(x.split("=", 1) for x in (re.search(r'data-holds="([^"]*)"', rest) or ["", ""])[1].split(",") if x)
        if method == "GET":
            self.here = path
        return d

    def follow(self, to=0):
        s = self.at[to]
        c = http.client.HTTPConnection("127.0.0.1", s.port, timeout=30)
        c.request(
            "GET",
            "/surface/live?" + urlencode({"of": self.here, "holds": ",".join(f"{k}={v}" for k, v in self.held.items())}),
            headers={"sec-fetch-site": "same-origin", "cookie": "; ".join(f"{k}={v}" for k, v in self.cookies.items())},
        )
        return Live(c.getresponse())


class Live:
    def __init__(self, r):
        self.said = queue.Queue()
        self.lines = threading.Thread(target=self.hear, args=(r,), daemon=True)
        self.lines.start()
        self.next()

    def hear(self, r):
        said = b""
        try:
            while line := r.readline():
                said += line
                if said.endswith(b"\n\n"):
                    self.said.put(said.decode())
                    said = b""
        except (OSError, ValueError):
            pass
        self.said.put(None)

    def next(self, wait=5):
        try:
            return self.said.get(timeout=wait)
        except queue.Empty:
            return ""


def shelf(d):
    return {int(k): int(n) for k, n in re.findall(r'data-key="(\d+)"[^>]*><span[^>]*>[^<]*</span> <strong[^>]*>(\d+)<', part(d, "goods"))}


def part(d, id):
    m = re.search(rf'<section id="{id}".*?</section>', d, re.DOTALL)
    return m[0] if m else ""


def session(program):
    s = program.serve(SURFACE_PROVE="1")
    t = Tab(s, {"name": "ada"})
    t.ask("GET", "/stock", patch=False)
    t.ask("GET", "/stock")
    check(
        "a page with nothing new sends nothing, and nothing is read or drawn for it",
        t.took["made"] == t.took["rounds"] == t.took["drawn"] == 0 and t.took["left"] == 4 and t.bytes == 0,
        (t.took, t.bytes),
    )
    live = t.follow()
    o = Tab(s, {"name": "bo"})
    o.ask("GET", "/board", patch=False)
    quiet = live.next(1)
    o.ask("GET", "/stock", patch=False)
    o.ask("POST", "/stock/2/take", {})
    said = live.next()
    check(
        "an open page hears of a change to what it shows, and of nothing else",
        quiet == "" and 'data-region="goods"' in said,
        (quiet[:100], said[:200]),
    )
    p = Tab(s, {"name": "cy"})
    p.ask("GET", "/stock", patch=False)
    p.held = {k: "~~" + v[20:] for k, v in p.held.items()}
    d = p.ask("GET", "/stock")
    check("a page that says something senseless is sent everything", p.took["left"] == 0 and len(shelf(d)) == 12, (p.took, len(shelf(d))))
    check("no page was ever wrong", "STALE" not in s.said(), s.said()[-600:])
    s.stop()


def here(program):
    s = program.serve(SURFACE_PROVE="1")
    a, b = Tab(s, {"name": "ada"}), Tab(s, {"name": "bo"})
    d = a.ask("GET", "/stock", patch=False)
    b.ask("GET", "/stock", patch=False)
    check("a part that is the same for everyone is drawn once for all of them", b.took["drawn"] == 2 and b.took["made"] == 1, b.took)
    a.ask("POST", "/stock/0/take", {})
    check("parts inside a frame change without it", set(a.parts) == {"goods", "picked", "moves"} and a.took["left"] == 1, (a.parts, a.took))
    live = b.follow()
    said = live.next(1)
    check(
        "a page that opens behind is brought up to date at once",
        'data-region="goods"' in said and 'data-region="picked"' not in said and 'data-region="main"' not in said,
        said[:200],
    )
    c = Tab(s, {"name": "cy"})
    d = c.ask("GET", "/stock", patch=False)
    c.ask("GET", "/board")
    d = c.ask("GET", "/stock")
    check(
        "a page come back to has its frame and everything in it",
        set(c.parts) == {"sidebar", "main"} and shelf(d)[0] == 39 and len(c.held) >= 4,
        (c.parts, c.held.keys()),
    )
    check("no part was ever wrong", "STALE" not in s.said(), s.said()[-600:])
    s.stop()
    s = program.serve(SURFACE_PROVE="1", STOCK_QUIET="1")
    a, b = Tab(s, {"name": "ada"}), Tab(s, {"name": "ada"})
    a.ask("GET", "/stock", patch=False)
    b.ask("GET", "/stock", patch=False)
    a.ask("POST", "/stock/0/take", {})
    b.ask("GET", "/stock")
    said = s.said()
    check("a change that nobody announced is caught, by name", "STALE goods" in said and "It read goods" in said, said[-300:])
    s.stop()


def copies(program):
    subprocess.run(["docker", "unpause", CONTAINER], capture_output=True, check=False)
    env = {"STOCK_DATABASE": DATABASE, "SURFACE_KEY": "the tests"}
    told(
        "drop table if exists goods,taken,moves,surface_changes,surface_epoch cascade;"
        + (ROOT / "crates/surface-changes/src/schema.sql").read_text()
    )

    def ready(copy):
        t = Tab(copy)
        t.ask("GET", "/stock", patch=False)
        for _ in range(100):
            t.ask("GET", "/stock")
            if t.took["left"] == 4:
                break
            time.sleep(0.05)
        return copy

    # A copy cannot vouch for what was read before it started, so the one that draws the page starts last.
    with ThreadPoolExecutor() as pool:
        others = list(pool.map(lambda _: ready(program.serve(**env, SURFACE_PROVE="1")), range(2)))
    many = [program.serve(**env, SURFACE_PROVE="1"), *others]
    first = Tab(many[0])
    first.ask("GET", "/stock", patch=False)
    check("what a first load reads, it asks for all at once", first.took["made"] == 3 and first.took["rounds"] == 1, first.took)
    ready(many[0])
    a = Tab(many, {"name": "ada"})
    a.ask("GET", "/stock", patch=False)
    a.ask("GET", "/stock", to=1)
    a.ask("GET", "/stock", to=2)
    check("a copy knows a page that another one drew", a.took["made"] == 0 and a.took["left"] == 4 and a.bytes == 0, (a.took, a.bytes))
    wrong = 0
    for n in range(60):
        i = n % 12
        a.ask("POST", f"/stock/{i}/take", {})
        d = a.ask("GET", "/stock", patch=False, to=(a.turn + n) % 3)
        wrong += shelf(d).get(i) != 39 - n // 12
    check("someone who has just changed something sees it, whichever copy answers", wrong == 0, wrong)
    o = Tab(many[1], {"name": "bo"})
    o.ask("GET", "/stock", patch=False)
    live = o.follow()
    heard = []
    for n in range(6):
        a.ask("POST", "/stock/3/return" if n % 2 else "/stock/3/take", {}, to=0)
        heard.append('data-region="goods"' in live.next())
    check("a page open on another copy is told of each change", all(heard), heard)
    slow = subprocess.Popen(
        sql("begin; update goods set count=7 where id=5; select surface_changed('goods'); select pg_sleep(1.5); commit"),
        stdout=subprocess.DEVNULL,
    )
    time.sleep(0.5)
    a.ask("POST", "/stock/4/take", {}, to=0)
    d = a.ask("GET", "/stock", patch=False, to=2)
    mine = shelf(d)[4]
    slow.wait()
    end = time.time() + 5
    while True:
        seen = [shelf(Tab(x, {"name": "bo"}).ask("GET", "/stock", patch=False)) for x in many]
        if all(x[5] == 7 and x[4] == 34 for x in seen) or time.time() > end:
            break
        time.sleep(0.05)
    check(
        "a slow change that began before a quick one is not missed",
        mine == 34 and all(x[5] == 7 and x[4] == 34 for x in seen),
        (mine, seen),
    )
    told("select pg_terminate_backend(pid) from pg_stat_activity where query like '%surface_changes%' and pid<>pg_backend_pid()")
    told("update goods set count=11 where id=6; select surface_changed('goods')")
    seen = [shelf(Tab(x, {"name": "bo"}).ask("GET", "/stock", patch=False))[6] for x in many]
    check("a change made while no copy is listening shows at once", seen == [11] * 3, seen)
    time.sleep(1.2)
    seen = [shelf(Tab(x, {"name": "bo"}).ask("GET", "/stock", patch=False))[6] for x in many]
    check("and still does once they listen again", seen == [11] * 3, seen)

    def person(n):
        t = Tab(many, {"name": ["ada", "bo", "cy"][n % 3]})
        r = random.Random(n)
        t.ask("GET", "/stock", patch=False)
        lost = 0
        for _ in range(40):
            t.ask("POST", f"/stock/{r.randrange(12)}/{r.choice(['take', 'return'])}", {})
            lost += len(t.lost)
            if r.random() < 0.5:
                t.ask("GET", "/stock")
                lost += len(t.lost)
        return t, lost

    with ThreadPoolExecutor(12) as pool:
        people = list(pool.map(person, range(12)))
    time.sleep(0.4)
    truth = {int(k): int(v) for k, v in (x.split("|") for x in told("select id,count from goods").split())}
    seen = [shelf(Tab(x, {"name": "ada"}).ask("GET", "/stock", patch=False)) for x in many]
    check("after 12 people at once, every copy shows what the database holds", all(x == truth for x in seen), (truth, seen))
    check("no answer was cut down for a page that held something else", sum(x[1] for x in people) == 0)
    o = Tab(many, {"name": "bo"})
    d = o.ask("GET", "/stock", patch=False, to=1)
    had = shelf(d)[8]
    live = o.follow(1)
    many[1].stop(signal.SIGKILL)
    end = live.next()
    a.ask("POST", "/stock/8/take" if had else "/stock/8/return", {}, to=0)
    live = o.follow(2)
    said = live.next(2)
    want = had - 1 if had else had + 1
    check("a page whose copy is killed is caught up by the next one it asks", end is None and f">{want}<" in said, (end, had, said[:300]))
    bad = [l for x in many for l in x.said().splitlines() if "STALE" in l]
    check("no part was ever wrong on any copy", not bad, bad[:3])
    left = [program.serve(**env) for _ in range(2)]
    time.sleep(0.3)
    t = Tab(left, {"name": "bo"})
    t.ask("GET", "/stock", patch=False, to=0)
    quick, old = 0, ""
    subprocess.run(["docker", "pause", CONTAINER], capture_output=True, check=True)
    try:
        t.ask("GET", "/stock", to=0)
        quick = t.took["left"]
        time.sleep(7)
        c = http.client.HTTPConnection("127.0.0.1", left[0].port, timeout=1)
        c.request("GET", "/stock", headers={"cookie": "name=bo"})
        old = c.getresponse().read().decode()
    except TimeoutError:
        pass
    finally:
        subprocess.run(["docker", "unpause", CONTAINER], capture_output=True, check=True)
    check(
        "with the record out of reach, what is held is trusted for a few seconds and then not at all",
        quick == 4 and not old,
        (quick, old[:200]),
    )
    time.sleep(3)
    told("update goods set count=17 where id=9; select surface_changed('goods')")
    told("select pg_notify('surface_changes','')")
    time.sleep(0.3)
    seen = [shelf(Tab(x, {"name": "bo"}).ask("GET", "/stock", patch=False))[9] for x in left]
    t.ask("GET", "/stock", to=0)
    t.ask("GET", "/stock", to=0)
    check("and once it is back, everything is as before", seen == [17, 17] and t.took["left"] == 4, (seen, t.took))
    for x in many + left:
        x.stop(signal.SIGKILL)


if __name__ == "__main__":
    suite("pressure", {"session": session, "here": here, "copies": copies}, "every read holds")
