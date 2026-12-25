import json
import signal
import time
from concurrent.futures import ThreadPoolExecutor

from engine import browser
from harness import KIT, MANY, WORKBENCH, App, check, compiled, copied, finish, replace, told

CLIENT = "app/pages/client/client.view.html"
TABS = KIT / "components/tabs"
PROTECTS = ("referrer-policy", "cross-origin-opener-policy", "cross-origin-resource-policy", "permissions-policy")


class Releases:
    def __init__(self, program):
        self.program, self.at = program, program.at
        self.source = {name: copied(self.at / "source" / name) for name in "abc"}

    def places(self, name, source=None):
        return {"SURFACE_SOURCE": str(source or self.at / "nowhere"), "SURFACE_BUILD": str(self.at / name)}

    def build(self, name):
        return self.program.run("build", **self.places(name, self.source[name]))

    def publish(self, name):
        return self.program.run("publish", **self.places(name))

    def serve(self, name, **options):
        return self.program.serve(**self.places(name) | options)

    def ids(self, name):
        return json.loads((self.at / name / "release.json").read_text())


def answered(app, path):
    answer = app.ask(path)
    return answer.status, answer.headers


def two_modules_with_one_name(releases):
    (releases.at / "source/clash").symlink_to(releases.at / "source/a")
    releases.source["clash"] = releases.at / "source/clash" / WORKBENCH
    extra = releases.at / "source/a" / TABS / "patch.ts"
    extra.write_text('import { island } from "@surface/island";\nisland("patch", () => ({}));\n')
    refused = releases.build("clash")
    extra.unlink()
    check(
        "two browser modules with one name are refused",
        refused.returncode == 1 and "two browser modules are called `patch`" in refused.stderr,
        told(refused),
    )


def pages_open_through_a_release(releases, b, first, port):
    app = App(b, first)
    context = app.page().context

    def page(path):
        opened = context.new_page()
        opened.set_default_timeout(5000)
        opened.goto(path)
        opened.wait_for_timeout(400)
        opened.evaluate("window.__doc=1")
        return opened

    parts, refused, saved, link, typed = [page(path) for path in ("/parts", "/client", "/client", "/services", "/client")]
    refused.fill("input[name=name]", "taken")
    saved.fill("input[name=name]", "Renamed")
    link.hover("h1")
    typed.fill("input[name=name]", "Half typed")
    first.stop()
    published = releases.publish("b")
    check("a second release is published over the first", published.returncode == 0, told(published))
    app.server = releases.serve("b", port=port)
    typed.evaluate("import('@surface/patch').then(m=>{m.refresh()})")
    typed.wait_for_function("()=>window.__doc===undefined&&document.querySelector('#client')?.dataset.unsaved==='yes'")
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
    parts.wait_for_selector("#release-checks")
    check(
        "an open page still loads the module it was built with",
        parts.locator("#release-checks").is_visible() and parts.evaluate("document.querySelector('ui-tabs').dataset.release") is None,
    )
    fresh = page("/parts")
    fresh.click("#release-checks-tab")
    fresh.wait_for_function("()=>document.querySelector('ui-tabs').dataset.release")
    check("a new page gets the new module", fresh.evaluate("document.querySelector('ui-tabs').dataset.release") == "b")
    link.click("text=gateway")
    link.wait_for_function("()=>window.__doc===undefined&&document.readyState==='complete'")
    check(
        "a link from an old page loads in full",
        link.url.endswith("/gateway")
        and link.evaluate("window.__doc") is None
        and link.locator("html").get_attribute("data-build") == releases.ids("b")["id"],
    )
    refused.locator("input[name=name]").press("Enter")
    refused.wait_for_selector("main .alert_root")
    check(
        "a refused save from an old page shows the new page with what was typed",
        refused.locator("main .alert_root").inner_text().startswith("That name")
        and refused.input_value("input[name=name]") == "taken"
        and "Shown at sign in" in refused.inner_text("main"),
        refused.inner_text("main")[:200],
    )
    saved.locator("input[name=name]").press("Enter")
    saved.wait_for_function("()=>window.__doc===undefined&&document.readyState==='complete'")
    check(
        "a good save from an old page is kept and shown on the new one",
        saved.input_value("input[name=name]") == "Renamed" and saved.evaluate("window.__doc") is None,
    )
    return app


