import random
import re
import time
from urllib.parse import urlencode

from engine import NAME, OFFLINE, faults, front, write
from harness import App, check, on_a_server, suite

PRICES = "()=>[...document.querySelectorAll('.cell_price')].map(x=>Math.round(+x.textContent.replace(/[^0-9.-]/g,'')*100))"


class Crowd(App):
    def person(self, who="ada", **options):
        page = self.watched(viewport={"width": 1280, "height": 900}, **options)
        may = {"bo": "read", "cy": "costs"}.get(who, "edit")
        page.context.add_cookies([{"name": n, "value": v, "url": self.url()} for n, v in (("name", who), ("may", may))])
        return page

    def chaos(self, delay=0, refuse=0, others=0):
        self.ask("/chaos", urlencode({"delay": delay, "refuse": refuse, "others": others}).encode(), follow=False)

    def truth(self):
        return self.json("/truth")

    def settle(self, page, within=4000):
        page.wait_for_function(
            "()=>!document.querySelector('main [data-state=pending],main [data-held],main [aria-busy=true]')", timeout=within
        )
        page.wait_for_timeout(250)


BOARD = "()=>['todo','doing','done'].map(c=>[...document.getElementById(c).children].map(x=>+x.id.slice(5)))"
WHERE = "id=>document.getElementById('card-'+id)?.parentElement.id"
GO = "([id,key])=>document.querySelector(`#card-${id} [data-key=${key}]`).click()"


def board(d):
    q = d.person()
    q.goto("/board")
    q.hover("#todo .card_root >> nth=0")
    q.wait_for_timeout(400)
    col = q.evaluate(BOARD)
    d.chaos(delay=1500)
    a, b, _c = col[0][:3]
    took = q.evaluate(
        "([id])=>{const t=performance.now();const el=document.getElementById('card-'+id);document.querySelector(`#card-${id} [data-key=on]`).click();return new Promise(r=>{const see=()=>el.parentElement.id==='doing'?r(performance.now()-t):requestAnimationFrame(see);see()})}",
        [a],
    )
    check("a move shows long before its answer", took < 1000, took)
    q.evaluate(GO, [a, "on"])
    check("a second press on it waits its turn", q.evaluate(WHERE, a) == "doing")
    d.settle(q)
    check("and it is where the server says", q.evaluate(BOARD) == d.truth()["columns"])
    front(q)
    q.focus(f"#card-{b} [data-key=on]")
    q.keyboard.press("Enter")
    d.settle(q)
    at = q.evaluate("document.activeElement.dataset.key+' '+document.activeElement.closest('li').id")
    check("focus stays on the button that was pressed", at == f"on card-{b}", at)
    front(q)
    q.keyboard.press("Enter")
    d.settle(q)
    check(
        "so pressing again moves it on, not back",
        q.evaluate(WHERE, b) == "done",
        (
            q.evaluate(WHERE, b),
            q.inner_text("[data-toasts]") if q.locator("[data-toasts]").count() else "",
            [len(c) for c in d.truth()["columns"]],
        ),
    )

    q.evaluate(
        "()=>{window.seen=new Map;window.back=[];const see=()=>{for(const id of window.watch??[]){const at=document.getElementById('card-'+id)?.parentElement.id;const was=seen.get(id);if(was&&was!==at)back.push([id,was,at]);seen.set(id,at)};requestAnimationFrame(see)};see()}"
    )
    ids = q.evaluate(BOARD)[0][3:11]
    d.chaos(delay=250)
    q.evaluate("ids=>{for(const id of ids)document.querySelector(`#card-${id} [data-key=on]`).click();window.watch=ids}", ids)
    d.settle(q, 8000)
    check(
        "eight moves sent together all hold, and none flickers back",
        q.evaluate("back") == [] and q.evaluate(BOARD) == d.truth()["columns"],
        q.evaluate("back"),
    )
    q.evaluate("window.watch=[]")

    d.chaos(delay=1500, refuse=1)
    before = q.evaluate(BOARD)
    x, y, z = before[1][2:5]
    mid = q.evaluate(
        """async ([x, y, z]) => {
            document.querySelector(`#card-${x} [data-key=on]`).click();
            document.querySelector(`#card-${y} [data-key=out]`).click();
            const star = document.querySelector(`#card-${z} .card_box`);
            star.click();
            await new Promise(requestAnimationFrame);
            const column = (id) => document.getElementById(`card-${id}`)?.parentElement.id;
            return [column(x), column(y) ?? "gone", star.checked];
        }""",
        [x, y, z],
    )
    d.settle(q)
    q.wait_for_timeout(400)
    check(
        "a refused move, archive and star each go back exactly where they were",
        mid == ["done", "gone", True]
        and q.evaluate(BOARD) == before
        and not q.is_checked(f"#card-{z} .card_box")
        and "locked" in q.inner_text("[data-toasts]"),
        (mid, q.evaluate(BOARD) == before),
    )
    q.fill("[name=title]", "Paint the door")
    shown, empty = q.evaluate(
        "async()=>{const box=document.querySelector('[name=title]');box.form.requestSubmit(box.form.querySelector('[type=submit]'));await new Promise(requestAnimationFrame);return [document.querySelector('#todo li').innerText,box.value]}"
    )
    d.settle(q)
    q.wait_for_timeout(300)
    check(
        "a refused card comes off the board, and its words go back in the box",
        "Paint the door" in shown
        and empty == ""
        and q.input_value("[name=title]") == "Paint the door"
        and "Paint" not in q.inner_text("#todo"),
        (shown, empty, q.input_value("[name=title]")),
    )

    d.chaos(delay=120)
    star = q.locator(f"#card-{z} .card_box")
    for _ in range(5):
        star.click(force=True)
        q.wait_for_timeout(20)
    d.settle(q)
    check(
        "five quick presses of a star end where the last one left it",
        q.is_checked(f"#card-{z} .card_box") and z in d.truth()["stars"],
        d.truth()["stars"],
    )
    d.chaos(delay=150, refuse=2)
    star.click(force=True)
    star.click(force=True)
    d.settle(q)
    q.wait_for_timeout(500)
    check(
        "on then off, with the off refused, ends as the server has it",
        q.is_checked(f"#card-{z} .card_box") == (z in d.truth()["stars"]),
        d.truth()["stars"],
    )


