import os
import shutil
from contextlib import contextmanager
from pathlib import Path

from playwright.sync_api import sync_playwright

NAME = os.environ.get("BROWSER", "chrome")


@contextmanager
def browser(**options):
    with sync_playwright() as p:
        if NAME == "chrome":
            b = p.chromium.launch(channel="chrome", **options)
        elif NAME == "firefox":
            b = p.firefox.launch(channel="moz-firefox", executable_path=shutil.which("firefox"), **options)
        else:
            b = p.webkit.launch(executable_path=webkit(Path(p.webkit.executable_path)), **options)
        try:
            yield b
        finally:
            b.close()


def webkit(wanted):
    return wanted if wanted.exists() else max(wanted.parent.parent.glob("webkit-*/pw_run.sh"), default=None)


def phone(**size):
    return dict(size, has_touch=True, **({} if NAME == "firefox" else {"is_mobile": True}))


UNTRIED = {
    "firefox": {
        "less motion means none",
        "on a touch screen the first tap finds its module already there",
        "fields on a touch screen are large enough that Safari does not zoom",
        "with no script the form posts and the refusal renders",
    }
}.get(NAME, set())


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
        field.fill(text)
        return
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


CUT_OFF = {
    "chrome": ["ViewTransition opt-in disabled"],
    "firefox": ["error loading dynamically imported module"],
    "webkit": ["Importing a module script failed", "due to access control checks"],
}[NAME]


OFFLINE = {
    "chrome": ["ERR_INTERNET_DISCONNECTED", "Failed to fetch"],
    "firefox": ["NetworkError"],
    "webkit": ["internal error", "Load failed"],
}[NAME]


def faults(errors, *expected):
    return [e for e in errors if not any(part in e for part in [*CUT_OFF, *expected])]
