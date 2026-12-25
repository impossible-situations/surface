import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from engine import NAME, faults
from harness import check, finish, running


def typed(q, at, words):
    q.fill(at, "")
    q.locator(at).press_sequentially(words)


def answer(q):
    q.check('[name="approval.agreed"]')
    typed(q, '[name="approval.signed_by"]', "Ida Example")
    q.select_option('[name="treatment.conservator"]', "stuart")
    q.check('[name="treatment.kind"][value=object]')
    q.check('[name="treatment.photographed"]')
    q.select_option('[name="treatment.reason"]', "loan")
    q.check('[name="treatment.matches"]')
    typed(q, '[name="treatment.pieces"]', "3")
    typed(q, '[name="treatment.loose"]', "4")
    q.check('[name="treatment.damage"][value=no]')
    typed(q, '[name="treatment.plan.r1.task"]', "Glue the funnel")
    q.check('[name="treatment.told"][value=none]')
    q.check('[name="treatment.declared"]')


def run(app):
    def person(**options):
        return app.watched(**{"viewport": {"width": 1280, "height": 900}} | options)

    def said(n):
        return q.inner_text(f'output[name="treatment.{n}"]')

    q = person()
    q.goto("/")
    q.click("text=Tin steamboat")
    q.wait_for_url("**/jobs/j1")
    q.wait_for_selector("#job")
    q.wait_for_timeout(300)
    q.select_option('[name="treatment.conservator"]', "kylie")
    q.wait_for_function("()=>document.querySelector('output[name=\"treatment.bench\"]').value==='Long table'")
    check("an answer fills in what is worked out from it", said("bench") == "Long table")
    q.check('[name="treatment.kind"][value=textile]')
    q.wait_for_selector("#treatment-textile", state="attached")
    q.check('[name="treatment.light_known"][value=yes]')
    q.wait_for_selector('[name="treatment.light"]')
    typed(q, '[name="treatment.light"]', "5000")
    q.keyboard.press("Tab")
    q.wait_for_selector("text=Enter 1000 or less.")
    q.check('[name="treatment.kind"][value=object]')
    q.wait_for_selector("#treatment-textile", state="detached")
    check("a choice brings the questions that depend on it, and takes them away again", True)
    q.click("text=Add a step")
    q.wait_for_selector("text=Step 2")
    q.click('[aria-label="Remove Step 1"]')
    q.wait_for_selector("text=Step 2", state="detached")
    check("steps are added and removed", q.locator('h3:text-is("Step 1")').count() == 1)
    typed(q, '[name="treatment.pieces"]', "12")
    q.keyboard.press("Tab")
    q.wait_for_timeout(300)
    q.click("a[aria-label=Alerts]")
    q.wait_for_selector("aside >> text=Ten or more pieces")
    q.click('aside button:text-is("Add") >> nth=0')
    q.fill("#tool [name]", "42")
    q.click('#tool button:text-is("Save")')
    q.wait_for_selector("#tool >> text=such as 1931.42")
    q.fill("#tool [name]", "1931.42")
    q.click('#tool button:text-is("Save")')
    q.wait_for_selector("text=Register updated")
    q.wait_for_timeout(300)
    check(
        "a missing number is refused, then saved from a dialog",
        q.locator("aside .alerts_alert").count() == 2 and not q.locator("#tool").is_visible(),
    )
    q.click("a[aria-label=Notes]")
    q.fill("aside textarea", "Funnel is loose")
    q.click("text=Add note")
    q.wait_for_selector('aside article:has-text("Funnel is loose")')
    check("a note is added beside the form, which keeps its answers", q.input_value('[name="treatment.pieces"]') == "12")
    q.goto("/jobs/j2")
    q.wait_for_timeout(300)
    answer(q)
    q.keyboard.press("Tab")
    q.wait_for_function("()=>!document.querySelector('.stage_bar [formaction]').disabled")
    check("it can be finished once everything needed is answered", said("all") == "7", said("all"))
    q.click(".stage_bar [formaction]")
    q.wait_for_selector("#complete[open]")
    q.click("#complete >> text=Stay here")
    shut = q.is_disabled('[name="treatment.pieces"]')
    q.click("button[name=unlock][value=treatment]")
    q.wait_for_function("()=>!document.querySelector('[name=\"treatment.pieces\"]').matches(':disabled')")
    typed(q, '[name="treatment.pieces"]', "9")
    q.keyboard.press("Tab")
    q.wait_for_timeout(300)
    q.click("button[name=lock]")
    q.wait_for_selector("button[name=unlock][value=treatment]")
    check(
        "a finished job is locked, opens for changes, and goes back to what was sent",
        shut and q.input_value('[name="treatment.pieces"]') == "3",
    )
    if NAME != "firefox":
        n = person(java_script_enabled=False)
        n.goto("/jobs/j3")
        n.fill('[name="treatment.pieces"]', "5")
        with n.expect_navigation():
            n.click("text=Add a step")
        check(
            "with no script the form is a page like any other",
            n.input_value('[name="treatment.pieces"]') == "5" and n.locator("text=Step 2").count() == 1,
            n.url,
        )
    broad = []
    p = person()
    for w in (320, 390, 820, 1280):
        p.set_viewport_size({"width": w, "height": 800})
        for a in ("/jobs", "/jobs/j1", "/jobs/j1?panel=files"):
            p.goto(a)
            p.wait_for_timeout(120)
            over = p.evaluate("document.documentElement.scrollWidth-innerWidth")
            over > 0 and broad.append((w, a, over))
    check("no page is wider than its screen", not broad, str(broad))
    errors = faults(app.errors, "422")
    check("no page error", not errors, errors[:3])


if __name__ == "__main__":
    with running("workshop") as app:
        run(app)
    finish("every workshop check passes")
