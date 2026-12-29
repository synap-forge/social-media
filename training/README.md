# Category model for city posts

Trains `paraphrase-multilingual-MiniLM-L12-v2` to give a city post one of the categories in `categories.py`.

```sh
python3.12 -m venv .venv && .venv/bin/pip install -r requirements.txt
.venv/bin/python sample.py --n 1000   # posts from the public API into data/posts.jsonl
.venv/bin/python label.py             # one key per post; quit and resume at any time
.venv/bin/python train.py             # trains, tests on a fifth kept aside, writes out/model.onnx
```

`data/` holds real people's posts and is not committed. A post deleted on Bluesky is not removed from it, so delete the file when training is finished.