def crowd(d):
    q, bo, cy = d.person(), d.person("bo"), d.person("cy")
    for x in (q, bo, cy):
        x.goto("/board")
    q.wait_for_timeout(500)
    q.hover("#todo li >> nth=0")
    q.wait_for_timeout(300)
    d.chaos(delay=150, others=60)
    r = random.Random(3)
    mine = 0
    end = time.time() + 6
    while time.time() < end:
        mine += q.evaluate(
            "n=>{const all=[...document.querySelectorAll('li:not([data-state=pending]) [data-key=on],li:not([data-state=pending]) [data-key=back]')];if(!all.length)return 0;all[n%all.length].click();return 1}",
            r.randrange(10**6),
        )
        q.wait_for_timeout(r.randrange(10, 90))
    d.chaos()
    d.settle(q)
    q.wait_for_timeout(1200)
    want = d.truth()["columns"]
    check(
        f"{mine} moves of my own among 60 a second by others, and three people agree with the server",
        all(x.evaluate(BOARD) == want for x in (q, bo, cy)),
        [x.evaluate(BOARD) == want for x in (q, bo, cy)],
    )
    check(
        "live changes keep to what each may see",
        bo.locator("#todo button").count() == 0 and "$" in cy.inner_text("#done") and "$" not in q.inner_text("main"),
    )
    q.evaluate("document.querySelector('details').open=false")
    q.fill("[name=title]", "half a thou")
    d.chaos(others=100)
    q.keyboard.type("ght")
    q.wait_for_timeout(1500)
    d.chaos()
    check(
        "a folded column and half-typed words are left alone",
        q.input_value("[name=title]") == "half a thought" and not q.evaluate("document.querySelector('details').open"),
    )
    q.click("#sidebar >> text=Thread")
    q.wait_for_timeout(500)
    check("leaving the page stops its stream", bo.inner_text("#here") == "Here now: Bo (you), Cy", bo.inner_text("#here"))


