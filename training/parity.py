"""After retraining: rewrite the expected results of the Java parity test (made-up sentences, never real posts).

Usage: .venv/bin/python parity.py  (needs out/model.int8.onnx, made from out/model.onnx if it is missing or older)
"""

from pathlib import Path

import numpy as np
import onnxruntime as ort
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import AutoTokenizer

from categories import NAMES

HERE = Path(__file__).parent
full, small = HERE / "out" / "model.onnx", HERE / "out" / "model.int8.onnx"
if not small.exists() or small.stat().st_mtime < full.stat().st_mtime:
    quantize_dynamic(full, small, weight_type=QuantType.QInt8)
texts = [
    "Heavy snow expected tonight, roads will be icy by morning.",
    "The home team won 3-1 after a late goal in the second half.",
    "Le métro est en panne ce matin, évitez la ligne 2.",
    "Mañana hay un concierto gratis en la plaza principal.",
    "市議会は来年度の予算案を可決しました。",
    "Полиция ищет свидетелей аварии на мосту.",
    "Fresh bread and great coffee at the little bakery around the corner 🥐☕",
    "The central bank kept interest rates unchanged today.",
    "word " * 300,
]
tok = AutoTokenizer.from_pretrained(HERE / "out")
s = ort.InferenceSession(str(small), providers=["CPUExecutionProvider"])
lines = []
for t in texts:
    x = tok([t], truncation=True, max_length=128, return_tensors="np")
    out = s.run(None, {k: x[k].astype(np.int64) for k in ("input_ids", "attention_mask")})[0][0]
    p = np.exp(out - out.max()); p /= p.sum()
    lines.append(f"{NAMES[int(out.argmax())]}\t{p.max():.6f}\t{t}\n")
target = HERE.parent / "flink-jobs/post-category/src/test/resources/parity.tsv"
target.write_text("".join(lines))
print(f"wrote {len(lines)} expected results to {target}")
