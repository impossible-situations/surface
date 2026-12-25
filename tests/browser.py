import json
import random
import re
import time

from engine import NAME, OFFLINE, clipboard, faults, phone, stopped, write
from harness import check, on_a_server, skipped, suite

R = random.Random(7)
W = ["", "iss", " sub ", "tier", 'a<b&"c"', "store.code", "\u00a0iss", "ünï"]


def rid():
    return str(R.randrange(12))


def uniq(f, n):
    s = {}
    for _ in range(R.randrange(n)):
        x = f()
        s[x["id"]] = x
    return list(s.values())


def pair():
    return {"id": rid(), "key": R.choice(W), "value": R.choice(W)}


def rule():
    return dict(
        id=rid(),
        claim=R.choice(W),
        kind=R.choice(["const", "from", "from_map"]),
        value=R.choice(W),
        **{"from": R.choice(W)},
        pairs=uniq(pair, 4),
    )


G = ["authorization_code", "refresh_token", "client_credentials"]


def client():
    return {
        "title": "Reader portal",
        "reserved": ["iss", "sub"],
        "grant_types": G,
        "draft": {
            "name": R.choice(W),
            "public": R.random() < 0.5,
            "auth": R.choice(["client_secret_basic", "private_key_jwt"]),
            "grants": [g for g in G if R.random() < 0.5],
            "id_token_on_refresh": R.random() < 0.5,
            "rules": uniq(rule, 6),
            "error": R.choice(["", "No"]),
        },
    }


def build():
    return {"id": rid(), "service": R.choice(W), "version": "1", "change": "", "config": R.random() < 0.5}


def ship():
    return {
        "title": "New ship",
        "zone": "Sydney",
        "ship": {
            "zone": "Australia/Sydney",
            "placement": R.choice(["test", "live_north", "live_south"]),
            "reason": R.choice(W),
            "scheduled": R.random() < 0.5,
            "at": "",
            "builds": uniq(build, 7),
            "error": R.choice(["", "No"]),
        },
    }


NORM = """(root)=>{const f=n=>{if(n.nodeType===3)return n.data;if(n.nodeType!==1)return '';if(n.localName==='template'||n.localName==='script')return '';
 const a=[...n.attributes].filter(x=>!['value','checked','selected','data-l','data-unsaved','data-island','data-load'].includes(x.name)).map(x=>x.name+'='+x.value).sort().join('|');
 const p=n.localName==='input'?(n.type==='checkbox'?'c'+n.checked:'v'+n.value):n.localName==='select'||n.localName==='textarea'?'v'+n.value:'';
 return '<'+n.localName+' '+a+' '+p+'>'+(n.localName==='textarea'?[]:[...n.childNodes]).map(f).filter(Boolean).join('')+'</>'};return f(root)}"""


def loaded(page):
    names = []
    page.on("request", lambda r: r.url.endswith(".js") and names.append(r.url.split("/")[-1].split(".")[0]))
    return names


def fresh(app, path):
    page = app.page()
    page.goto(path)
    page.wait_for_timeout(500)
    return page


def late(page, name):
    page.route(f"**/assets/{name}.*.js", lambda r: (time.sleep(0.4), r.continue_()))


def saved(app, name):
    return [x["key"] for x in app.json("/log") if "client" in x and x["client"]["name"] == name]


def parity(app, which):
    pg = app.watched()
    make = {"client": client, "ship-live": ship}[which]
    n = 150
    miss = 0
    first = ""
    drawn = app.page()
    pg.goto("/" + which.replace("-", "/"))
    pg.wait_for_timeout(200)
    pg.evaluate("()=>import('@surface/core').then(m=>{window.L=m})")
    for _ in range(n):
        html = app.ask(f"/render/{which}", json.dumps(make()).encode()).read().decode()
        pg.evaluate(
            """([sy])=>{const el=document.querySelector('[data-live]');L.views.get(el)(sy)}""",
            [html.split('<script type="application/json">')[1].split("</script>")[0].replace("&lt;", "<")],
        )
        got = pg.evaluate(NORM.replace("(root)=>{", '()=>{const root=document.querySelector("[data-live]");'))
        drawn.set_content("<!doctype html><body>" + html)
        want = drawn.evaluate(NORM.replace("(root)=>{", '()=>{const root=document.querySelector("[data-live]");'))
        if got != want:
            miss += 1
            if not first:
                k = next((i for i, (a, c) in enumerate(zip(got, want, strict=False)) if a != c), 0)
                first = f"\n GOT {got[max(0, k - 80) : k + 120]}\nWANT {want[max(0, k - 80) : k + 120]}"
    drawn.close()
    check(f"parity {which}: browser reaches the server's DOM for {n} random states", miss == 0, f"{miss} differ {first}")


