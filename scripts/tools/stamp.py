import re
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
UNSTAMPED = re.compile(r'^version = "0\.0\.0"$(?!\nsource)', re.MULTILINE)


def calver(at):
    year, week, day = at.isocalendar()
    return f"{year % 100}.{week * 10 + day}.{at.hour * 3600 + at.minute * 60 + at.second}"


def committed():
    said = subprocess.run(["git", "show", "-s", "--format=%ct", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True)
    return datetime.fromtimestamp(int(said.stdout), UTC)


if __name__ == "__main__":
    version = calver(committed())
    texts = {ROOT / name: (ROOT / name).read_text() for name in ("Cargo.toml", "Cargo.lock")}
    if not all(UNSTAMPED.search(text) for text in texts.values()):
        sys.exit("Cargo.toml and Cargo.lock have to say 0.0.0 before they are stamped")
    for file, text in texts.items():
        file.write_text(UNSTAMPED.sub(f'version = "{version}"', text))
    print(version)
