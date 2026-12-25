use crate::domain::bandit::ContextualBandit;
use crate::domain::{ActivitySnapshot, BehaviorFeatures, StuckAssessment};

/// Observes desktop activity. One implementation per operating system.
pub trait ActivitySensorPort: Send {
    /// `None` when no window is in use.
    fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot>;
}

/// Lightweight local text embeddings.
pub trait EmbeddingPort: Send {
    fn embed_text(&self, text: &str) -> Vec<f32>;
    fn cosine_similarity(&self, a: &[f32], b: &[f32]) -> f32;
}

/// System 1: fast, typed stuckness and interruptibility scoring.
pub trait DecisionClassifierPort: Send {
    fn assess(&self, features: &BehaviorFeatures) -> StuckAssessment;
}

/// What a language model wrote. Untrusted: `domain::dialogue` checks it before use.
#[derive(Debug, Clone, Default)]
pub struct ModelReply {
    pub text: String,
    pub shareable_text: String,
    pub diagnosis: String,
    pub next_step: String,
}

/// System 2: whichever on-device language model the platform offers. Prompts are built in the
/// domain, so an implementation only has to run them.
pub trait LanguageModelPort: Send {
    fn is_available(&self) -> bool;
    /// `None` makes Stupsy use its prepared lines instead.
    fn generate(&self, instructions: &str, prompt: &str) -> Option<ModelReply>;
}

/// Keeps what the bandit has learned across restarts.
pub trait PolicyStorePort: Send {
    fn load(&self) -> Option<ContextualBandit>;
    fn save(&self, bandit: &ContextualBandit);
}