def forms(app):
    pg = app.watched()
    pg.goto("/client")
    pg.wait_for_timeout(200)
    pg.click("text=Add claim rule")
    pg.locator(".client_rule").nth(2).locator("input").first.type("iss")
    check(
        "typed claim shows its warning in the browser", pg.locator(".client_rule").nth(2).locator("[role=alert].field_error").count() == 1
    )
    check("caret stays in the field while rows update", pg.evaluate("document.activeElement.value") == "iss")
    pg.locator(".client_rule").nth(2).locator("select").select_option("from_map")
    pg.locator(".client_rule").nth(2).locator("text=Add mapping").click()
    pg.check("input[value=client_credentials]")
    pg.check("input[name=public]")
    stopped(pg, 'nav a[href="/ship"]')
    check("leaving with changes asks first", pg.locator("dialog[data-leave]").evaluate("d=>d.open") and "/client" in pg.url)
    pg.click("text=Stay")
    pg.fill("input[name=name]", "taken")
    pg.evaluate('window.__same=document.querySelector("#client")')
    pg.locator("input[name=name]").press("Enter")
    pg.wait_for_timeout(250)
    check(
        "a refusal keeps the DOM, the focus and what was typed",
        pg.locator("main .alert_root").inner_text().startswith("That name")
        and pg.evaluate('window.__same===document.querySelector("#client")&&document.activeElement.name==="name"')
        and pg.locator(".client_rule").count() == 3,
    )
    pg.fill("input[name=name]", "slow")
    pg.evaluate('()=>{const b=document.querySelector("main button[type=submit]");b.click();b.click();b.click()}')
    pg.wait_for_timeout(100)
    st = pg.get_attribute("#client", "data-state")
    pg.wait_for_timeout(700)
    last = [x for x in app.json("/log") if "client" in x][-1]["client"]
    check("three presses send one request, marked pending", st == "pending" and len(saved(app, "slow")) == 1)
    check(
        "the posted form decodes to the typed draft",
        last["public"]
        and last["rules"][2]["claim"] == "iss"
        and last["rules"][2]["kind"] == "from_map"
        and len(last["rules"][2]["pairs"]) == 1
        and last["rules"][1]["pairs"][0]["key"] == "a",
        json.dumps(last),
    )
    check(
        "saving clears unsaved and shows a toast",
        pg.get_attribute("#client", "data-unsaved") == "" and pg.locator("[data-toasts] output").count() == 1,
        repr(pg.get_attribute("#client", "data-unsaved")),
    )
    check(
        "the new row takes the server's id",
        pg.locator(".client_rule").nth(2).locator("input").first.get_attribute("name") == "rules[102].claim",
    )
    pg.fill("input[name=name]", "offline")
    pg.context.set_offline(True)
    pg.click("main button[type=submit]")
    pg.wait_for_timeout(200)
    check(
        "a lost request says so and keeps the form",
        pg.locator("[data-toasts]").inner_text().count("did not go through") == 1
        and pg.input_value("input[name=name]") == "offline"
        and pg.get_attribute("#client", "data-state") is None,
    )
    keys = []
    pg.on("request", lambda r: keys.append(r.headers.get("idempotency-key")) if r.method == "POST" else None)
    pg.click("main button[type=submit]")
    pg.wait_for_timeout(100)
    pg.context.set_offline(False)
    pg.click("main button[type=submit]")
    pg.wait_for_timeout(300)
    check("a retry of the same body carries the same key", len(keys) == 2 and keys[0] == keys[1] and keys[0], str(keys))

    pg.fill("input[name=name]", "once")
    for status, of in ((502, None), (500, None), (503, "another")):
        before = len(saved(app, "once"))
        pg.evaluate(
            """([status,of])=>{window.__here=1;const real=fetch;window.fetch=async(...asked)=>{window.fetch=real;await real(...asked);return new Response('',{status,headers:of?{'surface-build':of}:{}})}}""",
            [status, of],
        )
        pg.click("main button[type=submit]")
        pg.wait_for_timeout(400)
        check(
            f"a {status} in place of a saved answer is not sent again" + (" by another release" if of else ""),
            len(saved(app, "once")) == before + 1 and pg.evaluate("window.__here") == 1 and pg.input_value("input[name=name]") == "once",
            str(saved(app, "once")),
        )
    pg.click("main button[type=submit]")
    pg.wait_for_timeout(300)
    check("and the next press carries the same key", len(set(saved(app, "once"))) == 1 and saved(app, "once")[0], str(saved(app, "once")))
    pg.fill("input[name=name]", "by Enter")
    pg.evaluate("document.querySelector('#client').requestSubmit()")
    pg.wait_for_timeout(300)
    check("a save that no button made clears unsaved too", pg.get_attribute("#client", "data-unsaved") == "")
    pg.evaluate("window.__doc=1")
    pg.click('nav a[href="/ship"]')
    pg.wait_for_selector("#ship")
    pg.wait_for_timeout(100)
    check(
        "a link swaps main without a load",
        pg.evaluate("window.__doc===1") and pg.url.endswith("/ship") and pg.title() == "Ship" and pg.locator("#ship").count() == 1,
        str(
            (
                pg.evaluate("window.__doc"),
                pg.url,
                pg.title(),
                pg.locator("#ship").count(),
                pg.locator("dialog[data-leave]").evaluate("d=>d.open"),
                pg.get_attribute("main form", "data-unsaved"),
            )
        ),
    )
    pg.go_back()
    pg.wait_for_timeout(700)
    check("back returns to the last page, connected", pg.url.split("#")[0].endswith("/client") and pg.evaluate("window.__doc===1"), pg.url)
    n0 = pg.locator(".client_rule").count()
    pg.click("text=Add claim rule")
    check("a swapped-in view is live", pg.locator(".client_rule").count() == n0 + 1)
    pg.click("button[type=reset]")
    check(
        "discard restores the saved state", pg.locator(".client_rule").count() == n0 and pg.get_attribute("#client", "data-unsaved") == ""
    )
    pg.evaluate("delete Element.prototype.moveBefore")
    pg.click('nav a[href="/ship"]')
    pg.wait_for_timeout(250)
    pg.locator("[data-builds] li").nth(1).locator("button").first.focus()
    pg.keyboard.press("Enter")
    pg.wait_for_timeout(50)
    check(
        "without moveBefore, reordering still keeps focus",
        (pg.evaluate("document.activeElement.ariaLabel") or "").startswith("Move")
        and pg.evaluate("document.activeElement.ariaLabel").endswith("up"),
    )
    check(
        "no page error in the forms",
        not faults(app.errors, *OFFLINE, "422", "500", "502", "503"),
        app.errors[:4],
    )


def rollout(app):
    pg = app.watched()
    pg.goto("/ship")
    pg.wait_for_timeout(400)
    pg.locator("[data-builds] li").first.locator("button").nth(1).click()
    slow = app.page()
    slow.route("**/ship/draft*", lambda r: (slow.wait_for_timeout(500), r.continue_()))
    slow.goto("/ship")
    slow.wait_for_timeout(400)
    slow.locator("[data-builds] li").first.locator("button").nth(1).click(no_wait_after=True)
    stopped(slow, 'nav a[href="/rollout"]')

    def asked():
        return slow.locator("dialog[data-leave]").count() == 1 and slow.locator("dialog[data-leave]").evaluate("d=>d.open")

    soon = asked()
    slow.wait_for_timeout(700)
    check("a new order counts as unsaved before its answer arrives, and the question stays", soon and asked(), str((soon, slow.url)))
    slow.close()
    stopped(pg, 'nav a[href="/rollout"]')
    pg.click("button[value=leave]")
    pg.wait_for_timeout(300)
    pg.locator("details").nth(1).locator("summary").click()
    pg.locator("textarea").fill("Half a rea")
    pg.locator("textarea").focus()
    note = pg.locator("details p").nth(1).inner_text()
    pg.wait_for_timeout(2600)
    check(
        "a refresh keeps the open details, the typed text and focus",
        pg.locator("details").nth(1).evaluate("d=>d.open")
        and pg.input_value("textarea") == "Half a rea"
        and pg.evaluate("document.activeElement.localName") == "textarea"
        and pg.locator("details p").nth(1).inner_text() != note,
    )
    copied = clipboard(pg.context, pg)
    pg.click("text=Copy status")
    pg.wait_for_timeout(100)
    check(
        "an island runs the act its markup names",
        pg.locator("[data-part=said]").inner_text() == "Copied" and pg.evaluate(copied).startswith("Wave"),
    )
    pg.locator("main [data-part=input]").fill("g")
    pg.keyboard.press("Enter")
    pg.wait_for_timeout(1700)
    check(
        "a refresh leaves what the behaviour added",
        pg.get_attribute("main [data-part=input]", "role") == "combobox" and pg.input_value("main [data-part=input]") == "gateway",
    )
    pg.click("text=Copy status")
    pg.wait_for_timeout(100)
    check("an island still works after patches replace its parts", pg.evaluate(copied) == pg.locator("[data-part=source]").inner_text())
    pg.wait_for_timeout(4000)
    pg.evaluate("()=>{const real=fetch;window.said=[];window.fetch=async(...a)=>{const r=await real(...a);said.push(r.status);return r}}")
    pg.wait_for_timeout(1500)
    st = pg.evaluate("said")
    check("an unchanged page answers 304", st and set(st) == {304}, str(st))
    check("no policy violation and no page error", not faults(app.errors), app.errors[:4])


