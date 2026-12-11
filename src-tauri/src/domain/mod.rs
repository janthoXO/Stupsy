pub mod bandit;
pub mod tracker;

use serde::{Deserialize, Serialize};
use specta::Type;

/// Snapshot of user activity from an inbound sensor adapter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivitySnapshot {
    pub timestamp_ms: u64,
    pub app_name: String,
    pub window_title: String,
    pub normalized_target: String,
    pub idle_seconds: u64,
}

/// Primary behavioral pattern detected from the sliding activity window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum StuckKind {
    Flow,
    Idle,
    RevisitLoop,
    PingPongLoop,
    SemanticStagnation,
}

/// Interpretable behavioral features computed over the recent time window.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct BehaviorFeatures {
    pub idle_seconds: u64,
    pub switches_per_min: f32,
    pub revisit_count: u32,
    pub revisit_score: f32,
    pub pingpong_score: f32,
    pub semantic_stagnation: f32,
    pub stuck_kind: StuckKind,
    pub last_app: String,
    pub last_target: String,
}

/// System-1 classification of whether the user appears stuck.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct StuckAssessment {
    pub is_stuck_prob: f32,
    pub interruptibility: f32,
    pub stuck_kind: StuckKind,
}

/// Action chosen by the contextual bandit policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub enum BuddyAction {
    Silent,
    DryQuip,
    OfferHelp,
}

/// System-2 output rendered by the buddy UI.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct BuddyResponse {
    pub action: BuddyAction,
    pub message: String,
    pub diagnosis: Option<String>,
    pub next_step: Option<String>,
    pub source: String,
}

/// User feedback used to update the on-device bandit policy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
pub enum RewardFeedback {
    Engaged,
    Ignored,
    Dismissed,
}

impl RewardFeedback {
    pub fn as_scalar(self) -> f32 {
        match self {
            Self::Engaged => 1.0,
            Self::Ignored => -0.1,
            Self::Dismissed => -1.0,
        }
    }
}
