import json, os, signal, subprocess, sys, tempfile, time, urllib.request, urllib.error
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import PORTS, copied, launch, result

ROOT = Path(__file__).resolve().parent.parent
PORT = int(os.environ.get("RELEASE_PORT", 4460 + PORTS))
B = f"http://127.0.0.1:{PORT}"
bad = []


def check(n, c, d=""):
    said, failed = result(n, c, d)
    print(said, flush=True)
    failed and bad.append(n)


def surface(act, at, name, **k):
    return subprocess.run(
        [ROOT / "target/debug/workbench", act],
        cwd=ROOT,
        env={**places(at, name), **({"SURFACE_SOURCE": str(at / "nowhere")} if act == "publish" else {})},
        capture_output=True,
        text=True,
        **k,
    )


def places(at, name):
    return {
        **os.environ,
        "PORT": str(PORT),
        "SURFACE_TEST": "1",
        "SURFACE_SOURCE": str(at / "source" / name / "tests/apps/workbench"),
        "SURFACE_BUILD": str(at / name),
        "SURFACE_STORE": str(at / "store"),
    }


def serve(at, name):
    s = subprocess.Popen(
        [ROOT / "target/debug/workbench", "serve"],
        cwd=at,
        env={**places(at, name), "SURFACE_SOURCE": str(at / "nowhere")},
        stdout=subprocess.PIPE,
        text=True,
    )
    if not s.stdout.readline():
        sys.exit(f"port {PORT} is not free")
    return s


def status(path):
    try:
        r = urllib.request.urlopen(B + path)
        return r.status, dict(r.headers)
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers)


def edit(at, name, file, a, b):
    p = at / "source" / name / file
    t = p.read_text()
    assert a in t, (file, a)
    p.write_text(t.replace(a, b))