def thread(d):
    q = d.person()
    q.goto("/thread")
    q.click("[name=words]")
    q.wait_for_timeout(300)
    d.chaos(delay=350)
    q.evaluate(
        "()=>{window.most=0;const see=()=>{const all=[...document.querySelectorAll('#lines .line_words')].map(x=>x.textContent).filter(x=>x.startsWith('quick'));most=Math.max(most,all.length-new Set(all).size);requestAnimationFrame(see)};see()}"
    )
    said = [f"quick {i}" for i in range(6)]
    for w in said:
        q.keyboard.type(w)
        q.keyboard.press("Enter")
    now = q.locator("#lines .line_words").all_inner_texts()[-6:]
    check("six messages show as fast as they are typed, in order", now == said and q.input_value("[name=words]") == "", now)
    d.settle(q, 8000)
    got = d.truth()["lines"][-6:]
    check("and are kept in that order", got == said and q.locator("#lines .line_words").all_inner_texts()[-6:] == said, got)
    check("no message was ever on the page twice", q.evaluate("most") == 0, q.evaluate("most"))
    d.chaos(delay=200, refuse=1)
    q.fill("[name=words]", "not this")
    q.keyboard.press("Enter")
    q.keyboard.type("next")
    q.wait_for_timeout(800)
    check(
        "a refused message goes back in front of what is being typed",
        q.input_value("[name=words]") == "not this next" and "not this" not in q.inner_text("#lines"),
        q.input_value("[name=words]"),
    )
    q.fill("[name=words]", "")
    d.chaos()
    q.context.set_offline(True)
    q.fill("[name=words]", "from the train")
    q.keyboard.press("Enter")
    q.wait_for_timeout(900)
    waits = q.locator("#lines [data-state=pending]").count()
    note = q.inner_text("[data-toasts]")
    q.context.set_offline(False)
    d.settle(q, 14000)
    q.wait_for_timeout(1500)
    check(
        "a message written offline waits, says so, and is sent once",
        waits == 1
        and "not been sent yet" in note
        and d.truth()["lines"].count("from the train") == 1
        and q.locator("#lines >> text=from the train").count() == 1,
        (waits, note, d.truth()["lines"].count("from the train")),
    )
    d.chaos(delay=400)
    q.click("[name=words]")
    q.evaluate("document.querySelector('form[action=\"/thread\"]').removeAttribute('action')")
    leaving = [f"leaving {i}" for i in range(3)]
    for w in leaving:
        q.keyboard.type(w)
        q.keyboard.press("Enter")
    q.click("#sidebar >> text=Table")
    q.wait_for_url("**/table*")
    for _ in range(100):
        q.wait_for_timeout(100)
        got = [w for w in d.truth()["lines"] if w.startswith("leaving")]
        if len(got) == len(leaving):
            break
    check("messages still waiting their turn are sent after the page is left", got == leaving, got)
    d.chaos()
    q.goto("/thread")
    q.click("[name=words]")
    q.wait_for_timeout(300)
    q.evaluate(
        "()=>{const real=fetch;let lost=0;window.fetch=async(url,how)=>{const answer=await real(url,how);if(how?.method!=='POST'||lost++)return answer;await answer.text();throw new TypeError('lost')}}"
    )
    q.fill("[name=words]", "answer lost")
    q.keyboard.press("Enter")
    d.settle(q, 8000)
    q.wait_for_timeout(300)
    check(
        "a message whose answer is lost is asked about again, not said twice",
        d.truth()["lines"].count("answer lost") == 1 and q.locator("#lines >> text=answer lost").count() == 1,
        d.truth()["lines"][-3:],
    )
    other = d.person("bo")
    other.goto("/thread")
    other.wait_for_timeout(300)
    q.fill("[name=words]", "/ask")
    q.keyboard.press("Enter")
    q.wait_for_timeout(500)
    q.keyboard.type("typing through it")

    def foot(x):
        return x.evaluate("()=>Math.abs(document.querySelector('.thread_scroll').scrollTop)")

    down = foot(q)
    other.evaluate("()=>{document.querySelector('.thread_scroll').scrollTop=-600}")
    other.wait_for_timeout(200)
    mark = "()=>{const s=document.querySelector('.thread_scroll').getBoundingClientRect();return [...document.querySelectorAll('#lines li')].find(x=>x.getBoundingClientRect().top>=s.top).id}"
    was = other.evaluate(mark)
    q.wait_for_timeout(3600)

    def last(x):
        return x.locator("#lines li").last.inner_text()

    check(
        "a long answer arrives word by word for both, while one keeps typing",
        last(q).strip().endswith("word120")
        and last(other).strip().endswith("word120")
        and q.input_value("[name=words]") == "typing through it",
        last(q)[-40:],
    )
    check(
        "it follows someone at the bottom, and leaves someone reading back where they are",
        down < 2 and foot(q) < 2 and other.evaluate(mark) == was,
        (down, foot(q), was, other.evaluate(mark)),
    )


