"""Label posts one at a time. Every answer is saved at once, so quit and come back whenever you like."""

import argparse
import json
from pathlib import Path

from categories import CATEGORIES, NAMES


def save(path, rows):
    part = path.with_suffix(".part")
    part.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows))
    part.replace(path)


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--file", type=Path, default=Path(__file__).parent / "data" / "posts.jsonl")
    path = args.parse_args().file
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    menu = "  ".join(f"{i}={name}" for i, (name, _) in enumerate(CATEGORIES))
    done = sum(r["label"] in NAMES for r in rows)

    for row in rows:
        if row["label"] is not None:
            continue
        print(f"\n--- {done} labelled of {len(rows)} ---\n{row['text']}\n\n{menu}\ns=skip  q=quit")
        while True:
            answer = input("> ").strip().lower()
            if answer in ("q", "s") or (answer.isdigit() and int(answer) < len(NAMES)):
                break
        if answer == "q":
            break
        row["label"] = "skip" if answer == "s" else NAMES[int(answer)]
        done += answer != "s"
        save(path, rows)
    print(f"{done} labelled")


if __name__ == "__main__":
    main()
