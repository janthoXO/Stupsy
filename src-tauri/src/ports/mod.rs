use crate::domain::{
    ActivitySnapshot, BehaviorFeatures, BuddyAction, BuddyResponse, StuckAssessment,
};

/// Inbound port for observing desktop activity.
pub trait ActivitySensorPort: Send + Sync {
    fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot>;
}

/// Outbound port for lightweight local text/state embeddings.
pub trait EmbeddingPort: Send + Sync {
    fn embed_text(&self, text: &str) -> Vec<f32>;
    fn cosine_similarity(&self, a: &[f32], b: &[f32]) -> f32;
}

/// Outbound System-1 port for fast, typed stuckness/interruptibility scoring.
pub trait DecisionClassifierPort: Send + Sync {
    fn assess(&self, features: &BehaviorFeatures) -> StuckAssessment;
}

/// Outbound System-2 port for generating dry commentary or structured help.
pub trait DialoguePort: Send + Sync {
    fn generate(
        &self,
        features: &BehaviorFeatures,
        action: BuddyAction,
        recent_quips: &[String],
    ) -> Option<BuddyResponse>;
}