def desk(d):
    q, cy = d.person(), d.person("cy")
    q.goto("/desk")
    cy.goto("/desk")
    q.wait_for_timeout(300)
    d.chaos(others=400)
    q.wait_for_timeout(2500)
    d.chaos()
    q.wait_for_timeout(700)
    want = d.truth()["cells"]
    check("every price is the last one sent", q.evaluate(PRICES) == want and cy.evaluate(PRICES) == want)
    hide = "v=>{Object.defineProperty(document,'hidden',{value:v,configurable:true});document.dispatchEvent(new Event('visibilitychange'))}"
    n = d.truth()["watching"]
    q.evaluate(hide, True)
    q.wait_for_timeout(400)
    d.chaos(others=50)
    q.wait_for_timeout(500)
    fewer = d.truth()["watching"]
    d.chaos()
    q.wait_for_timeout(300)
    q.evaluate(hide, False)
    q.wait_for_timeout(700)
    check(
        "a hidden page lets go of its stream, and catches up when it is shown",
        n == 2 and fewer == 1 and q.evaluate(PRICES) == d.truth()["cells"],
        (n, fewer),
    )
    q.evaluate(hide, True)
    d.chaos(others=500)
    q.wait_for_timeout(2500)
    d.chaos(others=50)

    def late(route):
        answer = route.fetch()
        time.sleep(0.6)
        route.fulfill(response=answer)

    q.route("**/desk?_format=patch", late)
    with q.expect_response("**/desk?_format=patch"):
        q.evaluate(hide, False)
    d.chaos()
    q.unroute("**/desk?_format=patch")
    q.wait_for_timeout(900)
    off = sum(a != b for a, b in zip(q.evaluate(PRICES), d.truth()["cells"], strict=True))
    check("one away for longer than the feed remembers asks for the page again, and keeps what changed as it came", off == 0, off)
    d.server.stop()
    q.wait_for_timeout(500)
    d.server.start()
    d.chaos(others=30)
    q.wait_for_timeout(4500)
    d.chaos()
    q.wait_for_timeout(500)
    check(
        "a page finds its way back after the server restarts",
        q.evaluate(PRICES) == d.truth()["cells"] and d.truth()["watching"] == 2,
        (d.truth()["watching"], sum(a != b for a, b in zip(q.evaluate(PRICES), d.truth()["cells"], strict=True))),
    )


def table(d):
    q = d.person()
    ids = "()=>[...document.querySelectorAll('#rows tr')].map(x=>+x.id.slice(4))"

    def press(t):
        return (q.click(f'main >> text="{t}"'), q.wait_for_timeout(350))

    q.goto("/table?rows=1000")
    q.wait_for_timeout(300)
    kept = q.evaluate(
        """async()=>{const {apply}=await import('@surface/patch'); const row=document.querySelector('#rows tr'); const send=(version,words)=>{const next=row.cloneNode(true); next.dataset.version=version; next.querySelector('td:last-child').textContent=words; apply(`<template data-region="${row.id}">${next.outerHTML}</template>`); return row.textContent.includes(words)}; return [send(9,'newer'),send(8,'older')]}"""
    )
    check("a row that arrives late never replaces a newer one", kept == [True, False], kept)
    for whole in ("", "&whole=1"):
        q.goto(f"/table?rows=1000{whole}")
        q.wait_for_timeout(300)
        mine = q.evaluate(
            "()=>[...document.querySelectorAll('#rows tr')].filter((_,i)=>[1,5,500].includes(i)).map(x=>{x.querySelector('input').click();return x.id})"
        )
        name = "whole page" if whole else "row by row"
        press("Swap two")
        press("Change every tenth")
        same = q.evaluate(ids) == d.truth()["rows"]
        press("Add 1,000")
        q.wait_for_function("()=>document.querySelectorAll('#rows tr').length===2000")
        picked = q.evaluate("()=>[...document.querySelectorAll('#rows tr:has(:checked)')].map(x=>x.id)")
        check(
            f"{name}: rows match the server, and what was picked stays picked",
            same
            and q.evaluate(ids) == d.truth()["rows"]
            and sorted(picked) == sorted(mine)
            and q.locator("#rows tr").first.inner_text().strip().endswith("!"),
            (same, picked, mine),
        )
    d.chaos(delay=200)
    q.goto("/table?rows=1000")
    q.hover("#rows form >> nth=0")
    q.wait_for_timeout(300)
    n = q.evaluate(
        "()=>{const all=[...document.querySelectorAll('#rows [aria-label^=Remove]')].slice(3,23);all.forEach(x=>x.click());return document.querySelectorAll('#rows tr').length}"
    )
    q.wait_for_timeout(1500)
    check(
        "twenty rows removed together go at once and stay gone",
        n == 980 and q.evaluate(ids) == d.truth()["rows"] and len(d.truth()["rows"]) == 980,
        (n, len(d.truth()["rows"])),
    )
    d.chaos(delay=200, refuse=3)
    before = q.evaluate(ids)
    q.evaluate("()=>[...document.querySelectorAll('#rows [aria-label^=Remove]')].slice(3,12).forEach(x=>x.click())")
    q.wait_for_timeout(1500)
    check(
        "when one in three is refused, only those come back, in place",
        q.evaluate(ids) == d.truth()["rows"] and len(before) - len(q.evaluate(ids)) == 6,
        (len(before), len(q.evaluate(ids)), len(d.truth()["rows"])),
    )


