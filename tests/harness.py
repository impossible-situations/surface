import atexit
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from uuid import uuid4

ROOT = Path(__file__).resolve().parent.parent
MANY = int(os.environ.get("MANY") or max(2, (os.cpu_count() or 2) // 2))
ZONE = "Australia/Sydney"
STUCK = 180
WORKBENCH = Path("apps/workbench")
KIT = Path("crates/surface-kit/kit")
BLOCKS = Path("crates/surface-kit/blocks")

failed = []


def skipped(name):
  from engine import UNTRIED

  if name in UNTRIED:
    print(f"SKIP {name}", flush=True)
    return True
  return False


def check(name, passed, detail=""):
  if skipped(name):
    return
  if passed:
    print(f"PASS {name}", flush=True)
  else:
    print(f"FAIL {name} {detail}", flush=True)
    failed.append(name)


def told(run):
  return run.stdout + run.stderr


def finish(said):
  print("failed: " + ", ".join(failed) if failed else said)
  sys.exit(bool(failed))


def plain_env(**more):
  return {k: v for k, v in os.environ.items() if k not in ("OPEN", "PUBLIC_HOST")} | {"SURFACE_CLOSE_MS": "0"} | more


class Server:
  def __init__(self, command, log, env, cwd, port=0, group=None):
    self.command, self.log, self.env, self.cwd, self.port, self.group = command, log, env, cwd, port, group
    atexit.register(self.stop)
    self.start()

  def start(self):
    env = self.env | {"PORT": str(self.port)}
    with self.log.open("wb") as out:
      self.process = subprocess.Popen(self.command, cwd=self.cwd, env=env, stdout=out, stderr=subprocess.STDOUT, process_group=self.group)
    if not self.heard("http://", within=90):
      self.stop()
      sys.exit(f"{self.command} did not start\n{self.said()}")
    self.url = re.search(r"^http://[^\s]+:\d+", self.said(), re.MULTILINE)[0]
    self.port = int(self.url.rsplit(":", 1)[1])

  def said(self):
    return self.log.read_text(errors="replace")

  def heard(self, what, times=1, within=30):
    end = time.time() + within
    while self.said().count(what) < times:
      if self.process.poll() is not None or time.time() > end:
        return False
      time.sleep(0.005)
    return True

  def stop(self, by=signal.SIGTERM):
    if self.process.poll() is None:
      os.kill(self.process.pid, by) if self.group is None else os.killpg(self.process.pid, by)
    return self.process.wait(30)

  def __enter__(self):
    return self

  def __exit__(self, *_):
    self.stop()


class Program:
  def __init__(self, app, at, release=False, **env):
    kind = ["--release"] if release else []
    subprocess.run(["cargo", "build", "-q", "-p", app, *kind], cwd=ROOT, check=True)
    self.exe = ROOT / "target" / ("release" if release else "debug") / app
    self.at = at
    self.env = plain_env(SURFACE_BUILD=str(at / "build"), SURFACE_STORE=str(at / "store"), SURFACE_TEST="1", EXE=str(self.exe)) | env

  @classmethod
  def handed_down(cls):
    self = cls.__new__(cls)
    self.exe, self.at, self.env = os.environ["EXE"], Path(os.environ["SURFACE_BUILD"]).parent, dict(os.environ)
    return self

  def run(self, *args, **env):
    return subprocess.run([self.exe, *args], cwd=self.at, env=self.env | env, capture_output=True, text=True, check=False)

  def build(self, **env):
    made = self.run("build", **env)
    if made.returncode:
      sys.exit(made.stdout + made.stderr)

  def serve(self, act="serve", port=0, **env):
    return Server([self.exe, act], self.at / f"{uuid4()}.log", self.env | env, self.at, port)


@contextmanager
def compiled(app, release=False):
  with tempfile.TemporaryDirectory(prefix=f"surface-{app}-") as at:
    yield Program(app, Path(at).resolve(), release)


@contextmanager
def built(app, release=False):
  with compiled(app, release) as program:
    program.build()
    yield program


@contextmanager
def tool():
  subprocess.run(["cargo", "build", "-q", "-p", "cargo-surface"], cwd=ROOT, check=True)
  with tempfile.TemporaryDirectory(prefix="surface-tool-") as at:
    yield ROOT / "target/debug/cargo-surface", Path(at).resolve()


class Stay(urllib.request.HTTPRedirectHandler):
  def redirect_request(self, *_):
    return None


class App:
  def __init__(self, browser, server):
    self.browser, self.server, self.errors = browser, server, []

  def url(self, path=""):
    return self.server.url + path

  def page(self, **options):
    ours = {"base_url": self.server.url, "timezone_id": ZONE, "viewport": {"width": 1280, "height": 800}}
    page = self.browser.new_context(**ours | options).new_page()
    page.set_default_timeout(5000)
    return page

  def watched(self, **options):
    page = self.page(**options)
    page.on("console", lambda m: m.type == "error" and self.errors.append(f"{m.text} {m.location['url']}"))
    page.on("pageerror", lambda e: self.errors.append(f"{e} {page.url}"))
    return page

  def ask(self, path, data=None, follow=True, **headers):
    named = {k.replace("_", "-"): v for k, v in headers.items()}
    asked = urllib.request.Request(self.url(path), data, {"sec-fetch-site": "same-origin"} | named)
    try:
      return urllib.request.build_opener(*([] if follow else [Stay])).open(asked, timeout=30)
    except urllib.error.HTTPError as answer:
      return answer

  def json(self, path):
    return json.load(self.ask(path))


@contextmanager
def running(app, release=False, **options):
  from engine import browser

  with built(app, release) as program, program.serve() as server, browser(**options) as b:
    yield App(b, server)


def on_a_server(section, kind=App):
  def run(program):
    from engine import browser

    with program.serve() as server, browser() as b:
      section(kind(b, server))

  return run


def fits(app, paths, widths=(320, 390, 820, 1280), ready=None):
  from engine import phone

  broad = []
  for narrow in (True, False):
    group = [w for w in widths if (w < 768) == narrow]
    if not group:
      continue
    size = {"viewport": {"width": group[0], "height": 800}}
    page = app.watched(**(phone(**size) if narrow else size))
    try:
      for w in group:
        page.set_viewport_size({"width": w, "height": 800})
        for path in paths:
          page.goto(path)
          if ready:
            ready(page)
          over = page.evaluate("document.documentElement.scrollWidth-innerWidth")
          if over > 0:
            broad.append((w, path, over))
    finally:
      page.context.close()
  check("no page is wider than its screen", not broad, str(broad))


def suite(app, sections, said):
  if sys.argv[1:2] == ["--section"]:
    at = time.time()
    sections[sys.argv[2]](Program.handed_down())
    print(f"{time.time() - at:.0f} s")
    sys.exit(bool(failed))

  going = []

  def section(name):
    command = [sys.executable, sys.argv[0], "--section", name]
    run = subprocess.Popen(command, env=program.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, process_group=0)
    going.append(run)
    try:
      return run.communicate(timeout=STUCK)[0], run.returncode
    except subprocess.TimeoutExpired:
      os.killpg(run.pid, signal.SIGKILL)
      return f"{run.communicate()[0]}FAIL stuck for {STUCK} seconds\n", 1

  names = sys.argv[1:] or list(sections)
  with built(app) as program, ThreadPoolExecutor(MANY) as pool:
    try:
      for name, (told, code) in zip(names, pool.map(section, names), strict=True):
        print(name, *(f"  {line}" for line in told.splitlines()), sep="\n", flush=True)
        if code:
          failed.append(name)
    except KeyboardInterrupt:
      for run in going:
        if run.poll() is None:
          os.killpg(run.pid, signal.SIGKILL)
      raise
  finish(said)


def copied(to):
  for folder in (WORKBENCH / "app", BLOCKS, KIT):
    shutil.copytree(ROOT / folder, to / folder)
  config = (ROOT / WORKBENCH / "surface.json").read_text()
  (to / WORKBENCH / "surface.json").write_text(config.replace('"@kit"', f'"../../{KIT}"').replace('"@blocks"', f'"../../{BLOCKS}"'))
  return to / WORKBENCH


def replace(file, old, new):
  was = file.read_text()
  if was.count(old) != 1:
    sys.exit(f"{file} has {was.count(old)} of {old}")
  file.write_text(was.replace(old, new))
