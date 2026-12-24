import random
import sys

from engine import faults
from harness import check, finish, running

OWN = ["data-state", "aria-busy", "inert", "open", "data-filled", "aria-expanded", "data-version", "value", "checked", "selected"]
TELL = """(own) => {
    const now = (el) =>
        el.matches("input[type=checkbox],input[type=radio]") ? el.checked : el.matches("input,select,textarea") ? el.value : "";
    const tell = (el) => {
        if (el.nodeType === 3) return el.data;
        if (el.nodeType !== 1) return "";
        if (el.id === "tool-menu") return "menu";
        const at = [...el.attributes].filter((a) => !own.includes(a.name)).map((a) => a.name + "=" + a.value);
        const inside = el.localName === "textarea" ? "" : [...el.childNodes].map(tell).join("");
        return `<${el.localName} ${at.sort().join(" ")} v=${now(el)}>${inside}`;
    };
    return tell(document.querySelector("main"));
}"""
TURN = """([pick, word]) => {
    const fields = 'input:not([type=hidden]),select,textarea,button[formaction*="/draft"]';
    const all = [...document.querySelectorAll(`#job :is(${fields})`)].filter((x) => !x.disabled && !x.closest("fieldset[disabled]"));
    const el = all[Math.floor(pick * all.length)];
    const text = () => {
        if (el.type === "number") return String(Math.floor(word * 140) - 20);
        if (el.type === "date") return `2026-0${1 + Math.floor(word * 9)}-11`;
        return word < 0.15 ? "" : `words ${Math.floor(word * 1e4)}`;
    };
    if (el.localName === "button") {
        el.click();
    } else {
        if (el.type === "checkbox" || el.type === "radio") el.checked = el.type === "radio" || !el.checked;
        else if (el.localName === "select") el.selectedIndex = Math.floor(word * el.options.length);
        else el.value = text();
        el.dispatchEvent(new Event("change", { bubbles: true }));
    }
    return `${el.name || ""} ${el.localName}`;
}"""
IDLE = "()=>!document.querySelector('[aria-busy=true],form[data-state=pending]')"


def differs(has, wants):
    if has == wants:
        return ""
    at = next((i for i, (x, y) in enumerate(zip(has, wants, strict=False)) if x != y), min(len(has), len(wants)))
    near = slice(max(0, at - 120), at + 80)
    return f"has   …{has[near]}\n   wants …{wants[near]}"


class Answers:
    def __init__(self, page):
        self.whole, self.short, self.pages = [], [], 0
        page.on("requestfinished", self.heard)

    def heard(self, request):
        if "_format=patch" in request.url and request.method == "GET" and "surface-holds" not in request.headers:
            self.pages += 1
        if "/draft?" in request.url:
            answer = request.response()
            (self.short if "data-was" in answer.text() else self.whole).append(len(answer.body()))

    def told(self):
        def mean(sizes):
            return sum(sizes) // max(1, len(sizes))

        return (
            f"{len(self.short)} answers left something out ({mean(self.short)} bytes each), "
            f"{len(self.whole)} were whole ({mean(self.whole)} bytes), {self.pages} pages asked for again"
        )


def take_turns(app, turns, dice):
    page = app.watched()
    answers = Answers(page)
    fresh = page.context.new_page()
    page.goto("/jobs/j1?panel=alerts")
    page.wait_for_timeout(300)
    wrong = ""
    for n in range(turns):
        did = [page.evaluate(TURN, [dice.random(), dice.random()])]
        if dice.random() < 0.2:
            did.append(page.evaluate(TURN, [dice.random(), dice.random()]))
        page.wait_for_timeout(60)
        page.wait_for_function(IDLE)
        page.wait_for_timeout(40)
        fresh.goto(page.url, wait_until="commit")
        fresh.wait_for_selector("main .stage_tools", state="attached")
        fresh.wait_for_load_state("domcontentloaded")
        wrong = differs(page.evaluate(TELL, OWN), fresh.evaluate(TELL, OWN))
        if wrong:
            wrong = f"after {n + 1} turns, {' then '.join(did)}:\n   {wrong}"
            break
    print(answers.told())
    check("every answer leaves the page as a fresh one would be", not wrong, wrong)
    check("some answers left something out", bool(answers.short))
    errors = faults(app.errors)
    check("no page error", not errors, errors[:3])


if __name__ == "__main__":
    turns = int(sys.argv[1]) if len(sys.argv) > 1 else 80
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    with running("workshop") as app:
        take_turns(app, turns, random.Random(seed))
    finish(f"{turns} turns from seed {seed} hold")
