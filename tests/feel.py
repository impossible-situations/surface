import os, statistics, subprocess
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = int(os.environ.get("FEEL_PORT", "4490"))
B = f"http://127.0.0.1:{PORT}"
PRESS = """async([sel,want])=>{const b=document.querySelector(sel);const t=performance.now();b.click();while(!eval(want))await new Promise(requestAnimationFrame);await new Promise(requestAnimationFrame);return performance.now()-t}"""
ORDER = 'document.querySelectorAll("[data-builds] li")[1].textContent.includes("identity")===%s'


def main():
    env = {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")}
    s = subprocess.Popen(
        [ROOT / "target/debug/workbench", "serve"], cwd=ROOT, env={**env, "PORT": str(PORT)}, stdout=subprocess.PIPE, text=True
    )
    s.stdout.readline()
    try:
        with sync_playwright() as p:
            b = p.chromium.launch(channel="chrome")
            print(f"{'':>26}{'browser':>10}{'server':>10}   ms, median of 14")
            for name, trip, rate, cpu in (
                ("this laptop", 0, -1, 1),
                ("good wifi, 20 ms", 20, 4e6, 4),
                ("4G, 50 ms", 50, 1.5e6, 4),
                ("4G, 100 ms", 100, 1e6, 4),
                ("3G, 300 ms", 300, 2e5, 4),
            ):
                got = []
                for path in ("/ship/live", "/ship"):
                    c = b.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True, bypass_csp=True)
                    q = c.new_page()
                    q.goto(B + path)
                    q.wait_for_timeout(500)
                    d = c.new_cdp_session(q)
                    d.send("Network.enable")
                    d.send(
                        "Network.emulateNetworkConditions",
                        {"offline": False, "latency": trip, "downloadThroughput": rate, "uploadThroughput": rate},
                    )
                    d.send("Emulation.setCPUThrottlingRate", {"rate": cpu})
                    times = []
                    for i in range(14):
                        times.append(
                            q.evaluate(
                                PRESS,
                                [f'button[aria-label="Move identity {"up" if i % 2 else "down"}"]', ORDER % ("false" if i % 2 else "true")],
                            )
                        )
                        q.wait_for_timeout(30)
                    got.append(statistics.median(times))
                    size = q.evaluate("performance.getEntriesByType('resource').filter(r=>r.name.endsWith('/draft')).at(-1)?.transferSize")
                    c.close()
                print(f"{name:>26}{got[0]:>10.0f}{got[1]:>10.0f}   {size} bytes an answer")
            b.close()
    finally:
        s.terminate()
        s.wait()


if __name__ == "__main__":
    main()
