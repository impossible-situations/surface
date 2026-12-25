import argparse
import asyncio
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
from uuid import uuid4

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
from serving import Line, Load, Unanswered, seconds

from harness import ROOT, Server, plain_env

ROUNDS = 4
PEOPLE = 24
OPEN = 400
KINDS = {
  "processor": (0.15, 0.01, "ms", 3),
  "memory": (0.15, 2.0, "MB", 1),
  "kept": (0.25, 6.0, "kB", 1),
  "time": (0.35, 40.0, "ms", 0),
  "program": (0.10, 0.5, "MB", 1),
}


async def connect(port):
  return await Line.to(port, accept_encoding="br", sec_fetch_site="same-origin")


async def first(port, path, body=None, **headers):
  line = await connect(port)
  said, head = await line.read(path, body, **headers)
  line.says.close()
  return said, head


def cookie(head):
  return re.search(rb"set-cookie:\s*([^;\r\n]+)", head, re.IGNORECASE)[1].decode()


async def repeated(server, count, path, body=None, **headers):
  async def one():
    line = await connect(server.port)
    for _ in range(count // 8):
      await line.read(path, body, **headers)
    line.says.close()

  before = seconds(server)
  await asyncio.gather(*(one() for _ in range(8)))
  return 1000 * (seconds(server) - before) / (count // 8 * 8)


async def product(server):
  return await repeated(server, 4000, "/shop/canal?finish=moss&size=table")


async def bag(server):
  _, head = await first(server.port, "/shop/bag?_format=patch", b"item=stair.brass.table&many=2")
  return await repeated(server, 4000, "/shop/yours?_format=patch", cookie=cookie(head))


async def job(server):
  return await repeated(server, 1600, "/jobs/j1")


async def draft(server):
  return await repeated(server, 1600, "/jobs/j1/draft?_format=patch", b"treatment.kind=textile")


async def long_page(server):
  return await repeated(server, 160, "/ledger?shown=2000")


async def held(server):
  page, _ = await first(server.port, "/stock", cookie="name=ada", accept_encoding="identity")
  return re.search(r'data-holds="([^"]*)"', page.decode())[1]


async def same_parts(server):
  return await repeated(server, 6000, "/stock?_format=patch", cookie="name=ada", surface_holds=await held(server))


async def one_part(server):
  old = re.sub("goods=[^,]*", "goods=0", await held(server))
  return await repeated(server, 4000, "/stock?_format=patch", cookie="name=ada", surface_holds=old)


async def pointers(server):
  guests = [cookie((await first(server.port, "/supper"))[1]) for _ in range(PEOPLE)]
  streams = [await connect(server.port) for _ in guests]
  for line, who in zip(streams, guests, strict=True):
    await line.ask("/supper/live", cookie=who, accept_encoding="gzip")

  async def drain(line):
    while await line.hears.read(65536):
      pass

  listening = [asyncio.create_task(drain(line)) for line in streams]
  mover = None
  try:
    await asyncio.sleep(0.2)
    before, moves = seconds(server), 4000
    mover = await connect(server.port)
    for n in range(moves):
      await mover.read("/supper/at", f"table={n % 6}&x={n % 100}&y=50".encode(), cookie=guests[n % PEOPLE])
    await asyncio.sleep(0.1)
    if any(task.done() for task in listening):
      raise Unanswered("/supper/live closed early")
    return 100 * 1000 * (seconds(server) - before) / (moves * (PEOPLE - 1))
  finally:
    for line in [*streams, *([mover] if mover else [])]:
      line.says.close()
    for task in listening:
      task.cancel()
    await asyncio.gather(*listening, return_exceptions=True)


async def visitors(server):
  async def one():
    line = await connect(server.port)
    for _ in range(500):
      await line.read("/shop/bag?_format=patch", b"item=stair.brass.table&many=1")
    line.says.close()

  await first(server.port, "/shop/bag?_format=patch", b"item=stair.brass.table&many=1")
  before = Load(server).megabytes()
  await asyncio.gather(*(one() for _ in range(8)))
  return 1000 * (Load(server).megabytes() - before) / 4000


async def left_open(server):
  holds = await held(server)
  before = Load(server).megabytes()
  lines = []
  for n in range(OPEN):
    line = await connect(server.port)
    await line.ask(f"/surface/live?of=%2Fstock&holds={holds.replace(',', '%2C')}", cookie=f"name=p{n}", accept_encoding="gzip")
    lines.append(line)
  await asyncio.sleep(0.5)
  kept = 1000 * (Load(server).megabytes() - before) / OPEN
  for line in lines:
    line.says.close()
  return kept


async def idle(server):
  await asyncio.sleep(0.2)
  return Load(server).megabytes()


SCENES = [
  ("A cached product page", "storefront", "processor", product),
  ("One person's bag and prices", "storefront", "processor", bag),
  ("A long form as a page", "workshop", "processor", job),
  ("The same form after an answer", "workshop", "processor", draft),
  ("A page of 2,000 rows", "pressure", "processor", long_page),
  ("A page asked for again, nothing changed", "pressure", "processor", same_parts),
  ("The same, one part changed", "pressure", "processor", one_part),
  ("100 pointer moves drawn for others", "seating", "processor", pointers),
  ("Memory after starting", "storefront", "memory", idle),
  ("Memory kept for each visitor with a bag", "storefront", "kept", visitors),
  ("Memory for each live page left open", "pressure", "kept", left_open),
]
FRESH = {idle, pointers, visitors, left_open}


@dataclass
class Side:
  root: Path
  at: Path
  ran: dict = field(default_factory=dict)
  going: dict = field(default_factory=dict)

  def has(self, app):
    return any((self.root / kind / app).is_dir() for kind in ("apps", "examples"))

  def exe(self, app):
    return self.at / "bin" / app

  def env(self, app, build=None):
    kept = self.at / app
    return plain_env(SURFACE_BUILD=str(build or kept / "build"), SURFACE_STORE=str(kept / "store"), SURFACE_TEST="1")

  def compile(self):
    self.apps = sorted({app for _, app, _, _ in SCENES if self.has(app)})
    (self.at / "bin").mkdir(parents=True)
    print(f"building {', '.join(self.apps)} in {self.root}", file=sys.stderr, flush=True)
    build = ["cargo", "build", "-q", "--release", *(f"-p{app}" for app in self.apps)]
    # Cargo takes one checkout's crates for another's when they share a target directory.
    target = self.root / "target"
    env = os.environ | {"CARGO_TARGET_DIR": str(target)}
    subprocess.run([*build, "--lib"], cwd=self.root, env=env, check=True)
    # Cargo links as many programs at once as there are cores, and each link takes gigabytes.
    subprocess.run([*build, "-j1"], cwd=self.root, env=env, check=True)
    for app in self.apps:
      shutil.copy2(target / "release" / app, self.exe(app))

  def build(self, app, into=None):
    (self.at / app).mkdir(parents=True, exist_ok=True)
    if into is not None and into.exists():
      shutil.rmtree(into)
    at = time.perf_counter()
    made = subprocess.run([self.exe(app), "build"], cwd=self.at / app, env=self.env(app, into), capture_output=True, text=True, check=False)
    if made.returncode:
      sys.exit(made.stdout + made.stderr)
    return 1000 * (time.perf_counter() - at)

  def serve(self, app):
    at = time.perf_counter()
    server = Server([self.exe(app), "serve"], self.at / f"{app}-{uuid4().hex}.log", self.env(app), self.at / app)
    return server, 1000 * (time.perf_counter() - at)

  def run(self, app, scene):
    if scene in FRESH:
      server, _ = self.serve(app)
      with server:
        return asyncio.run(scene(server))
    if app not in self.going:
      self.going[app] = self.serve(app)[0]
    return asyncio.run(scene(self.going[app]))

  def take(self, name, figure):
    self.ran[name] = min(figure, self.ran.get(name, figure))

  def stop(self):
    for server in self.going.values():
      server.stop()


def worse(kind, was, now):
  share, least, _, _ = KINDS[kind]
  return now > was * (1 + share) and now - was > least


def shown(kind, figure):
  _, _, unit, places = KINDS[kind]
  return "" if figure is None else f"{figure:.{places}f} {unit}"


def table(rows, compared):
  lines = ["| What | This branch |" + (" Before | |" if compared else ""), "| --- | ---: |" + (" ---: | --- |" if compared else "")]
  for name, kind, now, was, verdict in rows:
    lines.append(f"| {name} | {shown(kind, now)} |" + (f" {shown(kind, was)} | {verdict} |" if compared else ""))
  return "\n".join(lines) + "\n"


def main():
  asked = argparse.ArgumentParser()
  asked.add_argument("--against", type=Path, help="another checkout to compare with")
  asked = asked.parse_args()
  with tempfile.TemporaryDirectory(prefix="surface-cost-") as at:
    here = Side(ROOT, Path(at) / "here")
    sides = [here] + ([Side(asked.against.resolve(), Path(at) / "before")] if asked.against else [])
    for side in sides:
      side.compile()
    jobs = [
      (name, kind, lambda side, app=app, scene=scene: side.run(app, scene) if side.has(app) else None) for name, app, kind, scene in SCENES
    ]
    jobs += [
      ("Building the workshop's views", "time", lambda side: side.build("workshop", side.at / "workshop-build")),
      ("Starting the workshop", "time", start),
      ("The workshop's program", "program", lambda side: side.exe("workshop").stat().st_size / 1e6),
    ]
    for side in sides:
      for app in side.apps:
        side.build(app)

    def measure(selected, rounds):
      for turn in range(rounds):
        for name, _, job_of in selected:
          for side in sides if turn % 2 else sides[::-1]:
            try:
              figure = job_of(side)
            except Unanswered:
              if side is here:
                raise
              continue
            if figure is not None:
              side.take(name, figure)

    try:
      measure(jobs, ROUNDS)
      if len(sides) > 1:
        shared = here.ran.keys() & sides[1].ran.keys()
        again = [job for job in jobs if job[1] != "program" and job[0] in shared and worse(job[1], sides[1].ran[job[0]], here.ran[job[0]])]
        if again:
          for name, _, _ in again:
            for side in sides:
              side.ran.pop(name, None)
          measure(again, 2 * ROUNDS)
    finally:
      for side in sides:
        side.stop()
    rows, failed = [], []
    for name, kind, _ in jobs:
      if name not in here.ran:
        continue
      now, was = here.ran[name], sides[1].ran.get(name) if len(sides) > 1 else None
      verdict = "new" if was is None else f"{100 * (now / was - 1):+.0f}%" if was else ""
      if was is not None and worse(kind, was, now):
        failed.append(name)
        verdict = f"**{verdict}**"
      rows.append((name, kind, now, was, verdict))
    said = table(rows, len(sides) > 1)
    print(said)
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
      with Path(summary).open("a") as out:
        out.write(f"### What it costs to run\n\n{said}\n")
    if failed:
      sys.exit(f"costs more than before: {', '.join(failed)}")


def start(side):
  server, took = side.serve("workshop")
  server.stop()
  return took


if __name__ == "__main__":
  main()
