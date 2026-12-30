"""Check the live topic tags by hand (#411).

    python check.py --draw   # takes about 100 tagged posts from the public API into data/check.jsonl
    python check.py          # shows them one by one: is the tag right? Quit and resume at any time.
    python check.py --report # accuracy so far, by topic and by language

data/check.jsonl holds real posts: it is not in Git; delete it when the check is done.
"""

import argparse
import collections
import json
import random
import urllib.request
from pathlib import Path

from categories import NAMES

FILE = Path(__file__).parent / "data" / "check.jsonl"
SITE = "https://demo.cognitivebridge.ai"


def get(path):
    request = urllib.request.Request(SITE + path, headers={"user-agent": "city-voices-check"})
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)["data"]


def language(post):
    return (post["languages"][0].split("-")[0].lower() if post["languages"] else "") or "unknown"


def mixed(posts, count):
    """Takes turns between the languages, so English does not crowd the others out."""
    groups = collections.defaultdict(list)
    for post in random.sample(posts, len(posts)):
        groups[language(post)].append(post)
    queues = sorted(groups.values(), key=len, reverse=True)
    chosen = []
    while len(chosen) < count and any(queues):
        for queue in queues:
            if queue and len(chosen) < count:
                chosen.append(queue.pop())
    return chosen


def draw(total):
    if FILE.exists():
        raise SystemExit(f"{FILE} is already there: finish it, or delete it to draw again")
    volume = {c["category"]: c["posts"] for c in get("/api/categories")}
    pools = {}
    for name, posts in volume.items():
        pages = range((posts + 99) // 100)
        found = []
        for page in random.sample(pages, min(4, len(pages))):
            found += get(f"/api/categories/{name}/posts/{page}")["posts"]
        pools[name] = found
    # The same number from every topic; what a small topic cannot give goes to the others.
    share = collections.Counter()
    while sum(share.values()) < total and any(share[n] < len(p) for n, p in pools.items()):
        for name, pool in pools.items():
            if share[name] < len(pool) and sum(share.values()) < total:
                share[name] += 1
    rows = [
        {"text": p["text"], "lang": language(p), "tag": name, "volume": volume[name], "right": None}
        for name, pool in pools.items()
        for p in mixed(pool, share[name])
    ]
    random.shuffle(rows)
    FILE.parent.mkdir(exist_ok=True)
    save(rows)
    print(f"{len(rows)} posts in {FILE}")
    print("by topic:", dict(share.most_common()))
    print("by language:", dict(collections.Counter(r["lang"] for r in rows).most_common()))


def load():
    if not FILE.exists():
        raise SystemExit("Draw the posts first: python check.py --draw")
    return [json.loads(line) for line in FILE.read_text().splitlines()]


def save(rows):
    FILE.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows))


def check(rows):
    todo = [r for r in rows if r["right"] is None]
    menu = "  ".join(f"{i + 1}={name}" for i, name in enumerate(NAMES))
    for number, row in enumerate(todo, 1):
        # Post text is from strangers: control characters must not reach the terminal.
        text = "".join(c if c.isprintable() or c == "\n" else " " for c in row["text"])
        print(f"\n--- {number} of {len(todo)} · {row['lang']} ---\n{text}\n\n    tag: {row['tag']}")
        answer = ""
        while answer not in ("y", "n", "s", "q"):
            answer = input("Right? y = yes, n = no, s = cannot tell, q = quit: ").strip().lower()
        if answer == "q":
            break
        if answer == "n":
            print(menu)
            pick = input("Which is right? number, or Enter to skip: ").strip()
            if pick.isdigit() and 1 <= int(pick) <= len(NAMES):
                row["should_be"] = NAMES[int(pick) - 1]
        row["right"] = {"y": True, "n": False, "s": "unsure"}[answer]
        save(rows)
    report(rows)


def report(rows):
    judged = [r for r in rows if isinstance(r["right"], bool)]
    if not judged:
        raise SystemExit("Nothing checked yet.")

    def score(group):
        right = sum(r["right"] for r in group)
        return f"{right}/{len(group)} ({100 * right // len(group)}%)"

    def by(key):
        groups = collections.defaultdict(list)
        for row in judged:
            groups[row[key]].append(row)
        for name, group in sorted(groups.items(), key=lambda g: -len(g[1])):
            print(f"  {name:12}{score(group)}")

    print(f"\nchecked {len(judged)} of {len(rows)}; right: {score(judged)}")
    # Topics were drawn in equal numbers, so the figure for the site weighs each by how many posts it has.
    topics = collections.defaultdict(list)
    volume = {}
    for row in judged:
        topics[row["tag"]].append(row["right"])
        volume[row["tag"]] = row["volume"]
    weighted = sum(volume[t] * sum(v) / len(v) for t, v in topics.items()) / sum(volume.values())
    print(f"right, weighed by how common each topic is: {100 * weighted:.0f}%")
    print("by topic:")
    by("tag")
    print("by language:")
    by("lang")


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("--draw", action="store_true")
    args.add_argument("--report", action="store_true")
    args.add_argument("--n", type=int, default=100)
    args = args.parse_args()
    if args.draw:
        draw(args.n)
    elif args.report:
        report(load())
    else:
        check(load())