def policy(app):
    pg = app.watched()
    q = app.page()
    q.route("**/assets/live.*.js", lambda r: (time.sleep(0.6), r.continue_()))
    q.goto("/client", wait_until="commit")
    q.wait_for_selector(".client_rule")
    q.locator(".client_rule").first.locator("input").first.fill("sub")
    q.wait_for_timeout(1300)
    check(
        "what is typed before the module loads is kept and answered",
        q.locator(".client_rule").first.locator("[role=alert].field_error").count() == 1
        and q.locator(".client_rule").first.locator("input").first.input_value() == "sub",
    )
    q.context.close()
    if not skipped("with no script the form posts and the refusal renders"):
        q = app.page(java_script_enabled=False)
        q.goto("/client")
        q.fill("input[name=name]", "taken")
        q.click("main button[data-kind=primary]")
        check(
            "with no script the form posts and the refusal renders",
            q.locator("main .alert_root").inner_text().startswith("That name") and q.locator(".client_rule").count() >= 2,
        )
        q.context.close()
    check("no policy violation and no page error", not faults(app.errors), app.errors[:4])
    pg.goto("/client")
    pg.wait_for_timeout(300)
    check(
        "a utility outranks the component it sits on",
        pg.evaluate("getComputedStyle(document.querySelector('.client_rule')).display") == "grid",
    )
    r = pg.evaluate("""async()=>{const {served}=await import('@surface/core');const {apply}=await import('@surface/patch');
      const x=document.createElement('div');x.id='lanes';document.querySelector('main').append(x);apply('<template data-region="lanes"><div id="lanes"><ul><li id="l1">one</li><li id="l2">two</li><li id="l3">three</li></ul></div></template>');served.set(x,x.cloneNode(true));x.querySelector('#l1').textContent='mine';
      const say=(two)=>apply(`<template data-region="lanes"><div id="lanes"><ul><li id="l1" data-same></li><li id="l2">${two}</li><li id="l3" data-same></li></ul></div></template>`);
      say('two again');const once=[...x.querySelectorAll('li')].map(l=>l.textContent).join();say('and again');const twice=[...x.querySelectorAll('li')].map(l=>l.textContent).join();x.remove();return [once,twice]}""")
    check("rows an answer leaves out stay in what a script has changed", r == ["mine,two again,three", "mine,and again,three"], str(r))
    r = pg.evaluate("""async()=>{const seen=[];addEventListener('securitypolicyviolation',e=>seen.push(e.effectiveDirective));const w=()=>new Promise(r=>setTimeout(r,150));const o={};
      const T=(await import('@surface/patch'));const d=document.querySelector('main');
      T.apply('<template data-region="probe"></template>');
      const x=document.createElement('p');x.id='probe';d.append(x);
      T.apply('<template data-region="probe"><p id="probe"><b id="in" style="opacity:.5" onclick="window.h=1">p</b><svg width="100" height="10"><rect id="bar" width="40" height="10"/></svg></p></template>');
      const y=document.getElementById('in');o.styleAttr=getComputedStyle(y).opacity;y.click();o.handler=window.h??null;o.svg=document.getElementById('bar').getBBox().width;
      y.style.setProperty('opacity','.25');o.cssom=getComputedStyle(y).opacity;
      const add=(f)=>{const s=document.createElement('script');f(s);document.head.append(s)};
      try{add(s=>{s.src=(window.TT??=trustedTypes.createPolicy('surface2',{createScriptURL:v=>v})).createScriptURL('/loose.js')})}catch(e){o.secondPolicy=e.name}
      o.loose0=await import('/loose.js').then(()=>1,()=>'refused');
      const st=document.createElement('style');st.textContent='main{opacity:.1}';document.head.append(st);await w();o.styleTag=getComputedStyle(d).opacity;o.seen=[...new Set(seen)].sort();return o}""")
    check(
        "inline style, handler, style tag and a script outside /assets/ are refused",
        r["styleAttr"] == "1"
        and r["handler"] is None
        and r["styleTag"] == "1"
        and r["loose0"] == "refused"
        and r["secondPolicy"] == "TypeError",
    )


def shell(app):
    pg = app.watched()
    pg.goto("/services")
    pg.wait_for_timeout(300)

    def wait(n=350):
        return pg.wait_for_timeout(n)

    def active():
        return pg.evaluate("document.activeElement.textContent.trim()||document.activeElement.ariaLabel")

    def row(n):
        return pg.locator("tr", has_text=n)

    pg.evaluate(
        "()=>{window.turns=0;const f=Document.prototype.startViewTransition;if(f)Document.prototype.startViewTransition=function(c){window.turns++;return f.call(this,c)}}"
    )
    pg.click("text=gateway")
    wait()
    check(
        "a row opens its panel in place, with a transition",
        pg.url.endswith("/services/gateway")
        and pg.locator("aside.panel_root h2").inner_text() == "gateway"
        and pg.evaluate("window.turns===+('startViewTransition' in Document.prototype)"),
        str((pg.url, pg.evaluate("window.turns"), pg.locator("aside.panel_root h2").all_inner_texts())),
    )
    row("orders").click(button="right", position={"x": 300, "y": 20})
    wait()
    check("a quick right click asks for its own row", pg.get_attribute("#row-menu", "aria-label") == "Actions for orders")
    pg.goto("/services/identity")
    pg.wait_for_timeout(300)
    pg.click(".panel_root button[command=show-modal]")
    wait()
    pg.locator(".panel_root dialog textarea").fill("Ready")
    pg.click(".panel_root dialog button[type=submit]")
    wait(500)
    check(
        "a saved dialog closes and the page shows the result",
        not pg.locator("dialog[open]").count()
        and row("identity").locator(".track_root").get_attribute("data-stage") == "live"
        and row("identity").locator(".track_live").inner_text() == "26.52.1",
    )
    pg.goto("/services")
    pg.wait_for_timeout(300)
    h0 = pg.evaluate("history.length")
    pg.locator(".services_query").press_sequentially("pay", delay=60)
    wait(400)
    check(
        "filtering keeps focus and adds no history",
        pg.locator("tbody tr").count() == 2
        and pg.input_value(".services_query") == "pay"
        and pg.evaluate("document.activeElement.name") == "q"
        and pg.evaluate("history.length") == h0
        and pg.url.endswith("q=pay"),
        str((pg.locator("tbody tr").count(), pg.input_value(".services_query"), active(), h0, pg.evaluate("history.length"))),
    )
    pg.keyboard.press("Control+k")
    wait()
    pg.keyboard.type("find")
    pg.keyboard.press("Enter")
    wait(500)
    check("the palette goes to a page from the keyboard", pg.url.endswith("/findings") and not pg.locator("dialog[open]").count(), pg.url)
    pg.keyboard.press("Control+b")
    wait(500)
    w = pg.locator("#sidebar").bounding_box()["width"]
    pg.reload()
    check(
        "a collapsed sidebar is collapsed in the first bytes",
        w < 60
        and pg.evaluate("document.documentElement.hasAttribute('data-rail')")
        and pg.locator("#sidebar").bounding_box()["width"] < 60,
    )
    pg.wait_for_timeout(200)
    pg.keyboard.press("Control+b")


