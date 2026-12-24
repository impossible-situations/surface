import os, random, shutil, subprocess, sys, tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import PORTS, launch

ROOT = Path(__file__).resolve().parent.parent
PORT = 4530 + PORTS + int(os.environ.get("LANE", "0"))

TELL = """()=>{const own=['data-state','aria-busy','inert','open','data-filled','aria-expanded','data-version','value','checked','selected'];
const tell=el=>{if(el.nodeType===3)return el.data;if(el.nodeType!==1)return '';if(el.id==='tool-menu')return 'menu';const at=[...el.attributes].filter(a=>!own.includes(a.name)).map(a=>a.name+'='+a.value).sort().join(' ');
const v=el.matches('input[type=checkbox],input[type=radio]')?el.checked:el.matches('input,select,textarea')?el.value:'';return '<'+el.localName+' '+at+' v='+v+'>'+(el.localName==='textarea'?'':[...el.childNodes].map(tell).join(''))};return tell(document.querySelector('main'))}"""


def differs(a, b):
    if a == b:
        return ""
    i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return f"has   …{a[max(0, i - 120) : i + 80]}\n   wants …{b[max(0, i - 120) : i + 80]}"


TURN = """([pick,word])=>{const f=document.querySelector('#job'),all=[...f.querySelectorAll('input:not([type=hidden]),select,textarea,button[formaction*="/draft"]')].filter(x=>!x.disabled&&!x.closest('fieldset[disabled]'));const el=all[Math.floor(pick*all.length)];const say=()=>el.dispatchEvent(new Event('change',{bubbles:true}));
if(el.localName==='button')el.click();else if(el.type==='checkbox'||el.type==='radio'){el.checked=el.type==='radio'||!el.checked;say()}else if(el.localName==='select'){el.selectedIndex=Math.floor(word*el.options.length);say()}else{el.value=el.type==='number'?String(Math.floor(word*140)-20):el.type==='date'?'2026-0'+(1+Math.floor(word*9))+'-11':word<.15?'':'words '+Math.floor(word*1e4);say()}return (el.name||'')+' '+el.localName}"""
IDLE = "()=>!document.querySelector('[aria-busy=true],form[data-state=pending]')"


def main(turns, seed):
    at = Path(tempfile.mkdtemp(prefix="surface-answers-"))
    env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")} | {
        "SURFACE_BUILD": str(at / "build"),
        "SURFACE_STORE": str(at / "store"),
        "PORT": str(PORT),
    }
    exe = ROOT / "target/debug/workshop"
    subprocess.run([exe, "build"], env=env, check=True, capture_output=True)
    s = subprocess.Popen([exe, "serve"], env=env, stdout=subprocess.PIPE, text=True)
    s.stdout.readline()
    dice = random.Random(seed)
    bad = []
    full = []
    short = []
    again = 0
    try:
        with sync_playwright() as p:
            b = launch(p)
            c = b.new_context(viewport={"width": 1280, "height": 800})
            q = c.new_page()
            new = c.new_page()
            q.set_default_timeout(8000)
            q.on("pageerror", lambda e: bad.append(f"page error {e}"))

            def heard(r):
                nonlocal again
                if "_format=patch" in r.url and r.request.method == "GET" and "surface-holds" not in r.request.headers:
                    again += 1
                if "/draft?" in r.url:
                    n = len(r.body())
                    (short if "data-was" in r.text() else full).append(n)

            q.on("requestfinished", lambda r: heard(r.response()))
            q.goto(f"http://127.0.0.1:{PORT}/jobs/j1?panel=alerts")
            q.wait_for_timeout(300)
            for n in range(turns):
                did = q.evaluate(TURN, [dice.random(), dice.random()])
                if dice.random() < 0.2:
                    did += " then " + q.evaluate(TURN, [dice.random(), dice.random()])
                q.wait_for_timeout(60)
                q.wait_for_function(IDLE)
                q.wait_for_timeout(40)
                new.goto(q.url, wait_until="commit")
                new.wait_for_selector("main .stage_tools", state="attached")
                new.wait_for_load_state("domcontentloaded")
                off = differs(q.evaluate(TELL), new.evaluate(TELL))
                if off:
                    bad.append(f"after {n + 1} turns, {did}:\n   {off}")
                    break
            b.close()
    finally:
        s.terminate()
        s.wait()
        shutil.rmtree(at, ignore_errors=True)
    print(
        f"{turns} turns, seed {seed}: {len(short)} answers left something out ({sum(short) // max(1, len(short))} bytes each), {len(full)} were whole ({sum(full) // max(1, len(full))} bytes), {again} pages asked for again"
    )
    print("FAIL " + "\n".join(bad) if bad else "PASS every answer leaves the page as a fresh one would be")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main(int((sys.argv[1:2] or [80])[0]), int((sys.argv[2:3] or [1])[0])))
