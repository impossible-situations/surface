import os, shutil, subprocess, sys, tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import PORTS, NAME, launch, result

ROOT = Path(__file__).resolve().parent.parent
PORT = 4540 + PORTS
PDF = b"%PDF-1.4\n"


def main():
    bad = []

    def check(n, ok, d=""):
        line, off = result(n, ok, str(d))
        print(line)
        bad.append(n) if off else None

    at = Path(tempfile.mkdtemp(prefix="surface-uploads-"))
    env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")} | {
        "SURFACE_BUILD": str(at / "build"),
        "SURFACE_STORE": str(at / "store"),
        "PORT": str(PORT),
    }
    exe = ROOT / "target/debug/workshop"
    subprocess.run([exe, "build"], env=env, check=True, capture_output=True)
    s = subprocess.Popen([exe, "serve"], env=env, stdout=subprocess.PIPE, text=True)
    s.stdout.readline()
    B = f"http://127.0.0.1:{PORT}"

    def pdf(name, size):
        return {"name": name, "mimeType": "application/pdf", "buffer": PDF + b"x" * (size - len(PDF))}

    try:
        with sync_playwright() as p:
            b = launch(p)
            c = b.new_context(viewport={"width": 1280, "height": 800}, accept_downloads=True)
            q = c.new_page()
            q.set_default_timeout(6000)
            errs = []
            q.on("pageerror", lambda e: errs.append(str(e)))
            posts = []
            q.on("request", lambda r: r.method == "POST" and posts.append(r))

            def names():
                return q.locator("aside li a").all_inner_texts()

            def said():
                return q.inner_text("aside.panel_root")

            wait = q.wait_for_timeout
            q.goto(f"{B}/jobs/j1?panel=files")
            wait(300)
            q.set_input_files("input[type=file]", [pdf('Scan "one".pdf', 300_000), pdf("Überweisung.pdf", 2_000)])
            q.click("aside button[type=submit]")
            q.wait_for_function("()=>document.querySelectorAll('aside li').length===4")
            check("two files are attached, by the names they had", names()[:2] == ["Überweisung.pdf", 'Scan "one".pdf'], names())
            with q.expect_download() as d:
                q.click("aside li a >> nth=1")
            check("what comes back is what was sent", Path(d.value.path()).read_bytes() == pdf("", 300_000)["buffer"])
            q.set_input_files(
                "input[type=file]", [{"name": "page.pdf", "mimeType": "application/pdf", "buffer": b"<script>alert(1)</script>"}]
            )
            q.click("aside button[type=submit]")
            q.wait_for_selector("aside [role=alert]")
            check(
                "a file is judged by what it holds, not its name",
                "page.pdf is not a PDF or a photo." in said() and len(names()) == 4,
                said(),
            )
            n = len(posts)
            q.set_input_files("input[type=file]", [pdf("huge.pdf", 6_000_000)])
            q.click("aside button[type=submit]")
            wait(300)
            words = q.eval_on_selector("input[type=file]", "x=>x.validationMessage")
            check("a file that is too large is refused before it is sent", len(posts) == n and "huge.pdf" in words, words)
            q.eval_on_selector("input[type=file]", "x=>delete x.dataset.most")
            q.set_input_files("input[type=file]", [pdf("huge.pdf", 12_000_000)])
            q.click("aside button[type=submit]")
            q.wait_for_function("()=>document.querySelector('aside.panel_root').innerText.includes('too large')")
            check("a server that refuses part of the way through is still heard", len(names()) == 4)
            if NAME == "chrome":
                net = c.new_cdp_session(q)
                net.send(
                    "Network.emulateNetworkConditions",
                    {"offline": False, "latency": 0, "downloadThroughput": -1, "uploadThroughput": 2_000_000},
                )
                q.evaluate(
                    "()=>{window.seen=[];const p=document.querySelector('[data-sent]');const f=()=>{seen.push([p.value,getComputedStyle(p).visibility]);requestAnimationFrame(f)};f()}"
                )
                q.set_input_files("input[type=file]", [pdf("slow.pdf", 3_000_000)])
                q.click("aside button[type=submit]")
                q.wait_for_function("()=>document.querySelectorAll('aside li').length===5")
                seen = [v for v, s in q.evaluate("seen") if s == "visible"]
                check(
                    "progress shows how much has gone", any(0 < v < 1 for v in seen) and seen == sorted(seen[:-1]) + seen[-1:], seen[::20]
                )
                net.send(
                    "Network.emulateNetworkConditions", {"offline": True, "latency": 0, "downloadThroughput": -1, "uploadThroughput": -1}
                )
                q.set_input_files("input[type=file]", [pdf("lost.pdf", 2_000)])
                q.click("aside button[type=submit]")
                q.wait_for_selector("text=did not go through")
                kept = q.eval_on_selector("input[type=file]", "x=>x.files.length")
                net.send(
                    "Network.emulateNetworkConditions", {"offline": False, "latency": 0, "downloadThroughput": -1, "uploadThroughput": -1}
                )
                q.click("aside button[type=submit]")
                q.wait_for_function("()=>document.querySelectorAll('aside li').length===6")
                check("an upload that is cut off keeps its files, and can be sent again", kept == 1)
            pad = q.locator("sign-here svg")
            pad.scroll_into_view_if_needed()
            pad.hover()
            wait(200)
            o = pad.bounding_box()

            def ink():
                return q.get_attribute("sign-here [data-part=ink]", "d") or ""

            def draw(*pts):
                q.mouse.move(o["x"] + pts[0][0], o["y"] + pts[0][1])
                q.mouse.down()
                for x, y in pts[1:]:
                    q.mouse.move(o["x"] + x, o["y"] + y, steps=8)
                q.mouse.up()

            draw((40, 60), (120, 100), (200, 40))
            q.wait_for_function("()=>document.querySelector('sign-here svg').getAttribute('aria-label').includes(', signed')")
            one = ink()
            draw((210, 40), (250, 90))
            wait(400)
            two = ink()
            check(
                "a signature is drawn, and a second stroke adds to it",
                one.startswith("M") and len(one) < 600 and two.startswith(one) and two.count("M") == 2,
                two,
            )
            q.reload()
            wait(300)
            check("it is there when the page is loaded again", ink() == two)
            q.locator("sign-here").hover()
            wait(200)
            q.click("sign-here button")
            wait(400)
            check("it can be cleared", ink() == "" and "not signed" in q.get_attribute("sign-here svg", "aria-label"))
            check(
                "nothing drawn can be anything but a line",
                q.evaluate(
                    "async()=>{const f=new URLSearchParams({'approval.signature':'M1 1\"><script>'});const r=await fetch('/jobs/j2/draft?_format=patch',{method:'POST',body:f});const t=await r.text();return t.includes('could not be read')&&!t.includes('<script>')}"
                ),
            )
            if NAME != "firefox":
                c = b.new_context(java_script_enabled=False)
                q = c.new_page()
                q.goto(f"{B}/jobs/j3?panel=files")
                q.set_input_files("input[type=file]", [pdf("plain.pdf", 2_000)])
                q.click("aside button[type=submit]")
                q.wait_for_url("**panel=files")
                check("files are attached with no script", names()[0] == "plain.pdf")
            check("no page error", not [e for e in errs if "cut off" not in e], errs[:2])
            b.close()
    except Exception as e:
        check("the run finished", False, str(e)[:700])
    finally:
        s.terminate()
        s.wait()
        shutil.rmtree(at, ignore_errors=True)
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