def files_in_the_store(releases, app):
    old, now = (releases.ids(name)["files"]["ui-tabs.js"] for name in "ab")
    status, headers = answered(app, f"/assets/{old}")
    check("a file from the last release is served for good", status == 200 and "immutable" in headers["cache-control"], (status, headers))
    status, headers = answered(app, "/assets/core.000000000000.js")
    check("a file nobody made is a miss that is not kept", status == 404 and headers["cache-control"] == "no-store", (status, headers))
    kept = releases.at / "store/assets"
    away = kept.rename(releases.at / "away")
    kept.write_text("")
    statuses = [answered(app, f"/assets/{file}")[0] for file in (old, now)]
    kept.unlink()
    away.rename(kept)
    check("when the store is down, its files say so and this release still works", statuses == [502, 200], statuses)


def a_field_taken_away(releases):
    refused = releases.publish("c")
    check(
        "a release that drops a field open pages send is refused",
        refused.returncode == 1 and "/client no longer takes `name`" in refused.stderr,
        told(refused),
    )
    replace(releases.source["c"] / "surface.json", '"accepts": []', '"accepts": ["/client no longer takes `name`"]')
    releases.build("c")
    accepted = releases.publish("c")
    check("unless the change is accepted in writing", accepted.returncode == 0, told(accepted))


def stopping(releases, b):
    wrong = releases.program.run("serve", **releases.places("b"), SURFACE_CLOSE_MS="5s")
    check(
        "a time it cannot read stops it before it listens",
        wrong.returncode == 1 and "http" not in wrong.stdout and "SURFACE_CLOSE_MS" in wrong.stderr,
        told(wrong),
    )
    for name, ask in (("SIGTERM", signal.SIGTERM), ("Ctrl-C", signal.SIGINT)):
        with releases.serve("b", SURFACE_CLOSE_MS="1500") as server:
            app = App(b, server)
            answered(app, "/healthz/ready")
            server.process.send_signal(ask)
            time.sleep(0.3)
            ready, headers = answered(app, "/healthz/ready")
            statuses = [ready, *(answered(app, path)[0] for path in ("/healthz/alive", "/parts"))]
            check(
                f"asked to stop with {name}, it says so and still answers",
                statuses == [503, 200, 200] and headers["connection"] == "close",
                (statuses, headers),
            )
            code = server.process.wait(10)
            check("and then leaves in good order", code == 0, code)


def main(program):
    releases = Releases(program)
    replace(
        releases.at / "source/b" / TABS / "ui-tabs.ts",
        "roving(parts.tabs",
        '(parts.tabs.closest("ui-tabs") as HTMLElement).dataset.release = "b";\n  roving(parts.tabs',
    )
    replace(releases.source["b"] / CLIENT, "People see this when they sign in.", "Shown at sign in.")
    replace(releases.source["c"] / CLIENT, 'bind="draft.name" required', "disabled")
    with ThreadPoolExecutor(MANY) as pool:
        made = list(pool.map(releases.build, "abc"))
    check("three releases are built", not any(run.returncode for run in made), [told(run) for run in made])
    two_modules_with_one_name(releases)
    published = releases.publish("a")
    check("the first is published", published.returncode == 0, told(published))
    with browser() as b:
        first = releases.serve("a")
        app = pages_open_through_a_release(releases, b, first, first.port)
        files_in_the_store(releases, app)
        a_field_taken_away(releases)
        _, headers = answered(app, "/healthz/ready")
        check(
            "every answer carries the headers that protect it",
            all(headers[name] for name in PROTECTS) and headers["strict-transport-security"] is None,
            headers,
        )
        app.server.stop()
        stopping(releases, b)


if __name__ == "__main__":
    with compiled("workbench") as program:
        main(program)
    finish("every release check passes")
