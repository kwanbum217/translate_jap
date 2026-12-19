//! Manga OCR (encoder-decoder ONNX) with a decoder session pool.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use image::{imageops::FilterType, RgbImage};
use ndarray::{s, Array2, Array4};
use ort::inputs;
use ort::session::Session;
use ort::value::TensorRef;
use tracing::{debug, info};

use crate::error::{MlError, Result};

const IMAGE_SIZE: u32 = 224;
const MAX_STEPS: usize = 200;
const TOKEN_START: i64 = 2;
const TOKEN_EOS: i64 = 3;
const TOKEN_MIN_DECODE: i64 = 5;
const DEFAULT_POOL_SIZE: usize = 4;
const ENV_POOL: &str = "TRANSLATE_JAP_OCR_POOL";

struct DecoderPool {
    idle: Mutex<Vec<Session>>,
    cv: Condvar,
    decoder_path: PathBuf,
    max_size: usize,
    created: AtomicUsize,
}

impl DecoderPool {
    fn new(decoder_path: PathBuf, max_size: usize) -> Self {
        Self {
            idle: Mutex::new(Vec::new()),
            cv: Condvar::new(),
            decoder_path,
            max_size: max_size.max(1),
            created: AtomicUsize::new(0),
        }
    }

    fn acquire(&self) -> Result<PooledDecoder<'_>> {
        let mut guard = self
            .idle
            .lock()
            .map_err(|_| MlError::Inference("decoder pool mutex poisoned".into()))?;
        loop {
            if let Some(session) = guard.pop() {
                return Ok(PooledDecoder {
                    session: Some(session),
                    pool: self,
                });
            }
            let created = self.created.load(Ordering::SeqCst);
            if created < self.max_size {
                if self
                    .created
                    .compare_exchange(created, created + 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    drop(guard);
                    let session = build_session(&self.decoder_path)?;
                    return Ok(PooledDecoder {
                        session: Some(session),
                        pool: self,
                    });
                }
                continue;
            }
            guard = self
                .cv
                .wait(guard)
                .map_err(|_| MlError::Inference("decoder pool condvar poisoned".into()))?;
        }
    }

    fn release(&self, session: Session) {
        if let Ok(mut guard) = self.idle.lock() {
            guard.push(session);
            self.cv.notify_one();
        }
    }
}

struct PooledDecoder<'a> {
    session: Option<Session>,
    pool: &'a DecoderPool,
}

impl Drop for PooledDecoder<'_> {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            self.pool.release(session);
        }
    }
}

impl PooledDecoder<'_> {
    fn session_mut(&mut self) -> Result<&mut Session> {
        self.session
            .as_mut()
            .ok_or_else(|| MlError::Inference("pooled decoder session missing".into()))
    }
}

fn build_session(path: &Path) -> Result<Session> {
    crate::build_session(path)
}

fn read_vocab(path: &Path) -> Result<Vec<String>> {
    let raw = std::fs::read_to_string(path).map_err(|e| MlError::io(path, e))?;
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let vocab: Vec<String> = raw.lines().map(|s| s.to_string()).collect();
    if vocab.is_empty() {
        return Err(MlError::InvalidModel(format!(
            "vocab is empty: {}",
            path.display()
        )));
    }
    Ok(vocab)
}

fn pool_size_from_value(value: Option<&str>) -> usize {
    match value {
        None => DEFAULT_POOL_SIZE,
        Some(v) => match v.trim().parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => DEFAULT_POOL_SIZE,
        },
    }
}

fn pool_size_from_env() -> usize {
    pool_size_from_value(std::env::var(ENV_POOL).ok().as_deref())
}

/// Manga OCR model (encoder + pooled decoders + vocab).
pub struct MangaOcr {
    encoder: Mutex<Session>,
    decoder_pool: DecoderPool,
    vocab: Vec<String>,
}

impl MangaOcr {
    /// Load OCR models from a directory containing
    /// `encoder_model.onnx`, `decoder_model.onnx`, `vocab.txt`.
    pub fn load(ocr_dir: &Path) -> Result<Self> {
        if !ocr_dir.is_dir() {
            return Err(MlError::MissingModel(ocr_dir.to_path_buf()));
        }
        let encoder_path = ocr_dir.join("encoder_model.onnx");
        let decoder_path = ocr_dir.join("decoder_model.onnx");
        let vocab_path = ocr_dir.join("vocab.txt");

        let encoder = build_session(&encoder_path)?;
        let vocab = read_vocab(&vocab_path)?;
        let max_size = pool_size_from_env();
        let pool = DecoderPool::new(decoder_path.clone(), max_size);

        // Preload one decoder so load fails fast on decoder issues.
        {
            let mut guard = pool
                .idle
                .lock()
                .map_err(|_| MlError::Inference("decoder pool mutex poisoned".into()))?;
            let session = build_session(&decoder_path)?;
            pool.created.store(1, Ordering::SeqCst);
            guard.push(session);
        }

        info!(ocr_dir = %ocr_dir.display(), vocab = vocab.len(), decoder_pool = max_size, "manga-ocr loaded");
        Ok(Self {
            encoder: Mutex::new(encoder),
            decoder_pool: pool,
            vocab,
        })
    }

