import json
import re
import shutil
import subprocess

from engine import browser
from harness import ROOT, App, Server, check, finish, plain_env, told, tool

STEPS = json.loads((ROOT / "apps/site/start.json").read_text())


class Shelf:
    def __init__(self, at, cargo_surface):
        self.at, self.cargo_surface, self.app = at, cargo_surface, at / "shelf"
        self.keep = ROOT / "target/start"
        self.env = plain_env(CARGO_TARGET_DIR=str(self.keep), CARGO_NET_OFFLINE="true")

    def run(self, *args):
        cwd = self.app if self.app.exists() else self.at
        return subprocess.run([self.cargo_surface, *args], cwd=cwd, env=self.env, capture_output=True, text=True, timeout=300, check=False)

    def step(self, line, *more):
        return self.run(*line.split()[1:], *more)


def skills_are_written(shelf):
    said = shelf.run("skill")
    skills = {name: (ROOT / f"crates/cargo-surface/skills/{name}/SKILL.md").read_text() for name in ("surface", "surface-kit")}
    source = re.search(r'repository = "(.*)"', (ROOT / "Cargo.toml").read_text())[1]
    check("the skill installs from the repository this is", STEPS["install"].replace("{from}", source) in skills["surface"])
    check(
        "both skills can be put in a project",
        all((shelf.app / f".claude/skills/{name}/SKILL.md").read_text() == text for name, text in skills.items()),
        told(said),
    )
    for name, code in re.findall(r"```\w+ (app/ui/stages/\S+)\n(.*?)```", skills["surface-kit"], re.DOTALL):
        (shelf.app / name).parent.mkdir(parents=True, exist_ok=True)
        (shelf.app / name).write_text(code)
    said, guide = shelf.run("check"), shelf.run("parts", "stages")
    check(
        "the component the skill writes holds, and has its own guide",
        said.returncode == 0 and "<Stages" in guide.stdout,
        told(said) + told(guide),
    )


def the_mistake(shelf):
    step = STEPS["broken"]
    file = shelf.app / step["file"]
    good = file.read_text()
    file.write_text(good.replace(step["find"], step["put"]))
    said = shelf.run("check")
    file.write_text(good)
    words = told(said).replace(f"{shelf.app}/", "")
    check("the mistake is told of in the words the page has", said.returncode != 0 and "\n".join(step["says"]) in words, words)


def the_edits(shelf):
    for step in STEPS["edits"]:
        file = shelf.app / step["file"]
        near, code = step.get("after") or step["before"], "\n".join(step["code"]) + "\n"
        was = file.read_text()
        check(f"there is one place {step['place']}", was.count(near) == 1, near)
        file.write_text(was.replace(near, near + code if "after" in step else code + near))
    said = shelf.run("check")
    check("the views hold after every step", said.returncode == 0, told(said))


def the_release(shelf):
    said = shelf.step(STEPS["release"][0])
    check("it makes a release", said.returncode == 0, told(said))
    with Server([shelf.keep / "debug/shelf", "serve"], shelf.at / "serve.txt", shelf.env, shelf.app) as server, browser() as b:
        page = App(b, server).page()
        page.goto("/")
        page.click("text=Snow Diaries")
        page.fill("[name=lent]", "Narelle")
        with page.expect_response(lambda r: r.request.method == "POST") as sent:
            page.click("text=Save")
        sent.value.finished()
        page.click("text=Reading list")
        page.wait_for_selector("text=Lent to Narelle")
        check("and the new field does what the page says", True)


if __name__ == "__main__":
    with tool() as (cargo_surface, at):
        shelf = Shelf(at, cargo_surface)
        said = shelf.step(STEPS["make"][0], "--path", ROOT)
        check("a new app is written", said.returncode == 0, told(said))
        shutil.copy(ROOT / "Cargo.lock", shelf.app)
        said = subprocess.run(["cargo", "fmt", "--check"], cwd=shelf.app, capture_output=True, text=True, check=False)
        check("it is written as cargo fmt writes it", said.returncode == 0, told(said))
        skills_are_written(shelf)
        the_mistake(shelf)
        the_edits(shelf)
        the_release(shelf)
    finish("every step of getting started works")