def shell_look(app):
    pg = app.watched()
    pg.goto("/ship/live")
    pg.wait_for_timeout(300)
    pg.evaluate(
        "()=>{window.moving=0;const see=()=>{moving=Math.max(moving,[...document.querySelectorAll('[data-builds] li')].filter(l=>l.getAnimations().length).length);requestAnimationFrame(see)};see()}"
    )
    pg.locator("[data-builds] li").first.locator("button").nth(1).click()
    pg.wait_for_timeout(400)
    check("a moved row animates from where it was", pg.evaluate("moving") > 0)
    if not skipped("less motion means none"):
        q = app.page(reduced_motion="reduce")
        q.goto("/ship/live")
        q.wait_for_timeout(300)
        q.evaluate(
            "()=>{window.turns=0;const f=Document.prototype.startViewTransition;if(f)Document.prototype.startViewTransition=function(c){window.turns++;return f.call(this,c)}}"
        )
        q.locator("[data-builds] li").first.locator("button").nth(1).click()
        still = q.evaluate("document.getAnimations().length")
        q.locator("main button[type=reset]").click()
        q.click('nav a[href="/services"]')
        q.wait_for_timeout(300)
        check(
            "less motion means none",
            still == 0
            and q.evaluate("window.turns") == 0
            and q.evaluate("getComputedStyle(document.querySelector('.track_next')).transitionDuration").replace("0s", "").strip(", ")
            == "",
            str(
                (
                    still,
                    q.evaluate("window.turns"),
                    q.evaluate("getComputedStyle(document.querySelector('.track_next')).transitionDuration"),
                )
            ),
        )
        q.context.close()


def parts(app):
    pg = app.watched()

    def wait(n=300):
        return pg.wait_for_timeout(n)

    def active():
        return pg.evaluate("document.activeElement.textContent.trim()||document.activeElement.ariaLabel")

    pg.goto("/services")
    wait()
    row = pg.locator("tr", has_text="orders")
    button = row.locator("[aria-haspopup=menu]")

    def edge(l):
        box = l.bounding_box()
        return box["x"] + box["width"]

    row.click(button="right", position={"x": 300, "y": 20})
    wait()
    pg.keyboard.press("Escape")
    wait()
    button.click()
    wait()
    check("a menu opens at its button after a right click elsewhere", abs(edge(pg.locator("#row-menu")) - edge(button)) < 12)
    pg.keyboard.press("Escape")
    wait()
    pg.click('button[aria-label="Robin, your account"]')
    wait()
    pg.keyboard.type("same as")
    check("typing with a space finds a menu item", active() == "Same as this device", active())
    pg.keyboard.press("Escape")
    wait()
    pg.keyboard.press("Control+k")
    wait()
    pg.keyboard.type("zzz")
    wait(100)
    pg.keyboard.press("Control+k")
    wait()
    pg.keyboard.press("Control+k")
    wait(600)
    held = pg.evaluate(
        "({typed:document.querySelector('#palette input').value,rows:document.querySelectorAll('#palette li:not([hidden])').length>1,open:document.querySelector('#palette').open})"
    )
    check("the palette opens empty again", held == {"typed": "", "rows": True, "open": True}, str(held))
    pg.keyboard.press("Escape")
    wait()

    def freeze(ms):
        return pg.evaluate("ms=>document.getAnimations().forEach(a=>{a.pause();a.currentTime=ms})", ms)

    def finish():
        return pg.evaluate("document.getAnimations().forEach(a=>a.finish())")

    stray = """[...document.querySelectorAll('#sidebar nav a')].flatMap(a=>[...a.querySelectorAll('span')].filter(s=>{const c=getComputedStyle(s);return s.textContent.trim()&&c.display!='contents'&&+c.opacity>.05&&s.getBoundingClientRect().right>document.querySelector('#sidebar').getBoundingClientRect().right+1&&c.position=='fixed'})).length"""
    heights = "[...document.querySelectorAll('#sidebar nav a')].map(a=>Math.round(a.getBoundingClientRect().height))"
    seen = []
    tall = []
    for _ in range(2):
        pg.click("ui-side-toggle button")
        wait(30)
        for ms in (20, 60, 120, 200):
            freeze(ms)
            seen.append(pg.evaluate(stray))
            tall += pg.evaluate(heights)
        finish()
        wait(100)
    check("collapsing the sidebar floats no label and wraps no link", sum(seen) == 0 and len(set(tall)) == 1, str((seen, set(tall))))
    pg.click("ui-side-toggle button")
    wait(500)
    names = pg.evaluate(
        "[...document.querySelectorAll('#sidebar nav a')].map(a=>getComputedStyle(a.querySelector('.side_label')).visibility)"
    )
    check("a collapsed link keeps its accessible name", set(names) == {"visible"})
    pg.mouse.move(800, 600)
    pg.click("ui-side-toggle button")
    wait(500)
    pg.set_viewport_size({"width": 390, "height": 780})
    wait(100)
    pg.click(".page_opener button")
    wait(500)
    pg.click('#sidebar a[href="/parts"]')
    wait(600)
    check("following a link closes the drawer", pg.url.endswith("/parts") and not pg.locator("#sidebar").is_visible())
    pg.set_viewport_size({"width": 1280, "height": 800})
    pg.goto("/client")
    wait()
    pg.locator(".client_rule").first.locator("input").first.fill("iss")
    wait(100)
    name = pg.evaluate("document.querySelector('.client_rule input').labels[0].textContent.trim()")
    check("an error stays out of its field's name", name == "Claim name", name)


def lazy(app):
    loads = {}
    for path in ("/services", "/services/identity", "/findings", "/parts"):
        q = app.page()
        got = loaded(q)
        q.goto(path)
        q.wait_for_timeout(500)
        loads[path] = set(got)
        q.context.close()
    check(
        "a page with nothing live on it loads only the core before anyone touches it",
        all(v == {"core"} for v in loads.values()),
        str(loads),
    )
    touch_a = skipped("on a touch screen the first tap finds its module already there")
    touch_b = skipped("fields on a touch screen are large enough that Safari does not zoom")
    if not (touch_a and touch_b):
        q = app.page(**phone(viewport={"width": 390, "height": 800}))
        if not touch_a:
            got = loaded(q)
            q.goto("/parts")
            q.wait_for_timeout(500)
            got.clear()
            q.tap("#release-checks-tab")
            q.wait_for_timeout(200)
            check(
                "on a touch screen the first tap finds its module already there",
                q.locator("#release-checks").is_visible() and not got,
                str(got),
            )
        if not touch_b:
            q.goto("/client")
            q.wait_for_timeout(300)
            check(
                "fields on a touch screen are large enough that Safari does not zoom",
                q.evaluate(
                    "[...document.querySelectorAll('input:not([type=hidden],[type=checkbox],[type=radio]),select,textarea')].every(e=>parseFloat(getComputedStyle(e).fontSize)>=16)"
                ),
            )
        q.context.close()


