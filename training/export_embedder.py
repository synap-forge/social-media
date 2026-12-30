"""The search model: the published multilingual MiniLM, not fine-tuned, as int8 ONNX files that return a unit vector.

Two files with the same weights: model.int8.onnx takes a post of any length (the Flink job), query.int8.onnx takes a query
padded to 64 tokens (the dashboard server, whose engine needs fixed shapes).

Usage: .venv/bin/python export_embedder.py [out_dir]  (default embed/; also writes the expected results of the parity
tests when run inside the project)
"""

import base64
import sys
from pathlib import Path

import numpy as np
import onnxruntime as ort
import torch
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import AutoModel, AutoTokenizer

BASE = "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2"
REVISION = "e8f8c211226b894fcb81acc59f3b34ba3efd5f42"
QUERY_TOKENS = 64  # TOKENS in the dashboard server's search.rs
HERE = Path(__file__).parent
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "embed"
OUT.mkdir(parents=True, exist_ok=True)


class Embedder(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, input_ids, attention_mask):
        hidden = self.model(input_ids=input_ids, attention_mask=attention_mask)[0]
        mask = attention_mask.unsqueeze(-1).to(hidden.dtype)
        return torch.nn.functional.normalize((hidden * mask).sum(1) / mask.sum(1), dim=1)


tok = AutoTokenizer.from_pretrained(BASE, revision=REVISION)
tok.save_pretrained(OUT)
model = AutoModel.from_pretrained(BASE, revision=REVISION, dtype=torch.float32, attn_implementation="eager").eval()
model.config.return_dict = False


def export(name, example, dynamic_axes):
    full = OUT / "full.onnx"
    torch.onnx.export(Embedder(model).eval(), (example["input_ids"], example["attention_mask"]), str(full),
                      input_names=["input_ids", "attention_mask"], output_names=["embedding"],
                      dynamic_axes=dynamic_axes, opset_version=17, dynamo=False)
    quantize_dynamic(full, OUT / name, weight_type=QuantType.QInt8)
    full.unlink()
    return ort.InferenceSession(str(OUT / name), providers=["CPUExecutionProvider"])


axes = {0: "batch", 1: "tokens"}
posts = export("model.int8.onnx",
               tok(["a short one", "a somewhat longer example sentence"], padding=True, return_tensors="pt"),
               {"input_ids": axes, "attention_mask": axes, "embedding": {0: "batch"}})
padded = {"truncation": True, "max_length": QUERY_TOKENS, "padding": "max_length"}
queries = export("query.int8.onnx", tok(["a query"], return_tensors="pt", **padded), None)

texts = [  # made-up sentences, never real posts
    "Heavy snow expected tonight, roads will be icy by morning.",
    "Le métro est en panne ce matin, évitez la ligne 2.",
    "Mañana hay un concierto gratis en la plaza principal.",
    "市議会は来年度の予算案を可決しました。",
    "Полиция ищет свидетелей аварии на мосту.",
    "Fresh bread and great coffee at the little bakery around the corner 🥐☕",
    "word " * 300,
]


def parity(session, target, **tokenising):
    """What Python makes of the sentences, as the bytes that would be stored."""
    if not target.parent.parent.exists():
        return  # an image build: there are no tests to feed
    lines = []
    for text in texts:
        x = tok([text], return_tensors="np", **tokenising)
        vector = session.run(None, {k: x[k].astype(np.int64) for k in ("input_ids", "attention_mask")})[0][0]
        stored = np.clip(np.floor(vector * (127 / 0.25) + 0.5), -127, 127).astype(np.int8)
        lines.append(f"{base64.b64encode(stored.tobytes()).decode()}\t{text}\n")
    target.parent.mkdir(exist_ok=True)
    target.write_text("".join(lines))


parity(posts, HERE.parent / "flink-jobs/post-embedding/src/test/resources/parity.tsv", truncation=True, max_length=128)
parity(queries, HERE.parent / "collectors/bins/dashboard-server/testdata/query_parity.tsv", **padded)
print(f"wrote {OUT}/model.int8.onnx, query.int8.onnx and tokenizer.json")