def sale(d):
    def html(who):
        return d.ask("/sale/mug", cookie=f"name={who}; may={'costs' if who == 'cy' else 'edit'}")

    a, b = html("ada"), html("cy")
    check(
        "a shared page is the same for everyone, so one copy can be kept",
        a.read() == b.read() and a.headers["cache-control"].startswith("public") and a.headers["set-cookie"] is None,
        a.headers.items(),
    )

    def ask(path, **headers):
        answer = d.ask(path, **headers)
        return answer.read().decode(), answer.headers

    holds = re.search(r'data-holds="([^"]*)"', ask("/stock", cookie="name=ada")[0])[1]
    one, h = ask("/sale/mug?_format=patch")
    other, _ = ask("/sale/mug?_format=patch", cookie="name=cy; may=costs; surface-zone=Asia/Tokyo", surface_holds=holds)
    check(
        "so is its patch, whoever asks and whatever their page holds",
        one == other and h["cache-control"].startswith("public") and h["set-cookie"] is None,
        h.items(),
    )
    check(
        "and a patch for one person is kept by no cache but their own",
        ask("/stock?_format=patch", cookie="name=ada")[1]["cache-control"].startswith("private"),
    )
    q, cy = d.person(), d.person("cy")
    got = []
    q.on("request", lambda r: "/yours" in r.url and got.append(r.method))
    d.chaos(delay=250)
    q.goto("/sale/mug", wait_until="domcontentloaded")
    early = q.inner_text("#yours")
    cy.goto("/sale/mug")
    shift = q.locator("nav[aria-label=More]").bounding_box()["y"]
    q.wait_for_selector("#yours >> text=Hello Ada")
    cy.wait_for_selector("#yours >> text=10% off")
    q.wait_for_timeout(300)
    check(
        "what is theirs arrives after, once, without moving the page",
        "Hello" not in early
        and "Hello Ada" in q.inner_text("#yours")
        and "10% off" in cy.inner_text("#yours")
        and got == ["GET"]
        and abs(shift - q.locator("nav[aria-label=More]").bounding_box()["y"]) < 1,
        (early, got, shift, q.locator("nav[aria-label=More]").bounding_box()["y"]),
    )
    f = q.locator("[name=mug]")
    f.focus()
    q.keyboard.press("ArrowUp")
    q.wait_for_function("()=>document.querySelector('[name=mug]').value==='1'")
    now = f.evaluate(
        "f=>{for(let i=0;i<6;i++)f.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowUp',bubbles:true,cancelable:true}));return f.value}"
    )
    q.wait_for_timeout(1300)
    check(
        "seven quick steps count in the field at once, and the sum follows from the server",
        now == "7" and f.input_value() == "7" and "$294.00" in q.inner_text("#yours") and len(got) <= 4,
        (now, f.input_value(), q.inner_text("#yours"), got),
    )
    q.bring_to_front()
    write(f, "60")
    q.keyboard.press("Tab")
    q.wait_for_timeout(1300)
    write(f, "60")
    q.keyboard.press("Tab")
    q.wait_for_timeout(1300)
    check(
        "a field goes back to what there is, even when the answer is that nothing has changed",
        f.input_value() == "40" and f.evaluate("e=>e.defaultValue") == "40",
        f.input_value(),
    )
    q.click("text=See the bowl")
    q.wait_for_timeout(900)
    check(
        "moving to another shared page keeps what is theirs right",
        q.url.endswith("/bowl") and "Hello Ada" in q.inner_text("#yours") and q.input_value("[name=mug]") == "40",
        q.inner_text("main"),
    )
    d.chaos()
    for name in ("ada", "cy"):
        d.ask("/yours", urlencode({"mug": 0, "bowl": 0}).encode(), cookie=f"name={name}; may=edit")
    m = d.person()
    m.goto("/sale/mug")
    m.hover("h1")
    m.wait_for_timeout(300)
    bowls = d.ask("/sale/bowl").read().decode()
    m.evaluate(
        "()=>{const real=fetch;window.fetch=async(url,how)=>{const answer=await real(url,how);if(String(url).includes('/sale/bowl'))await new Promise((r)=>setTimeout(r,700));return answer}}"
    )
    m.click("text=See the bowl")
    m.wait_for_timeout(200)
    d.ask("/yours", urlencode({"mug": 3, "bowl": 0}).encode(), cookie="name=zed; may=edit")
    m.wait_for_selector("h1 >> text=bowl")
    m.wait_for_timeout(300)
    check("news of one page is not shown on the next", m.inner_text("#stock") in bowls, m.inner_text("#stock"))
    m = d.person()
    m.goto("/sale/mug")
    m.hover("h1")
    m.wait_for_timeout(300)
    m.evaluate("()=>{const real=requestAnimationFrame;window.requestAnimationFrame=(f)=>setTimeout(()=>real(f),900)}")
    d.ask("/yours", urlencode({"mug": 5, "bowl": 0}).encode(), cookie="name=zed; may=edit")
    m.wait_for_timeout(200)
    m.click("text=See the bowl")
    m.wait_for_selector("h1 >> text=bowl")
    m.wait_for_timeout(1200)
    check("nor is news that was still waiting to be shown", m.inner_text("#stock") in bowls, m.inner_text("#stock"))