def early(app):
    q = fresh(app, "/services")
    late(q, "ui-side-toggle")
    q.click("ui-side-toggle button")
    q.wait_for_timeout(900)
    check("a click made before its module arrives still counts, once", q.evaluate("document.documentElement.hasAttribute('data-rail')"))
    q.context.close()
    q = fresh(app, "/parts")
    late(q, "ui-tabs")
    q.click("#release-checks-tab")
    q.wait_for_timeout(900)
    check(
        "a tab pressed before its module arrives still opens",
        q.locator("#release-checks").is_visible() and q.get_attribute("#release-checks-tab", "aria-selected") == "true",
    )
    q.context.close()
    q = fresh(app, "/parts")
    late(q, "ui-tabs")
    q.focus("#release-changes-tab")
    q.keyboard.press("ArrowRight")
    q.wait_for_timeout(900)
    check(
        "an arrow key pressed before its module arrives still moves",
        q.locator("#release-checks").is_visible() and q.evaluate("document.activeElement.id") == "release-checks-tab",
    )
    q.context.close()
    q = fresh(app, "/services")
    late(q, "ui-menu")
    t = q.locator("tr", has_text="orders").locator("[aria-haspopup=menu]")
    t.click()
    q.wait_for_timeout(900)
    check(
        "a menu opened before its module arrives gains its keys",
        q.locator("#row-menu").is_visible()
        and q.evaluate("document.activeElement.textContent.trim()") == "Open"
        and t.get_attribute("aria-expanded") == "true",
    )
    q.context.close()
    q = fresh(app, "/ship/live").context.new_page()
    late(q, "ship-live")
    q.goto("/ship/live", wait_until="commit")
    q.locator("[data-builds] li").nth(2).locator("button").first.click()
    q.wait_for_timeout(1200)
    check(
        "a live button pressed early still acts, once",
        [x.split()[0] for x in q.locator("[data-builds] li").all_inner_texts()] == ["identity", "customer", "gateway"],
        str(q.locator("[data-builds] li").all_inner_texts()),
    )
    q.context.close()
    q = fresh(app, "/client").context.new_page()
    late(q, "unsaved")
    q.goto("/client", wait_until="commit")
    q.fill("input[name=name]", "Early")
    q.wait_for_timeout(1000)
    check("a change made before the guard arrives counts as unsaved", q.get_attribute("#client", "data-unsaved") == "yes")
    q.context.close()


def drafts(app):
    pg = app.watched()

    def names(q=pg):
        return [x.split()[0] for x in q.locator("[data-builds] li").all_inner_texts()]

    wait = pg.wait_for_timeout
    pg.goto("/ship")
    wait(400)

    def down(q, n):
        return q.locator(f'button[aria-label="Move {n} down"]')

    pg.evaluate("document.addEventListener('animationstart',()=>0);window.same=document.querySelector('[data-key=identity]')")
    pg.fill("textarea", "Half a reason")
    pg.route("**/ship/draft", lambda r: (time.sleep(0.15), r.continue_()))
    down(pg, "identity").click()
    down(pg, "identity").click()
    wait(600)
    check("two quick presses both count, in order", names() == ["gateway", "customer", "identity"], str(names()))
    check(
        "a drawn answer keeps the row, the typed text and focus",
        pg.evaluate("same.isConnected")
        and pg.input_value("textarea") == "Half a reason"
        and (NAME == "webkit" or pg.evaluate("document.activeElement.ariaLabel") == "Move identity down"),
        str(pg.evaluate("document.activeElement.outerHTML"))[:200],
    )
    pg.fill("textarea", "Half")
    pg.check("input[value=live_north]")
    pg.fill("textarea", "Half and more")
    wait(500)
    check(
        "what is typed while an answer is on its way stays",
        pg.input_value("textarea") == "Half and more"
        and pg.is_checked("input[value=live_north]")
        and pg.locator("main button[data-kind=primary]").inner_text() == "Ask for this release",
    )
    pg.click('button[aria-label="Leave out gateway"]')
    wait(400)
    pg.click("button[name=discard]")
    wait(500)
    check(
        "discard brings back what the server holds",
        names() == ["identity", "gateway", "customer"]
        and pg.input_value("textarea") == ""
        and pg.is_checked("input[value=test]")
        and pg.get_attribute("#ship", "data-unsaved") == "",
        str((names(), pg.input_value("textarea"), pg.get_attribute("#ship", "data-unsaved"))),
    )
    pg.unroute("**/ship/draft")
    pg.evaluate(
        "()=>{document.documentElement.style.setProperty('--slow','initial');const real=Element.prototype.animate;window.slid=0;Element.prototype.animate=function(...how){slid++;return real.apply(this,how)}}"
    )
    down(pg, "identity").click()
    wait(400)
    check(
        "rows slide to their new places without the kit's tokens",
        pg.evaluate("slid") == 2 and names() == ["gateway", "identity", "customer"] and not pg.locator("[data-toasts] output").count(),
        str((pg.evaluate("slid"), names())),
    )
    pg.click('button[aria-label="Move identity up"]')
    wait(400)
    pg.context.set_offline(True)
    down(pg, "identity").click()
    wait(200)
    pg.context.set_offline(False)
    check(
        "a draft that fails says so and changes nothing",
        names() == ["identity", "gateway", "customer"] and "did not go through" in pg.inner_text("[data-toasts]"),
    )
    pg.fill("textarea", "x")
    down(pg, "identity").click()
    pg.click("main button[data-kind=primary]")
    wait(500)
    check("saving waits for the draft before it", pg.url.endswith("/rollout"), pg.url)
    pg.goto("/ship")
    wait(300)
    pg.fill("textarea", "x")
    box = pg.locator("main button[data-kind=primary]").bounding_box()
    pg.evaluate(
        "new MutationObserver(()=>window.drawn=1).observe(document.querySelector('#ship'),{childList:true,subtree:true,characterData:true})"
    )
    pg.mouse.move(box["x"] + 9, box["y"] + 9)
    pg.evaluate("()=>{const f=fetch;window.fetch=async(...a)=>{const r=await f(...a);await new Promise(d=>setTimeout(d,1500));return r}}")
    pg.check("input[value=live_north]")
    pg.mouse.move(box["x"] + 9, box["y"] + 9)
    pg.mouse.down()
    wait(1900)
    held = pg.evaluate("window.drawn")
    pg.mouse.up()
    wait(100)
    check("nothing moves while a button is held down", held is None and pg.evaluate("window.drawn") == 1, str(held))
    if NAME != "firefox":
        q = app.page(java_script_enabled=False)
        q.goto("/ship")
        q.fill("textarea", "Kept")
        with q.expect_navigation():
            down(q, "identity").click()
        check(
            "with no script a draft is a page",
            names(q) == ["gateway", "identity", "customer"] and q.input_value("textarea") == "Kept",
            str(names(q)),
        )
        q.context.close()
    check("no page error in the drafts", not faults(app.errors, *OFFLINE), app.errors[:4])