    /// Recognize Japanese text from an RGB crop.
    pub fn recognize(&self, crop: &RgbImage) -> Result<String> {
        let t0 = Instant::now();
        let pixel_values = preprocess(crop);

        // Encoder pass.
        let encoder_hidden_state = {
            let mut encoder = self
                .encoder
                .lock()
                .map_err(|_| MlError::Inference("encoder session mutex poisoned".into()))?;
            let outputs = encoder.run(inputs![
                "pixel_values" => TensorRef::from_array_view(pixel_values.view())?
            ])?;
            let arr = if let Some(out) = outputs.get("last_hidden_state") {
                out.try_extract_array::<f32>()?.view().to_owned()
            } else {
                outputs[0].try_extract_array::<f32>()?.view().to_owned()
            };
            arr
        };

        // Greedy decode with pooled decoder session.
        let mut decoder = self.decoder_pool.acquire()?;
        let session = decoder.session_mut()?;
        let mut token_ids: Vec<i64> = vec![TOKEN_START];
        for _ in 0..MAX_STEPS {
            let input_ids = Array2::<i64>::from_shape_vec((1, token_ids.len()), token_ids.clone())?;
            let outputs = session.run(inputs![
                "encoder_hidden_states" => TensorRef::from_array_view(encoder_hidden_state.view())?,
                "input_ids" => TensorRef::from_array_view(input_ids.view())?
            ])?;
            let logits = outputs["logits"].try_extract_array::<f32>()?;
            let logits_view = logits.view();
            let last = logits_view.slice(s![0, -1, ..]);
            let mut best_id: i64 = 0;
            let mut best_val = f32::NEG_INFINITY;
            for (idx, &v) in last.iter().enumerate() {
                if v > best_val {
                    best_val = v;
                    best_id = idx as i64;
                }
            }
            token_ids.push(best_id);
            if best_id == TOKEN_EOS {
                break;
            }
        }

        let text = decode_tokens(&token_ids, &self.vocab);
        debug!(
            ms = t0.elapsed().as_millis(),
            len = text.chars().count(),
            "ocr recognize done"
        );
        Ok(text)
    }
}

fn preprocess(crop: &RgbImage) -> Array4<f32> {
    // grayscale -> rgb, resize to 224x224, normalize to [-1,1]
    let gray = image::imageops::grayscale(crop);
    let rgb = image::DynamicImage::ImageLuma8(gray).to_rgb8();
    let resized = image::imageops::resize(&rgb, IMAGE_SIZE, IMAGE_SIZE, FilterType::Lanczos3);
    let mut tensor = Array4::<f32>::zeros((1, 3, IMAGE_SIZE as usize, IMAGE_SIZE as usize));
    for (x, y, pixel) in resized.enumerate_pixels() {
        let (x, y) = (x as usize, y as usize);
        tensor[[0, 0, y, x]] = (pixel[0] as f32 / 255.0 - 0.5) / 0.5;
        tensor[[0, 1, y, x]] = (pixel[1] as f32 / 255.0 - 0.5) / 0.5;
        tensor[[0, 2, y, x]] = (pixel[2] as f32 / 255.0 - 0.5) / 0.5;
    }
    tensor
}

fn decode_tokens(token_ids: &[i64], vocab: &[String]) -> String {
    let mut out = String::new();
    for &id in token_ids {
        if id < TOKEN_MIN_DECODE {
            continue;
        }
        let idx = id as usize;
        if let Some(tok) = vocab.get(idx) {
            out.push_str(tok);
        }
    }
    out
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<MangaOcr>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_tokens_filters_specials() {
        let vocab: Vec<String> = (0..10).map(|i| format!("t{i}")).collect();
        let ids = vec![2, 5, 6, 3, 7, 1];
        assert_eq!(decode_tokens(&ids, &vocab), "t5t6t7");
    }

    #[test]
    fn pool_size_from_value_unset_defaults_to_default() {
        assert_eq!(pool_size_from_value(None), DEFAULT_POOL_SIZE);
    }

    #[test]
    fn pool_size_from_value_accepts_positive_integer() {
        assert_eq!(pool_size_from_value(Some("2")), 2);
    }

    #[test]
    fn pool_size_from_value_trims_surrounding_whitespace() {
        assert_eq!(pool_size_from_value(Some(" 3 ")), 3);
    }

    #[test]
    fn pool_size_from_value_rejects_invalid_values_with_default() {
        for value in ["", "   ", "abc", "0", "-1", "1.5", "2x"] {
            assert_eq!(
                pool_size_from_value(Some(value)),
                DEFAULT_POOL_SIZE,
                "expected default for {value:?}"
            );
        }
    }

    #[test]
    fn pooled_decoder_session_mut_returns_error_when_session_missing() {
        let pool = DecoderPool::new(PathBuf::from("/nonexistent"), 1);
        let mut decoder = PooledDecoder {
            session: None,
            pool: &pool,
        };
        assert!(matches!(
            decoder.session_mut().err(),
            Some(MlError::Inference(_))
        ));
    }
}
