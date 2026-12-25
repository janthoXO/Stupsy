use crate::ports::EmbeddingPort;

const EMBEDDING_DIM: usize = 64;
const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

/// Deterministic 64-dimensional hashing embedding adapter using FNV-1a over
/// lowercased words and character trigrams.
pub struct HashingEmbeddingAdapter;

fn fnv1a_bytes(prefix: &[u8], data: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for &byte in prefix.iter().chain(data.iter()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn add_hashed_feature(vec: &mut [f32], prefix: &[u8], data: &[u8], weight: f32) {
    let hash = fnv1a_bytes(prefix, data);
    let idx = (hash as usize) % EMBEDDING_DIM;
    // Use the highest bit for the projection sign so it stays independent of the low-bit bucket index.
    let sign = if (hash >> 63) == 0 { 1.0 } else { -1.0 };
    vec[idx] += sign * weight;
}

impl EmbeddingPort for HashingEmbeddingAdapter {
    fn embed_text(&self, text: &str) -> Vec<f32> {
        let normalized = text.trim().to_lowercase();
        let mut vec = vec![0.0_f32; EMBEDDING_DIM];
        if normalized.is_empty() {
            return vec;
        }

        for word in normalized
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            add_hashed_feature(&mut vec, b"w:", word.as_bytes(), 1.0);
        }

        let chars: Vec<char> = normalized.chars().collect();
        if chars.len() >= 3 {
            let mut buf = [0_u8; 12];
            for window in chars.windows(3) {
                let mut len = 0;
                for &ch in window {
                    let encoded = ch.encode_utf8(&mut buf[len..]);
                    len += encoded.len();
                }
                add_hashed_feature(&mut vec, b"t:", &buf[..len], 1.0);
            }
        }

        let norm_sq: f32 = vec.iter().map(|v| v * v).sum();
        if norm_sq > 0.0 {
            let inv_norm = norm_sq.sqrt().recip();
            for v in &mut vec {
                *v *= inv_norm;
            }
        }

        vec
    }

    fn cosine_similarity(&self, a: &[f32], b: &[f32]) -> f32 {
        if a.is_empty() || a.len() != b.len() {
            return 0.0;
        }

        let mut dot = 0.0_f32;
        let mut norm_a_sq = 0.0_f32;
        let mut norm_b_sq = 0.0_f32;
        for (&x, &y) in a.iter().zip(b.iter()) {
            dot += x * y;
            norm_a_sq += x * x;
            norm_b_sq += y * y;
        }

        let denom = norm_a_sq.sqrt() * norm_b_sq.sqrt();
        if !denom.is_finite() || denom == 0.0 {
            return 0.0;
        }

        (dot / denom).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_returns_zero_vector_of_length_64() {
        let adapter = HashingEmbeddingAdapter;
        let empty = adapter.embed_text("");
        let whitespace = adapter.embed_text("   \t\n  ");

        assert_eq!(empty.len(), 64);
        assert!(empty.iter().all(|&v| v == 0.0));
        assert_eq!(whitespace.len(), 64);
        assert!(whitespace.iter().all(|&v| v == 0.0));
        assert_eq!(adapter.cosine_similarity(&empty, &empty), 0.0);
    }

    #[test]
    fn embeddings_are_deterministic_and_l2_normalized() {
        let adapter = HashingEmbeddingAdapter;
        let a = adapter.embed_text("src/main.rs - Visual Studio Code");
        let b = adapter.embed_text("SRC/MAIN.RS - visual studio code");

        assert_eq!(a.len(), 64);
        assert_eq!(a, b);

        let norm: f32 = a.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5, "expected unit norm, got {norm}");
        assert!((adapter.cosine_similarity(&a, &b) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn similar_window_titles_score_higher_than_unrelated_ones() {
        let adapter = HashingEmbeddingAdapter;
        let target = adapter.embed_text("src/adapters/embedding.rs - Stupsy - Visual Studio Code");
        let similar = adapter.embed_text("src/adapters/dialogue.rs - Stupsy - Visual Studio Code");
        let unrelated = adapter.embed_text("Spotify - Ambient Rain Playlist");

        let sim_close = adapter.cosine_similarity(&target, &similar);
        let sim_far = adapter.cosine_similarity(&target, &unrelated);

        assert!(
            sim_close > sim_far,
            "expected similar titles ({sim_close}) to beat unrelated ({sim_far})"
        );
        assert!(
            sim_close > 0.5,
            "expected substantial similarity, got {sim_close}"
        );
    }

    #[test]
    fn cosine_similarity_handles_empty_and_zero_norm_slices() {
        let adapter = HashingEmbeddingAdapter;
        let zero = vec![0.0_f32; 64];
        let unit = adapter.embed_text("Cargo build error E0308");

        assert_eq!(adapter.cosine_similarity(&[], &[]), 0.0);
        assert_eq!(adapter.cosine_similarity(&zero, &unit), 0.0);
        assert_eq!(adapter.cosine_similarity(&unit[..32], &unit), 0.0);
    }
}