def lost(app):
    q = fresh(app, "/services")
    late(q, "patch")
    q.click("text=gateway")
    q.wait_for_timeout(1200)
    check(
        "a link followed before the patch module arrives still swaps in place",
        q.url.endswith("/gateway") and q.locator("aside.panel_root h2").inner_text() == "gateway",
    )
    q.context.close()
    q = fresh(app, "/client")
    q.route("**/assets/patch.*.js", lambda r: r.abort())
    q.fill("input[name=name]", "taken")
    q.click("main button[data-kind=primary]")
    q.wait_for_timeout(700)
    check("a form posts by itself when the patch module cannot load", q.locator("main .alert_root").inner_text().startswith("That name"))
    q.context.close()
    q = fresh(app, "/rollout")
    field = "main [role=combobox]"
    late(q, "ui-combobox")
    q.focus(field)
    q.keyboard.type("g")
    q.keyboard.press("Enter")
    q.wait_for_timeout(900)
    check("typing and Enter before the combobox arrives still picks", q.input_value(field) == "gateway", q.input_value(field))
    q.context.close()
    q = fresh(app, "/rollout")
    q.focus(field)
    q.wait_for_timeout(300)
    for h in ("/services", "/rollout"):
        q.click(f'nav a[href="{h}"]')
        q.wait_for_timeout(400)
    q.focus(field)
    q.keyboard.type("gat")
    q.wait_for_timeout(1600)
    check(
        "a combobox keeps its state through refreshes on a second visit",
        q.get_attribute(field, "aria-expanded") == "true" and q.locator("#units").is_visible(),
        str(q.get_attribute(field, "aria-expanded")),
    )
    q.keyboard.press("Enter")
    check("and still picks", q.input_value(field) == "gateway")
    q.context.close()
    q = fresh(app, "/services/identity")
    q.locator(".panel_root button[command=show-modal]").click()
    q.wait_for_timeout(300)
    q.fill(".panel_root dialog textarea", "x")
    q.context.set_offline(True)
    q.click(".panel_root dialog button[type=submit]")
    q.wait_for_timeout(300)
    check(
        "a first save with no connection says so, above the dialog",
        q.locator("[data-toasts]").inner_text().startswith("That did not go through")
        and q.locator("[data-toasts]").evaluate("t=>t.matches(':popover-open')"),
    )
    q.context.set_offline(False)
    q.click(".panel_root dialog button[type=submit]")
    q.wait_for_timeout(500)
    check(
        "a lost request in a dialog can be sent again",
        q.locator("tr", has_text="identity").locator(".track_root").get_attribute("data-stage") == "live",
    )
    q.context.close()
    q = fresh(app, "/services/orders")
    q.keyboard.press("Control+k")
    q.wait_for_timeout(300)
    q.evaluate("import('@surface/patch').then(m=>m.toast('Over'))")
    q.wait_for_timeout(300)
    check(
        "a notice shows above an open dialog",
        "Over" in q.locator("[data-toasts]").inner_text() and q.locator("[data-toasts]").evaluate("t=>t.matches(':popover-open')"),
    )
    q.context.close()


def overlays(app):
    pg = app.watched()

    def wait(n=300):
        return pg.wait_for_timeout(n)

    def button(n):
        return pg.locator("tr", has_text=n).locator("[aria-haspopup=menu]")

    def shown(s):
        return pg.locator(s).evaluate("e=>e.matches(':popover-open,[open]')")

    def name():
        return pg.evaluate("document.activeElement.ariaLabel")

    pg.goto("/services")
    wait()
    pg.click('nav a[href="/findings"]')
    wait(400)
    pg.keyboard.press("Control+k")
    wait()
    pg.go_back()
    wait(500)
    check("going back closes what was open over the page", pg.url.endswith("/services") and not shown("#palette"))
    pg.goto("/findings/wide-role")
    wait()
    pg.click("text=Mark as fixed")
    wait(600)
    check(
        "a notice is still there after a save that moves on",
        "wide-role" not in pg.url and shown("[data-toasts]") and "Off your list" in pg.inner_text("[data-toasts]"),
        pg.url,
    )
    pg.goto("/services")
    wait()
    button("orders").click()
    wait()
    pg.click("#row-menu >> text=Move to canary")
    wait(500)
    pg.evaluate("document.activeElement.blur(); document.querySelector('[commandfor=palette],[popovertarget=palette]').click()")
    wait(400)
    opened = shown("#palette")
    pg.keyboard.press("Escape")
    wait()
    check(
        "what opened a layer has the focus when it closes, though a press gave it none",
        opened and pg.evaluate("document.activeElement.matches('[commandfor=palette],[popovertarget=palette]')"),
    )
    pg.goto("/services")
    wait()
    asked = []

    def note(r):
        return asked.append(r.url) if "/findings?" in r.url else None

    pg.on("request", note)
    pg.hover('nav a[href="/findings"]')
    wait(500)
    early = len(asked)
    pg.click('nav a[href="/findings"]')
    pg.wait_for_url("**/findings")
    wait()
    pg.remove_listener("request", note)
    check("a page fetched on hover is not asked for again by the press", early == 1 and len(asked) == 1, asked)
    pg.goto("/services")
    wait()
    dialog = "#release-row"
    for n, by in (("identity", "click"), ("orders", "keys")):
        if by == "click":
            button(n).click()
            wait()
            pg.click("#row-menu >> text=Release to live")
        else:
            button(n).focus()
            pg.keyboard.press("ArrowDown")
            wait()
            pg.keyboard.type("rel")
            pg.keyboard.press("Enter")
        wait(400)
        check(
            f"a menu item opens the one dialog, filled for {n}, by {by}",
            shown(dialog) and pg.inner_text(f"{dialog} h2").startswith(f"Release {n} ") and not shown("#row-menu"),
            pg.inner_text(f"{dialog} h2"),
        )
        pg.keyboard.press("Escape")
        wait()
        check("closing it goes back to the row it came from", name() == f"Actions for {n}" and not shown(dialog), str(name()))
    button("orders").click()
    wait()
    pg.click("#row-menu >> text=Release to live")
    wait(400)
    pg.fill(f"{dialog} textarea", "Ready")
    pg.click(f"{dialog} button[type=submit]")
    wait(500)

    def stage(n):
        return pg.locator("tr", has_text=n).locator(".track_root").get_attribute("data-stage")

    check(
        "and releases that row alone",
        (stage("orders"), stage("identity")) == ("live", "canary") and not shown(dialog),
        str((stage("orders"), stage("identity"))),
    )
    pg.evaluate("document.querySelectorAll('tbody [aria-haspopup=menu]')[1].click()")
    wait(400)
    check(
        "a menu knows its opener when a press gives no focus, as in Safari",
        pg.evaluate("[...document.querySelectorAll('tbody [aria-haspopup=menu]')].map(b=>b.ariaExpanded).join()").split(",").index("true")
        == 1,
    )
    pg.keyboard.press("Escape")
    wait()
    pg.evaluate(
        "import('@surface/overlay').then(m=>{window.said=[];window.ask=()=>m.open(document.querySelector('#leave')).then(r=>said.push(r))})"
    )
    wait(100)
    for act in (
        lambda: pg.click("#leave button[value=leave]"),
        lambda: pg.keyboard.press("Escape"),
        lambda: pg.click("#leave >> text=Stay"),
        lambda: pg.evaluate("ask()&&0"),
    ):
        pg.evaluate("ask()&&0")
        wait(150)
        act()
        wait(200)
    check(
        "a script is told how each dialog ended, and an old answer never counts again",
        pg.evaluate("said") == [{"cancelled": False, "value": "leave"}] + [{"cancelled": True}] * 3,
        str(pg.evaluate("said")),
    )
    pg.goto("/services")
    wait()
    pg.evaluate("document.querySelector('[data-toasts]').remove();import('@surface/patch').then(m=>m.toast('Kept','bad'))")
    wait()
    check("no page error from what opens over a page", not faults(app.errors), app.errors[:4])