ROWS = "()=>[...document.querySelectorAll('#entries li')].map(x=>+x.id.slice(6))"


def stock(d):
    q, bo = d.person(), d.person("bo")
    LEFT = "n=>document.querySelector(`#goods [data-key='${n}'] strong`).textContent"

    def shows(x, n, v):
        x.wait_for_function("([n,v])=>document.querySelector(`#goods [data-key='${n}'] strong`)?.textContent===v", arg=[n, v])

    for x in (q, bo):
        x.goto("/stock")
    bo.wait_for_timeout(500)
    bo.evaluate(
        "()=>{window.kept=document.querySelector(\"#goods [data-key='5']\");kept.mine=1;window.main=document.querySelector('main').firstElementChild}"
    )
    asked = []
    bo.on("request", lambda r: asked.append(r.url))
    q.focus("#goods [data-key='0'] button")
    front(q)
    q.keyboard.press("Enter")
    shows(bo, 0, "39")
    shows(q, 0, "39")
    check(
        "a take shows for whoever took it, with the focus where it was",
        "Tide mug" in q.inner_text("#picked") and q.evaluate("document.activeElement.getAttribute('aria-label')") == "Take Tide mug",
        q.evaluate("document.activeElement.outerHTML"),
    )
    check(
        "and for someone else with the page open, who asks for nothing",
        not asked and "Tide mug" not in bo.inner_text("#picked") and "Ada" in bo.inner_text("#moves"),
        asked,
    )
    check("what did not change is left as it is", bo.evaluate("()=>kept.isConnected&&kept.mine===1&&main.isConnected"))
    bo.click("#sidebar >> text=Thread")
    bo.wait_for_selector("main form")
    bo.wait_for_timeout(400)
    q.click("#goods [data-key='1'] button")
    shows(q, 1, "39")
    bo.click("#sidebar >> text=Stock")
    bo.wait_for_selector("#goods")
    check("coming back shows what changed while away", bo.evaluate(LEFT, 1) == "39")
    q.click("#goods [data-key='2'] button")
    shows(bo, 2, "39")
    check("and it is told of changes again", True)
    late = d.person("cy")
    late.goto("/sheet")
    late.click("#sidebar >> text=Stock")
    late.wait_for_selector("#goods")
    late.wait_for_timeout(1500)
    q.click("#goods [data-key='6'] button")
    shows(late, 6, "39")
    check(
        "someone who came from a page that is not live is told too",
        late.evaluate("()=>document.querySelectorAll('[data-island=\"@surface/follow\"]').length") == 1,
    )
    for x in (q, bo):
        x.evaluate("n=>{for(let i=0;i<n;i++)document.querySelector(\"#goods [data-key='3'] button\").click()}", 3)
    d.settle(q)
    q.wait_for_timeout(1200)
    a, b = q.evaluate(LEFT, 3), bo.evaluate(LEFT, 3)
    check("two people pressing at once agree on what is left", a == b and int(a) < 40, (a, b))
    if NAME != "firefox":
        c = d.person("cy", java_script_enabled=False)
        c.goto("/stock")
        with c.expect_navigation():
            c.click("#goods [data-key='4'] button")
        check(
            "with no script a take is a page",
            "/stock" in c.url
            and "Enamel" not in c.inner_text("#picked")
            and "Oak board" in c.inner_text("#picked")
            and "39" in c.inner_text("#goods [data-key='4']"),
            c.url,
        )


