//! Semantic search: a visitor's query becomes a vector with the same model the Flink `post-embedding` job uses for posts,
//! and posts are ranked by how close their vectors are. The model runs in this process, in pure Rust (`tract`).

use std::path::Path;
use std::sync::Arc;
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};
use tract_onnx::prelude::*;

/// Stored next to each post's vector (`post_vectors.model`); only vectors of this model can be compared with a query.
pub const MODEL: &str = "minilm-l12-v2-int8";
/// Numbers in a vector.
pub const SIZE: usize = 384;
/// The query model's fixed input length (`training/export_embedder.py`). Longer queries are cut.
const TOKENS: usize = 64;

/// The model in production, a stand-in in the tests.
pub trait Embedder: Send + Sync + 'static {
    /// The meaning of a text, rounded to bytes the way the stored vectors are.
    fn embed(&self, text: &str) -> Result<Vec<i8>, String>;
}

pub struct Model {
    tokenizer: Tokenizer,
    model: Arc<TypedRunnableModel>,
}

impl Model {
    /// Reads `query.int8.onnx` and `tokenizer.json` from a folder.
    pub fn load(directory: &Path) -> Result<Self, String> {
        let failed = |e: &dyn std::fmt::Display| {
            format!(
                "cannot load the search model from {}: {e}",
                directory.display()
            )
        };
        let mut tokenizer =
            Tokenizer::from_file(directory.join("tokenizer.json")).map_err(|e| failed(&e))?;
        let pad_id = tokenizer
            .token_to_id("<pad>")
            .ok_or_else(|| failed(&"the tokenizer has no <pad>"))?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: TOKENS,
                ..Default::default()
            }))
            .map_err(|e| failed(&e))?;
        tokenizer.with_padding(Some(PaddingParams {
            strategy: PaddingStrategy::Fixed(TOKENS),
            pad_id,
            pad_token: "<pad>".into(),
            ..Default::default()
        }));
        let model = tract_onnx::onnx()
            .model_for_path(directory.join("query.int8.onnx"))
            .and_then(InferenceModel::into_optimized)
            .and_then(TypedModel::into_runnable)
            .map_err(|e| failed(&e))?;
        Ok(Self { tokenizer, model })
    }
}

impl Embedder for Model {
    fn embed(&self, text: &str) -> Result<Vec<i8>, String> {
        // The errors carry no part of the query: it is not to end up in a log.
        let encoded = self
            .tokenizer
            .encode(text, true)
            .map_err(|_| "cannot tokenise the query".to_string())?;
        let input = |values: &[u32]| -> TractResult<TValue> {
            let values: Vec<i64> = values.iter().map(|&v| i64::from(v)).collect();
            Ok(Tensor::from_shape(&[1, TOKENS], &values)?.into())
        };
        let run = || -> TractResult<Vec<i8>> {
            let output = self.model.run(tvec!(
                input(encoded.get_ids())?,
                input(encoded.get_attention_mask())?
            ))?;
            Ok(output[0]
                .to_plain_array_view::<f32>()?
                .iter()
                .map(|&v| quantise(v))
                .collect())
        };
        run().map_err(|e| format!("the model failed: {e}"))
    }
}

/// As in the Flink job: components of a unit vector stay inside +-0.25, so that range gets the steps of a byte.
fn quantise(v: f32) -> i8 {
    (v * (127.0 / 0.25)).round().clamp(-127.0, 127.0) as i8
}

/// The cosine of two vectors: 1 for the same direction.
pub fn similarity(a: &[i8], b: &[i8]) -> f32 {
    let dot = |a: &[i8], b: &[i8]| -> f32 {
        a.iter()
            .zip(b)
            .map(|(&x, &y)| i32::from(x) * i32::from(y))
            .sum::<i32>() as f32
    };
    let norms = (dot(a, a) * dot(b, b)).sqrt();
    if norms == 0.0 { 0.0 } else { dot(a, b) / norms }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// query_parity.tsv holds what Python makes of made-up sentences; this engine must point the same way.
    #[test]
    fn agrees_with_python() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let directory = root.join("../../../training/embed");
        // The model is not in Git, so this is skipped where it has not been exported.
        if !directory.join("query.int8.onnx").exists() {
            eprintln!("skipped: no exported model");
            return;
        }
        let model = Model::load(&directory).unwrap();
        for line in std::fs::read_to_string(root.join("testdata/query_parity.tsv"))
            .unwrap()
            .lines()
        {
            let (expected, text) = line.split_once('\t').unwrap();
            let expected: Vec<i8> = base64::engine::Engine::decode(
                &base64::engine::general_purpose::STANDARD,
                expected,
            )
            .unwrap()
            .into_iter()
            .map(|b| b as i8)
            .collect();
            let actual = model.embed(text).unwrap();
            assert_eq!(actual.len(), SIZE);
            // The two engines round inside the int8 layers differently, so not byte for byte.
            assert!(similarity(&actual, &expected) > 0.98, "{text}");
        }
    }
}