def reader(app):
    pg = app.watched()
    got = []
    pg.on(
        "request", lambda r: got.append(re.sub("[?&]_format=patch", "", r.url.replace(app.url(), ""))) if "/assets/" not in r.url else None
    )

    def wait(n=300):
        return pg.wait_for_timeout(n)

    pg.goto("/services")
    wait()
    got.clear()

    def button(n):
        return pg.locator("tr", has_text=n).locator("[aria-haspopup=menu]")

    button("orders").click()
    wait()
    check(
        "a row menu is asked for once, by its own row",
        got == ["/services/orders/menu"] and pg.get_attribute("#row-menu", "aria-label") == "Actions for orders",
        str(got),
    )
    pg.keyboard.press("Escape")
    wait(100)
    button("orders").click()
    wait()
    check("opening it again asks for nothing", got == ["/services/orders/menu"], str(got))
    pg.keyboard.press("Escape")
    wait(100)
    pg.mouse.move(5, 5)
    pg.evaluate("()=>{const f=window.fetch;window.fetch=(...a)=>new Promise(r=>setTimeout(()=>r(f(...a)),500))}")
    button("payments").click()
    wait(150)
    check(
        "another row never shows the last row's actions",
        "orders" not in (pg.get_attribute("#row-menu", "aria-label") or "") and pg.locator("#row-menu [role=menuitem]").count() == 0,
    )
    wait(700)
    check(
        "and takes focus once its own arrive",
        pg.evaluate("document.activeElement.textContent.trim()") == "Open"
        and pg.get_attribute("#row-menu", "aria-label") == "Actions for payments",
    )
    pg.keyboard.press("Escape")
    wait()
    button("orders").click()
    wait(700)
    button("search").dispatch_event("pointerenter")
    box = pg.locator("tr", has_text="search").bounding_box()
    pg.mouse.move(box["x"] + 20, box["y"] + 20)
    wait(700)
    check(
        "pointing at another row leaves an open menu alone, with focus in it",
        pg.get_attribute("#row-menu", "aria-label") == "Actions for orders" and pg.evaluate("document.activeElement.role") == "menuitem",
    )
    pg.keyboard.press("Escape")
    wait()
    times = {}
    for zone in ("Australia/Perth", "Europe/London"):
        q = app.page(timezone_id=zone)
        q.goto("/parts")
        first = q.locator("time").first.inner_text()
        q.wait_for_timeout(200)
        q.goto("/parts")
        times[zone] = (first, q.locator("time").first.inner_text(), q.locator("time").first.get_attribute("datetime"))
        if zone == "Europe/London":
            q.goto("/ship")
            q.wait_for_timeout(500)
            q.fill("textarea", "x")
            q.locator("[role=switch]").check()
            said = q.locator("main").inner_text()
            q.fill("input[type=datetime-local]", "2027-03-28T01:30")
            q.wait_for_timeout(150)
            q.click("main button[data-kind=primary]")
            q.wait_for_timeout(400)
            skipped = q.locator("main .alert_root").inner_text()
            q.fill("input[type=datetime-local]", "2027-03-28T09:00")
            q.wait_for_timeout(150)
            q.click("main button[data-kind=primary]")
            q.wait_for_timeout(500)
            starts = q.inner_text("[data-toasts]")
        q.context.close()
    x, y = times.values()
    check(
        "a time is written in the reader's zone, and names the zone until it is known",
        x[1] != y[1] and x[2][:14] == y[2][:14] and all("AE" in t[0] and "AE" not in t[1] for t in (x, y)),
        str(times),
    )
    check(
        "a typed time is read in the reader's zone, and one that never happens is refused",
        "London time" in said and "never happens" in skipped and "Starts 28 March 2027, 9:00 am" in starts,
        str((skipped, starts)),
    )
    check("no page error for a reader", not faults(app.errors, "422"), app.errors[:4])


def shop(app):
    pg = app.watched()

    def ask(path, **headers):
        answer = app.ask(path, **headers)
        return answer.headers, answer.read().decode()

    h, html = ask("/shop/tide-mug")
    _m, text = ask("/shop/tide-mug", accept="text/markdown")
    n, named = ask("/shop/tide-mug?_format=md")
    sent = app.ask("/shop/tide-mug", follow=False, accept="text/markdown")
    check(
        "each format has its own address, and an agent that only sends a header is sent there",
        h["content-type"].startswith("text/html")
        and n["content-type"].startswith("text/markdown")
        and text == named
        and text.startswith("# Tide mug")
        and sent.headers["location"] == "/shop/tide-mug?_format=md"
        and sent.headers["cache-control"] == "no-store",
        str(sent.headers.items()),
    )
    check(
        "a shared page can be cached for everyone, in each format",
        all(x["cache-control"].startswith("public") and "cookie" not in str(x.get_all("vary")) for x in (h, n))
        and 'rel="alternate"' in html,
        str(h.items()),
    )
    odd, _ = ask("/services", accept="text/vnd.surface-patch.html")
    p, body = ask("/services?q=a&_format=patch")
    check(
        "only the address decides what comes back, and no link repeats it",
        odd["surface-build"] is None and p["surface-build"] and body.startswith("<template") and "_format" not in body,
    )
    away = app.ask("/services?q=a&_format=patch", follow=False, sec_fetch_dest="document")
    check("opening a patch in a tab gives its page", away.headers["location"] == "/services?q=a", str(away.headers.items()))
    css = re.search(r'/assets/(app[^"]+css)', ask("/services")[1])[1]
    got = {}
    for path, data in (
        ("/services", None),
        ("/services?_format=patch", None),
        ("/client?_format=patch", b"name=taken&rules[1].id=1"),
        ("/nothing-here", None),
        ("/shop/tide-mug?_format=md", None),
        ("/assets/" + css, None),
    ):
        a = app.ask(path, data, accept_encoding="br, gzip")
        got[path] = (a.status, a.headers["content-encoding"], len(a.read()))
    check(
        "every answer is compressed here, a refusal included",
        got["/client?_format=patch"][0] == 422 and all(e == "br" or n < 256 for _, e, n in got.values()),
        str(got),
    )
    check("the same words whoever asks", ask("/shop/tide-mug", cookie="surface-zone=Europe/London")[1] == html)
    page, shop = ask("/services")[1], ask("/shop/tide-mug")[1]

    def listed(t):
        return json.loads(re.search(r'type="importmap">(.*?)</script>', t)[1])["imports"]

    def faces(t):
        return re.findall(r'rel="preload" href="/assets/([a-z-]+)[^"]*woff2"', t)

    check(
        "a page names its own islands and no others",
        all(k.startswith("@surface/") for k in listed(page))
        and "ui-menu" in page
        and "ui-signature" not in page
        and 'data-island="/assets/' in page,
        str(listed(page)),
    )
    check(
        "a page for the public loads less",
        listed(shop)["@surface/core"].startswith("/assets/core.shop.")
        and shop.count("core.shop.") == 2
        and 'data-kind="shop"' in shop
        and not faces(shop)
        and faces(page) == ["allo"],
        str((listed(shop)["@surface/core"], faces(page), faces(shop))),
    )
    pg.goto("/services")
    pg.wait_for_timeout(400)
    pg.evaluate("window.__doc=1")
    pg.click("text=gateway")
    pg.wait_for_timeout(500)
    same = pg.evaluate("window.__doc")
    pg.evaluate("document.documentElement.dataset.kind='shop'")
    pg.click("nav >> text=Findings")
    pg.wait_for_function("()=>window.__doc===undefined&&document.readyState==='complete'")
    check(
        "a link to another kind of page loads it in full",
        same == 1 and pg.evaluate("window.__doc") is None and pg.url.endswith("/findings"),
        str((same, pg.url)),
    )
    check("no page error in the shop", not faults(app.errors), app.errors[:4])