def ledger(d):
    q = d.person()

    def n():
        return q.locator("#entries li").count()

    wait = q.wait_for_timeout

    def many(k, t=5000):
        return q.wait_for_function("k=>document.querySelectorAll('#entries li').length>=k", arg=k, timeout=t)

    got = "()=>!!document.querySelector('#totals:not(:has(.late_coming)) dl')"
    low = "()=>{const s=document.querySelector('.page_body');s.scrollTop=s.scrollHeight}"
    q.add_init_script(
        "window.moved=0;if(PerformanceObserver.supportedEntryTypes.includes('layout-shift'))new PerformanceObserver(l=>{for(const e of l.getEntries())moved+=e.value}).observe({type:'layout-shift',buffered:true})"
    )
    slow = []
    q.route("**/ledger/totals*", slow.append)
    at = time.time()
    q.goto("/ledger")
    y = q.locator("#entries").bounding_box()["y"]
    ready = (time.time() - at) * 1000
    check(
        "the page is there before the slow part of it",
        n() == 100 and q.locator("#totals .late_coming").is_visible() and not q.evaluate(got),
        ready,
    )
    print(f"   page in {ready:.0f} ms, its totals take 700 or more")
    slow[0].continue_()
    q.unroute("**/ledger/totals*")
    q.wait_for_function(got)
    check(
        "the slow part arrives by itself, and adds up a million entries",
        "1,000,000 entries" in q.inner_text("#totals"),
        q.inner_text("#totals"),
    )
    wait(100)
    check(
        "and nothing moves when it does",
        q.locator("#entries").bounding_box()["y"] == y and q.evaluate("()=>moved") < 0.01,
        (y, q.locator("#entries").bounding_box()["y"], q.evaluate("()=>moved")),
    )
    check("nothing more is loaded until it is wanted", n() == 100 and "?" not in q.url, (n(), q.url))
    for k in (200, 300, 400):
        q.evaluate(low)
        many(k)
    wait(300)
    ids = q.evaluate(ROWS)
    check(
        "rows come as the end draws near, in order, none twice and none missing",
        ids == list(range(ids[0], ids[0] - len(ids), -1)),
        len(ids),
    )
    q.evaluate("()=>document.querySelectorAll('#entries li')[250].scrollIntoView()")
    q.click('nav a[href="/desk"]')
    q.wait_for_selector(".desk_cells")
    q.go_back()
    many(len(ids))
    check("going back brings the whole list again", q.evaluate(ROWS) == ids, n())

    d.chaos(refuse=1)
    q.goto("/ledger")
    q.wait_for_selector("#totals[data-state=failed]")
    check(
        "a slow part that fails says so, and offers another try",
        q.locator("#totals .late_failed").is_visible() and not q.locator("#totals .late_coming").is_visible(),
    )
    q.evaluate(low)
    q.wait_for_selector("#entries-more [data-state=failed]")
    check("and a list that cannot go on keeps what it has", n() == 100)
    d.chaos()
    q.click("#totals [data-again]")
    q.wait_for_function(got)
    front(q)
    q.focus("#entries-more [data-again]")
    q.keyboard.press("Enter")
    many(200)
    wait(200)
    check("pressing again brings both", q.url.endswith("shown=200"), q.url)
    wait(300)
    first = q.evaluate("()=>document.activeElement.id")
    check("focus goes to the first new row", first == f"entry-{q.evaluate(ROWS)[100]}", first)

    q.goto("/ledger")
    q.wait_for_function(got)
    q.click("text=Filter")
    q.hover("[name=kind][value=fee]")
    wait(300)
    d.chaos(delay=900)
    q.evaluate(low)
    wait(100)
    q.check("[name=kind][value=fee]")
    q.wait_for_function("()=>[...document.querySelectorAll('#entries .entry_kind')].every(k=>k.textContent==='Fee')")
    wait(1500)
    kinds = set(q.locator("#entries .entry_kind").all_text_contents())
    check("rows asked for before a filter do not land after it", kinds == {"Fee"} and "kind=fee" in q.url, (kinds, q.url))
    q.wait_for_function(got)
    check("and the totals follow the filter", "Fee" in q.inner_text("#totals"))
    q.goto("/ledger")
    wait(150)
    q.click('nav a[href="/desk"]')
    q.wait_for_selector(".desk_cells")
    wait(1200)
    check("leaving before the slow part comes leaves nothing behind", q.locator("#totals").count() == 0)
    d.chaos()
    q.goto("/ledger?shown=2000")
    q.evaluate(low)
    wait(300)
    end = q.locator("#entries-more a")
    check("a list stops growing, and goes on as a page", n() == 2000, n())
    last = q.evaluate(ROWS)[-1]
    first = q.evaluate(ROWS)[0]
    end.click()
    q.wait_for_function("was=>+document.querySelector('#entries li').id.slice(6)!==was", arg=first)
    first = q.evaluate(ROWS)[0]
    check("which starts where it left off", first == last - 1 and "begin=" in q.url, (last, first, q.url))

    if NAME == "firefox":
        return
    q = d.page(java_script_enabled=False)
    q.goto("/ledger")
    with q.expect_navigation():
        q.click("text=Show more")
    check("with no script there is a link to more", q.locator("#entries li").count() == 200 and "shown=200" in q.url, q.url)
    check("and no placeholder that never goes away", not q.locator("#totals .late_coming").is_visible())
    q.click("#totals noscript a")
    check("and one to the slow part", "1,000,000 entries" in q.inner_text("#totals"))


