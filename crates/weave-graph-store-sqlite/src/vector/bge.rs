//! Offline `BAAI/bge-small-en-v1.5` embedding provider (Phase 8, P8.1):
//! pure-Rust `candle` inference over a local `config.json` +
//! `tokenizer.json` + `model.safetensors` triple. No ONNX/libtorch
//! runtime, and no network call at load or embed time — this module
//! never fetches the model; the caller supplies already-downloaded
//! files.

use std::path::Path;

use candle_core::{Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config as BertConfig, DTYPE};
use sha2::{Digest, Sha256};
use tokenizers::{EncodeOptions, TruncationParams};

use weave_graph_core::embedding::{EmbeddingError, EmbeddingProvider};

const DIMENSIONS: usize = 384;
const MODEL_NAME: &str = "bge-small-en-v1.5";

fn provider_err(context: &str, err: impl std::fmt::Display) -> EmbeddingError {
    EmbeddingError::Provider(format!("{context}: {err}"))
}

/// Loads the model from three local files already on disk. The
/// fingerprint folds in the model file's own SHA-256 (not a hardcoded
/// "known good" constant — this crate never bakes one in, matching
/// `weave slm pull`'s explicit-checksum discipline), so swapping the
/// file on disk changes the fingerprint and `validate_model_id`
/// (`vector.rs`) rejects the stale index instead of silently reusing it.
pub struct BgeEmbeddingProvider {
    model: BertModel,
    tokenizer: tokenizers::Tokenizer,
    device: Device,
    fingerprint: String,
    max_position_embeddings: usize,
}

impl std::fmt::Debug for BgeEmbeddingProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BgeEmbeddingProvider")
            .field("fingerprint", &self.fingerprint)
            .finish_non_exhaustive()
    }
}

impl BgeEmbeddingProvider {
    pub fn load(
        config_path: &Path,
        tokenizer_path: &Path,
        model_path: &Path,
    ) -> Result<Self, EmbeddingError> {
        let device = Device::Cpu;
        let config_bytes = std::fs::read(config_path)
            .map_err(|e| provider_err(&format!("reading {}", config_path.display()), e))?;
        let config: BertConfig = serde_json::from_slice(&config_bytes)
            .map_err(|e| provider_err("parsing config.json", e))?;
        let tokenizer = tokenizers::from_file(tokenizer_path)
            .map_err(|e| provider_err(&format!("reading {}", tokenizer_path.display()), e))?;
        let model_bytes = std::fs::read(model_path)
            .map_err(|e| provider_err(&format!("reading {}", model_path.display()), e))?;
        let digest_hex: String = Sha256::digest(&model_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let fingerprint = format!("{MODEL_NAME}:{digest_hex}:{DIMENSIONS}d");
        // Safety: `model_path` is validated by candle's safetensors header
        // parser before any tensor view is constructed, so a truncated or
        // corrupt file errors below rather than producing an out-of-bounds
        // read; the mmap is read-only for this provider's whole lifetime.
        #[expect(unsafe_code)]
        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(&[model_path.to_path_buf()], DTYPE, &device)
        }
        .map_err(|e| provider_err("loading model.safetensors", e))?;
        let max_position_embeddings = config.max_position_embeddings;
        let model =
            BertModel::load(vb, &config).map_err(|e| provider_err("loading BERT weights", e))?;
        Ok(Self {
            model,
            tokenizer,
            device,
            fingerprint,
            max_position_embeddings,
        })
    }
}

impl EmbeddingProvider for BgeEmbeddingProvider {
    fn embed(&self, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        if text.trim().is_empty() {
            return Err(EmbeddingError::Empty);
        }
        // A chunk longer than the model's own position-embedding table
        // (512 for BGE) makes the forward pass index out of bounds, not
        // merely lose context — truncate to what the model can place.
        // `TruncationParams` is `#[non_exhaustive]`, so build the default
        // then set the one field that differs from it.
        let mut truncation = TruncationParams::default();
        truncation.max_length = self.max_position_embeddings;
        let opts = EncodeOptions::default()
            .without_padding()
            .with_truncation(truncation);
        let encodings = self
            .tokenizer
            .encode(text, &opts)
            .wait()
            .map_err(|e| provider_err("tokenizing", e))?;
        let encoding = encodings.into_iter().next().ok_or(EmbeddingError::Empty)?;
        let input_ids = Tensor::new(encoding.ids(), &self.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| provider_err("building input tensor", e))?;
        let token_type_ids = input_ids
            .zeros_like()
            .map_err(|e| provider_err("building token-type tensor", e))?;
        let output = self
            .model
            .forward(&input_ids, &token_type_ids, None)
            .map_err(|e| provider_err("running BERT forward pass", e))?;
        // BGE's model card recommends the [CLS] (first-token) hidden state,
        // not mean pooling, as the sentence embedding.
        let cls = output
            .get(0)
            .and_then(|t| t.get(0))
            .map_err(|e| provider_err("extracting [CLS] embedding", e))?;
        let norm = cls
            .sqr()
            .and_then(|t| t.sum_keepdim(0))
            .and_then(|t| t.sqrt())
            .map_err(|e| provider_err("computing L2 norm", e))?;
        let vector = cls
            .broadcast_div(&norm)
            .map_err(|e| provider_err("normalizing embedding", e))?
            .to_vec1::<f32>()
            .map_err(|e| provider_err("reading embedding floats", e))?;
        if vector.len() != DIMENSIONS {
            return Err(EmbeddingError::Dimensions {
                actual: vector.len(),
                expected: DIMENSIONS,
            });
        }
        Ok(vector)
    }

    fn dimensions(&self) -> usize {
        DIMENSIONS
    }

    fn model_id(&self) -> &str {
        MODEL_NAME
    }

    fn fingerprint(&self) -> String {
        self.fingerprint.clone()
    }
}

#[cfg(test)]
mod tests;