SLOW = """([path, ms]) => {
    const real = window.fetch;
    window.fetch = async (url, how) => {
        const answer = await real(url, how);
        if (how?.method === "POST" && String(url).includes(path)) await new Promise((done) => setTimeout(done, ms));
        return answer;
    };
}"""
LINK = """(to) => {
    const link = Object.assign(document.createElement("a"), { href: to, id: "try", textContent: "try" });
    document.querySelector("main").prepend(link);
}"""


def leaving(app):
    def at(path, new_release=False):
        q = app.watched()
        q.goto(path)
        q.hover("h1")
        q.wait_for_timeout(300)
        q.evaluate("window.kept=1")
        new_release and q.evaluate("document.documentElement.dataset.build='old'")
        return q

    def whole(q):
        q.wait_for_function("()=>window.kept===undefined&&document.readyState==='complete'")
        return True

    q = at("/services", new_release=True)
    q.evaluate(LINK, "/client#facts")
    q.click("#try")
    check("after a release, a link to a place in a page still loads the page", whole(q) and q.inner_text("h1") == "Reader portal")
    q.context.close()

    q = at("/client")
    q.evaluate(LINK, "/shop/tide-mug#facts")
    q.click("#try")
    check("so does one to another kind of page", whole(q) and "Tide mug" in q.title())
    q.go_back()
    q.wait_for_selector("h1 >> text=Reader portal")
    check("and Back returns to the page before it", q.url.endswith("/client"))
    q.context.close()

    q = at("/client#facts", new_release=True)
    write(q.locator("input[name=name]"), "Reading room")
    q.click("main button[data-kind=primary]")
    check(
        "a save on an address with a place in it loads the new release",
        whole(q) and not q.evaluate("document.querySelector('#client').inert"),
    )
    q.context.close()

    q = at("/ship", new_release=True)
    q.check("input[value=live_north]")
    whole(q)
    check("so does a draft with a required field still empty", q.is_checked("input[value=live_north]") and q.input_value("textarea") == "")
    q.context.close()

    q = at("/ship")
    q.evaluate(SLOW, ["/ship?", 700])
    q.fill("textarea", "why")
    q.evaluate("document.querySelector('#ship').requestSubmit()")
    q.wait_for_timeout(150)
    q.evaluate("document.querySelector('#ship').removeAttribute('data-unsaved')")
    q.click("nav >> text=Findings")
    if q.locator("dialog[data-leave][open]").count():
        q.locator("dialog[data-leave] button").last.click()
    q.wait_for_url("**/findings*")
    q.wait_for_timeout(1200)
    check("an answer that comes after the person has gone elsewhere leaves them there", q.url.split("?")[0].endswith("/findings"), q.url)
    q.context.close()

    q = at("/client")
    write(q.locator("input[name=name]"), "Half typed")
    q.evaluate("()=>import('@surface/patch').then((m)=>m.refresh())")
    check("asking for the page again keeps what is half typed in a live view", q.input_value("input[name=name]") == "Half typed")
    q.evaluate("()=>document.querySelector('#client').reset()")
    q.context.close()

    q = at("/parts")
    q.locator("ui-number-field input").first.focus()
    q.wait_for_selector("ui-number-field:defined")
    names = q.evaluate(
        """() => {
          const one = document.querySelector("ui-number-field");
          const form = document.createElement("form");
          form.append(Object.assign(document.createElement("input"), { type: "checkbox", name: "many" }));
          for (const n of ["1", "2,345", "3"]) {
            const copy = one.cloneNode(true);
            Object.assign(copy.querySelector("input"), { name: "many", value: n });
            form.append(copy);
          }
          document.querySelector("main").append(form);
          return new Promise((done) => setTimeout(() => done(new FormData(form).getAll("many")), 300));
        }"""
    )
    check("number fields that share a name each send their own", names == ["1", "2345", "3"], names)
    q.evaluate(
        """() => {
          const form = document.querySelector('form[action="/toast"]');
          for (const name of ["id", "action", "method", "target", "remove"]) form.append(Object.assign(document.createElement("input"), { type: "hidden", name }));
        }"""
    )
    q.locator("form[action='/toast'] button[name=say]").first.click()
    q.wait_for_selector("[data-toasts] >> text=Saved")
    check("a form whose fields are named after its own properties is still sent and answered", q.evaluate("window.kept") == 1)
    picker = q.locator("ui-picker[data-ask='/parts/people']").first
    chosen = "()=>[...document.querySelectorAll(\"ui-picker[data-ask='/parts/people'] [data-part=chips] input\")].map((x)=>x.value).join()"
    picker.locator("[data-part=input]").click()
    q.wait_for_timeout(400)
    q.keyboard.press("ArrowDown")
    q.wait_for_timeout(400)
    q.keyboard.type("Chl", delay=40)
    q.keyboard.press("Enter")
    q.wait_for_timeout(900)
    check("Enter straight after typing chooses from the list for those words", q.evaluate(chosen) == "ana,chloe", q.evaluate(chosen))
    q.context.close()
    q = at("/ship")
    q.click("text=Try it drawn in the browser")
    q.wait_for_selector("text=Try it drawn by the server")
    n = q.locator(".ship-live_build").count()
    q.click("[aria-label='Leave out identity']")
    q.wait_for_function("n=>document.querySelectorAll('.ship-live_build').length===n", arg=n - 1)
    check("a form with the same id on the next page runs its own scripts", q.get_attribute("#ship", "data-unsaved") == "yes")
    q.context.close()

    q = at("/ship")
    q.click("text=Try it drawn in the browser")
    q.wait_for_selector("text=Try it drawn by the server")
    q.hover("#ship")
    q.click("nav >> text=Services")
    q.wait_for_selector("h1 >> text=Services")
    check("and leaving it untouched asks nothing", q.locator("dialog[open]").count() == 0)
    q.context.close()

    check("no page error while leaving", not faults(app.errors), app.errors[:4])


SECTIONS = {
    "leaving": leaving,
    "parity-client": lambda app: parity(app, "client"),
    "parity-ship": lambda app: parity(app, "ship-live"),
    "forms": forms,
    "drafts": drafts,
    "rollout": rollout,
    "overlays": overlays,
    "reader": reader,
    "shop": shop,
    "policy": policy,
    "shell": shell,
    "shell-look": shell_look,
    "parts": parts,
    "lazy": lazy,
    "early": early,
    "lost": lost,
}

if __name__ == "__main__":
    suite("workbench", {name: on_a_server(section) for name, section in SECTIONS.items()}, "every section passes")