def dates(d):
    q = d.person()
    wait = q.wait_for_timeout

    def day(x):
        return q.locator(f'ui-date-range button[value="{x}"]')

    def on():
        return q.evaluate("()=>document.activeElement.value")

    def ends():
        return [q.input_value("[name=from]"), q.input_value("[name=to]")]

    def picked():
        return q.locator("ui-date-range td[aria-selected=true]").count()

    q.goto("/ledger?from=2026-05-04&to=2026-05-08")
    q.click("text=Filter")
    q.wait_for_selector("ui-date-range button[value]")
    check(
        "the calendar opens on the days that are picked", picked() == 2 and q.locator("ui-date-range td[data-in]").count() == 5, (picked(),)
    )
    check(
        "each day has a name that says it whole",
        all(w in day("2026-05-04").get_attribute("aria-label") for w in ("Monday", "4", "May", "2026")),
        day("2026-05-04").get_attribute("aria-label"),
    )
    check("only one day is in the tab order", q.locator('ui-date-range button[value][tabindex="0"]').count() == 1)
    front(q)
    day("2026-05-04").focus()
    seen = []
    for k in ("ArrowRight", "ArrowDown", "Home", "End", "PageDown", "Shift+PageDown", "Shift+PageUp", "PageUp", "ArrowUp", "ArrowLeft"):
        q.keyboard.press(k)
        seen.append(on())
    check(
        "arrows, Home, End and the page keys move as a calendar does",
        seen
        == [
            "2026-05-05",
            "2026-05-12",
            "2026-05-11",
            "2026-05-17",
            "2026-06-17",
            "2027-06-17",
            "2026-06-17",
            "2026-05-17",
            "2026-05-10",
            "2026-05-09",
        ],
        seen,
    )
    front(q)
    day("2026-05-31").focus()
    q.keyboard.press("PageDown")
    check("a month on from the 31st is the end of a shorter month", on() == "2026-06-30", on())
    q.keyboard.press("Enter")
    check("one day alone changes nothing yet", ends() == ["2026-05-04", "2026-05-08"], ends())
    q.keyboard.press("Escape")
    check(
        "and Escape lets it go without closing the filter",
        q.locator("ui-date-range").is_visible() and q.locator("ui-date-range td[data-in]").count() == 0,
    )
    front(q)
    q.keyboard.press("Enter")
    [q.keyboard.press("ArrowLeft") for _ in range(5)]
    q.keyboard.press("Enter")
    q.wait_for_url("**from=2026-06-25&to=2026-06-30*")
    check("two days picked backwards come out in order, and filter the list", ends() == ["2026-06-25", "2026-06-30"], ends())
    wait(500)
    check("focus stays on the day through the answer", on() == "2026-06-25", on())
    front(q)
    q.fill("[name=from]", "2026-03-02")
    q.locator("[name=from]").press("Tab")
    wait(500)
    check(
        "typing in a field turns the calendar to it",
        day("2026-03-02").count() == 1 and q.locator("ui-date-range td[data-in]").count() > 20,
        q.inner_text("ui-date-range strong"),
    )
    q.evaluate("document.documentElement.dir='rtl'")
    day("2026-03-02").focus()
    q.keyboard.press("ArrowLeft")
    check("right to left, the left arrow goes on a day", on() == "2026-03-03", on())


SECTIONS = {
    "ledger": ledger,
    "dates": dates,
    "board": board,
    "crowd": crowd,
    "thread": thread,
    "desk": desk,
    "table": table,
    "sale": sale,
    "stock": stock,
}


def whole(name):
    def run(crowd):
        SECTIONS[name](crowd)
        errors = faults(crowd.errors, *OFFLINE, "Failed to load resource", " answered 503")
        check(f"no page error in {name}", not errors, errors[:3])

    return run


if __name__ == "__main__":
    suite("pressure", {name: on_a_server(whole(name), Crowd) for name in SECTIONS}, "every page holds")