def main(at):
    for name in ("a", "b", "c"):
        copied(at / "source" / name)
    edit(
        at,
        "b",
        "crates/surface-kit/kit/components/tabs/tab-set.ts",
        "roving(parts.tabs",
        'host.dataset.release = "b";\n  roving(parts.tabs',
    )
    edit(at, "b", "tests/apps/workbench/app/pages/client/client.view.html", "People see this when they sign in.", "Shown at sign in.")
    edit(at, "c", "tests/apps/workbench/app/pages/client/client.view.html", 'bind="draft.name" required', "disabled")
    made = [
        subprocess.Popen(
            [ROOT / "target/debug/workbench", "build"],
            cwd=ROOT,
            env=places(at, n),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        for n in "abc"
    ]
    for m in made:
        assert m.wait() == 0, m.stderr.read()
    (at / "source/clash").symlink_to(at / "source/a")
    own = at / "source/a/crates/surface-kit/kit/components/tabs/patch.ts"
    own.write_text('import { island } from "@surface/island";\nisland("patch", () => ({}));\n')
    r = surface("build", at, "clash")
    check(
        "two browser modules with one name are refused",
        r.returncode == 1 and "two browser modules are called `patch`" in r.stderr,
        r.stdout + r.stderr,
    )
    own.unlink()
    ids = {n: json.loads((at / n / "release.json").read_text()) for n in "abc"}
    r = surface("publish", at, "a")
    assert r.returncode == 0, r.stderr
    with sync_playwright() as p:
        b = launch(p)
        ctx = b.new_context()
        server = serve(at, "a")

        def page(path):
            q = ctx.new_page()
            q.set_default_timeout(5000)
            q.goto(f"{B}/{path}")
            q.wait_for_timeout(400)
            q.evaluate("window.__doc=1")
            return q

        parts, refused, saved, link, typed = [page(x) for x in ("parts", "client", "client", "services", "client")]
        refused.fill("input[name=name]", "taken")
        saved.fill("input[name=name]", "Renamed")
        link.hover("h1")
        typed.fill("input[name=name]", "Half typed")
        typed.check("input[value=client_credentials]") if typed.locator("input[value=client_credentials]").is_enabled() else None
        server.terminate()
        server.wait()
        r = surface("publish", at, "b")
        assert r.returncode == 0, r.stderr
        server = serve(at, "b")
        typed.evaluate("import('@surface/patch').then(m=>{m.refresh()})")
        typed.wait_for_timeout(1200)
        check(
            "what was half typed is still there once the new release has replaced the page",
            typed.evaluate("window.__doc") is None
            and typed.input_value("input[name=name]") == "Half typed"
            and "Shown at sign in" in typed.inner_text("main"),
            typed.input_value("input[name=name]"),
        )
        check(
            "and it still counts as unsaved",
            typed.get_attribute("#client", "data-unsaved") == "yes" and typed.evaluate("sessionStorage.getItem('surface-keep')") is None,
            typed.get_attribute("#client", "data-unsaved"),
        )
        parts.click("#release-checks-tab")
        parts.wait_for_timeout(400)
        check(
            "an open page still loads the module it was built with",
            parts.locator("#release-checks").is_visible() and parts.evaluate("document.querySelector('tab-set').dataset.release") is None,
        )
        fresh = page("parts")
        fresh.click("#release-checks-tab")
        fresh.wait_for_timeout(300)
        check("a new page gets the new module", fresh.evaluate("document.querySelector('tab-set').dataset.release") == "b")
        link.click("text=gateway")
        link.wait_for_timeout(500)
        check(
            "a link from an old page loads in full",
            link.url.endswith("/gateway")
            and link.evaluate("window.__doc") is None
            and link.locator("html").get_attribute("data-build") == ids["b"]["id"],
        )
        refused.locator("input[name=name]").press("Enter")
        refused.wait_for_timeout(700)
        check(
            "a refused save from an old page shows the new page with what was typed",
            refused.locator("main .alert_root").inner_text().startswith("That name")
            and refused.input_value("input[name=name]") == "taken"
            and "Shown at sign in" in refused.inner_text("main"),
            refused.inner_text("main")[:200],
        )
        saved.locator("input[name=name]").press("Enter")
        saved.wait_for_timeout(700)
        check(
            "a good save from an old page is kept and shown on the new one",
            saved.input_value("input[name=name]") == "Renamed" and saved.evaluate("window.__doc") is None,
        )
        old = ids["a"]["files"]["tab-set.js"]
        now = ids["b"]["files"]["tab-set.js"]
        s, h = status(f"/assets/{old}")
        check("a file from the last release is served for good", s == 200 and "immutable" in h.get("cache-control", ""), str((s, h)))
        s, h = status("/assets/core.000000000000.js")
        check("a file nobody made is a miss that is not kept", s == 404 and h.get("cache-control") == "no-store", str((s, h)))
        kept = at / "store/assets"
        kept.rename(at / "away")
        kept.write_text("")
        s, h = status(f"/assets/{old}")
        s2, _ = status(f"/assets/{now}")
        check("when the store is down, its files say so and this release still works", (s, s2) == (502, 200), str((s, s2)))
        kept.unlink()
        (at / "away").rename(kept)
        r = surface("publish", at, "c")
        check(
            "a release that drops a field open pages send is refused",
            r.returncode == 1 and "/client no longer takes `name`" in r.stderr,
            r.stdout + r.stderr,
        )
        cfg = at / "source/c/tests/apps/workbench/surface.json"
        cfg.write_text(cfg.read_text().replace('"accepts": []', '"accepts": ["/client no longer takes `name`"]'))
        surface("build", at, "c")
        r = surface("publish", at, "c")
        check("unless the change is accepted in writing", r.returncode == 0, r.stderr)
        s, h = status("/healthz/ready")
        check(
            "every answer carries the headers that protect it",
            all(h.get(k) for k in ("referrer-policy", "cross-origin-opener-policy", "cross-origin-resource-policy", "permissions-policy"))
            and "strict-transport-security" not in h,
            str(h),
        )
        server.terminate()
        server.wait()
        os.environ["SURFACE_CLOSE_MS"] = "5s"
        r = surface("serve", at, "b")
        check(
            "a time it cannot read stops it before it listens",
            r.returncode == 1 and "http" not in r.stdout and "SURFACE_CLOSE_MS" in r.stderr,
            r.stdout + r.stderr,
        )
        os.environ["SURFACE_CLOSE_MS"] = "1500"
        for name, ask in (("SIGTERM", signal.SIGTERM), ("Ctrl-C", signal.SIGINT)):
            server = serve(at, "b")
            status("/healthz/ready")
            server.send_signal(ask)
            time.sleep(0.3)
            s, h = status("/healthz/ready")
            s2, _ = status("/healthz/alive")
            s3, _ = status("/parts")
            check(
                f"asked to stop with {name}, it says so and still answers",
                (s, s2, s3) == (503, 200, 200) and h.get("connection") == "close",
                str((s, s2, s3, h)),
            )
            check("and then leaves in good order", server.wait(10) == 0, server.returncode)
        b.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as t:
        main(Path(t))
    print("failed: " + ", ".join(bad) if bad else "every release check passes")
    sys.exit(bool(bad))
