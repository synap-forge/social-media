"""Fine-tune the model on the labelled posts, test it on posts it did not see, and export it to ONNX."""

import argparse
import collections
import json
import random
from pathlib import Path

import numpy as np
import onnxruntime as ort
import torch
from transformers import AutoModelForSequenceClassification, AutoTokenizer

from categories import NAMES

HERE = Path(__file__).parent


def split(rows, seed):
    """A fifth of each category is kept aside, the same posts on every run with the same seed."""
    by_label = collections.defaultdict(list)
    for row in rows:
        by_label[row["label"]].append(row)
    train, test = [], []
    for label in sorted(by_label):
        group = by_label[label]
        random.Random(seed).shuffle(group)
        cut = max(1, round(len(group) * 0.2))
        test += group[:cut]
        train += group[cut:]
    return train, test


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--data", type=Path, default=HERE / "data" / "posts.jsonl")
    args.add_argument("--model", default="sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2")
    args.add_argument("--out", type=Path, default=HERE / "out")
    args.add_argument("--epochs", type=int, default=4)
    args.add_argument("--batch", type=int, default=16)
    args.add_argument("--lr", type=float, default=3e-5)
    args.add_argument("--length", type=int, default=128)
    args.add_argument("--seed", type=int, default=1)
    args = args.parse_args()

    rows = [json.loads(line) for line in args.data.read_text().splitlines()]
    rows = [r for r in rows if r["label"] in NAMES]
    counts = collections.Counter(r["label"] for r in rows)
    print(f"{len(rows)} labelled posts: {dict(counts.most_common())}")
    if len(rows) < 20:
        raise SystemExit("Label more posts first: at least 20 to run, several hundred to be useful.")
    thin = [name for name in NAMES if counts[name] < 30]
    if thin:
        print(f"warning: under 30 examples, expect poor results for: {', '.join(thin)}")

    random.seed(args.seed)
    torch.manual_seed(args.seed)
    train, test = split(rows, args.seed)
    device = "mps" if torch.backends.mps.is_available() else "cpu"
    tokenizer = AutoTokenizer.from_pretrained(args.model)
    model = AutoModelForSequenceClassification.from_pretrained(args.model, num_labels=len(NAMES), dtype=torch.float32)
    model.to(device)

    def encode(batch):
        return tokenizer([r["text"] for r in batch], padding=True, truncation=True, max_length=args.length, return_tensors="pt")

    # Rare categories weigh more, so the model cannot do well by always answering the common ones.
    seen = collections.Counter(r["label"] for r in train)
    weights = torch.tensor([(len(train) / (len(NAMES) * seen[n])) ** 0.5 if seen[n] else 0.0 for n in NAMES], device=device)
    loss_of = torch.nn.CrossEntropyLoss(weight=weights)
    optimizer = torch.optim.AdamW(model.parameters(), lr=args.lr, weight_decay=0.01)

    print(f"training on {len(train)}, testing on {len(test)}, device {device}")
    for epoch in range(args.epochs):
        model.train()
        random.shuffle(train)
        total = 0.0
        for start in range(0, len(train), args.batch):
            batch = train[start : start + args.batch]
            target = torch.tensor([NAMES.index(r["label"]) for r in batch], device=device)
            loss = loss_of(model(**encode(batch).to(device)).logits, target)
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
            total += loss.item() * len(batch)
        print(f"epoch {epoch + 1}/{args.epochs} loss {total / len(train):.3f}")

    model.to("cpu").eval()
    args.out.mkdir(parents=True, exist_ok=True)
    model.save_pretrained(args.out)
    tokenizer.save_pretrained(args.out)

    model.config.return_dict = False
    example = encode(train[:2])
    axes = {0: "batch", 1: "tokens"}
    onnx_path = args.out / "model.onnx"
    torch.onnx.export(
        model, (example["input_ids"], example["attention_mask"]), str(onnx_path),
        input_names=["input_ids", "attention_mask"], output_names=["logits"],
        dynamic_axes={"input_ids": axes, "attention_mask": axes, "logits": {0: "batch"}},
        opset_version=17, dynamo=False,
    )

    # The score is measured on the exported file, which is what the Flink job will run.
    session = ort.InferenceSession(str(onnx_path), providers=["CPUExecutionProvider"])
    predicted = []
    for row in test:
        feed = encode([row])
        logits = session.run(None, {k: feed[k].numpy() for k in ("input_ids", "attention_mask")})[0]
        predicted.append(NAMES[int(np.argmax(logits))])

    right = sum(p == r["label"] for p, r in zip(predicted, test))
    print(f"\nright on unseen posts: {right} of {len(test)} ({100 * right / len(test):.0f}%)")
    print(f"{'category':12}{'found':>10}{'precision':>12}")
    for name in NAMES:
        actual = sum(r["label"] == name for r in test)
        said = predicted.count(name)
        hit = sum(p == name == r["label"] for p, r in zip(predicted, test))
        print(f"{name:12}{f'{hit}/{actual}':>10}{f'{hit}/{said}':>12}")
    print(f"\nmodel saved in {args.out}")


if __name__ == "__main__":
    main()
