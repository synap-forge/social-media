"""The search model: the published multilingual MiniLM, not fine-tuned, as one int8 ONNX file that returns a unit vector.

Usage: .venv/bin/python export_embedder.py  (writes embed/ and the expected results of the Java parity test)
"""

import base64
from pathlib import Path

import numpy as np
import onnxruntime as ort
import torch
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import AutoModel, AutoTokenizer

BASE = "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2"
HERE = Path(__file__).parent
OUT = HERE / "embed"
OUT.mkdir(exist_ok=True)


class Embedder(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, input_ids, attention_mask):
        hidden = self.model(input_ids=input_ids, attention_mask=attention_mask)[0]
        mask = attention_mask.unsqueeze(-1).to(hidden.dtype)
        return torch.nn.functional.normalize((hidden * mask).sum(1) / mask.sum(1), dim=1)


tok = AutoTokenizer.from_pretrained(BASE)
tok.save_pretrained(OUT)
model = AutoModel.from_pretrained(BASE, dtype=torch.float32, attn_implementation="eager").eval()
model.config.return_dict = False
example = tok(["a short one", "a somewhat longer example sentence"], padding=True, return_tensors="pt")
axes = {0: "batch", 1: "tokens"}
full = OUT / "model.onnx"
torch.onnx.export(Embedder(model).eval(), (example["input_ids"], example["attention_mask"]), str(full),
                  input_names=["input_ids", "attention_mask"], output_names=["embedding"],
                  dynamic_axes={"input_ids": axes, "attention_mask": axes, "embedding": {0: "batch"}},
                  opset_version=17, dynamo=False)
quantize_dynamic(full, OUT / "model.int8.onnx", weight_type=QuantType.QInt8)
full.unlink()

session = ort.InferenceSession(str(OUT / "model.int8.onnx"), providers=["CPUExecutionProvider"])
texts = [  # made-up sentences, never real posts
    "Heavy snow expected tonight, roads will be icy by morning.",
    "Le métro est en panne ce matin, évitez la ligne 2.",
    "Mañana hay un concierto gratis en la plaza principal.",
    "市議会は来年度の予算案を可決しました。",
    "Полиция ищет свидетелей аварии на мосту.",
    "Fresh bread and great coffee at the little bakery around the corner 🥐☕",
    "word " * 300,
]
lines = []
for text in texts:
    x = tok([text], truncation=True, max_length=128, return_tensors="np")
    vector = session.run(None, {k: x[k].astype(np.int64) for k in ("input_ids", "attention_mask")})[0][0]
    stored = np.clip(np.floor(vector * (127 / 0.25) + 0.5), -127, 127).astype(np.int8)
    lines.append(f"{base64.b64encode(stored.tobytes()).decode()}\t{text}\n")
target = HERE.parent / "flink-jobs/post-embedding/src/test/resources/parity.tsv"
target.parent.mkdir(parents=True, exist_ok=True)
target.write_text("".join(lines))
print(f"wrote {OUT / 'model.int8.onnx'} and {len(lines)} expected results")
