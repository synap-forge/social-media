"""Save recent posts from the public dashboard API for labelling. Adds to the file; never repeats a text."""

import argparse
import json
import random
import re
import urllib.request
from pathlib import Path

API = "https://api.cognitivebridge.ai/dashboard/api"


def get(path):
    request = urllib.request.Request(API + path, headers={"User-Agent": "sample-client"})
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)["data"]


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--n", type=int, default=1000, help="how many new posts to add")
    args.add_argument("--out", type=Path, default=Path(__file__).parent / "data" / "posts.jsonl")
    args.add_argument("--match", help="keep only posts matching this regular expression (any case), to find rare topics")
    args = args.parse_args()
    wanted = re.compile(args.match or "", re.IGNORECASE)

    seen = set()
    if args.out.exists():
        seen = {json.loads(line)["text"] for line in args.out.read_text().splitlines()}

    pools = []
    for city in get("/cities"):
        posts = get(f"/cities/{city['id']}/posts")
        posts = posts if isinstance(posts, list) else posts["posts"]
        random.shuffle(posts)
        pools.append(posts)

    # One from each city in turn, so the big cities do not fill the sample.
    added = []
    while len(added) < args.n and any(pools):
        for pool in pools:
            if pool and len(added) < args.n:
                text = pool.pop()["text"]
                if text not in seen and wanted.search(text):
                    seen.add(text)
                    added.append(text)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("a") as file:
        for text in added:
            file.write(json.dumps({"text": text, "label": None}, ensure_ascii=False) + "\n")
    print(f"added {len(added)} posts, {len(seen)} in {args.out}")


if __name__ == "__main__":
    main()
