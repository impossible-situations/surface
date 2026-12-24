import os, shutil
from pathlib import Path

NAME = os.environ.get("BROWSER", "chrome")
MANY = int(os.environ.get("MANY", 6 if NAME == "chrome" else 3))
os.environ.setdefault("SURFACE_CLOSE_MS", "0")
PORTS = {"chrome": 0, "webkit": 3000, "firefox": 2000}[NAME]


def launch(p):
    if NAME == "chrome":
        return p.chromium.launch(channel="chrome")
    if NAME == "firefox":
        return p.firefox.launch(channel="moz-firefox", executable_path=shutil.which("firefox"))
    if Path(p.webkit.executable_path).exists():
        return p.webkit.launch()
    kept = sorted(Path(p.webkit.executable_path).parent.parent.glob("webkit-*/pw_run.sh"))
    return p.webkit.launch(executable_path=kept[-1]) if kept else p.webkit.launch()


def phone(**size):
    return dict(size, has_touch=True, **({} if NAME == "firefox" else {"is_mobile": True}))


_UNTRIED = {
    "firefox": {
        "less motion means none",
        "on a touch screen the first tap finds its module already there",
        "fields on a touch screen are large enough that Safari does not zoom",
        "with no script the form posts and the refusal renders",
    }
}.get(NAME, set())


def result(name, passed, detail=""):
    if name in _UNTRIED:
        return f"SKIP {name}", False
    return (f"PASS {name}", False) if passed else (f"FAIL {name} {detail}", True)


def front(page):
    if NAME != "firefox":
        return
    for _ in range(20):
        page.bring_to_front()
        page.wait_for_timeout(50)
        if page.evaluate("document.hasFocus()"):
            return


def write(field, text):
    if NAME != "firefox":
        return field.fill(text)
    front(field.page)
    field.focus()
    field.evaluate("x=>x.select()")
    field.press_sequentially(text)


def clipboard(context, page):
    if NAME == "chrome":
        context.grant_permissions(["clipboard-read", "clipboard-write"])
        return "navigator.clipboard.readText()"
    page.evaluate(
        "()=>{const real=Clipboard.prototype.writeText;Clipboard.prototype.writeText=function(t){window.copied=t;return real.call(this,t)}}"
    )
    return "window.copied"


def stopped(page, link):
    if NAME != "webkit":
        page.click(link)
        page.wait_for_timeout(200)
        return
    page.click(link, no_wait_after=True)
    page.wait_for_timeout(200)
    page.evaluate("location.hash='held'")


def faults(errors):
    cut = {"webkit": "Importing a module script failed", "firefox": "error loading dynamically imported module"}.get(NAME)

    def ended(e):
        return NAME == "webkit" and "/surface/live" in e and "access control" in e

    def still(e):
        return NAME == "chrome" and "ViewTransition opt-in disabled" in e

    return [e for e in errors if not (cut and cut in e) and not ended(e) and not still(e)]


ROOT = Path(__file__).resolve().parent.parent
APP = "tests/apps/workbench"
KIT = "crates/surface-kit/kit"


def copied(to):
    for d in (APP + "/app", "crates/surface-kit/blocks", KIT):
        shutil.copytree(ROOT / d, to / d)
    (to / APP / "surface.json").write_text(
        (ROOT / APP / "surface.json")
        .read_text()
        .replace('"@kit"', f'"../../../{KIT}"')
        .replace('"@blocks"', '"../../../crates/surface-kit/blocks"')
    )
