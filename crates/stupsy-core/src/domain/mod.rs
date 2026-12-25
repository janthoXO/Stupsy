pub mod bandit;
pub mod dialogue;
pub mod tracker;

/// One reading from the activity sensor.
#[derive(Debug, Clone, Default)]
pub struct ActivitySnapshot {
    pub timestamp_ms: u64,
    pub app_name: String,
    /// Tells windows of one app apart when there is no title.
    pub window_id: u64,
    /// Empty when the platform does not reveal it without a permission.
    pub window_title: String,
    pub idle_seconds: u64,
    /// Running total of key presses. Only differences matter, and it may wrap.
    pub key_presses: u32,
}

/// Primary behavioral pattern detected from the sliding activity window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StuckKind {
    #[default]
    Flow,
    Idle,
    RevisitLoop,
    PingPongLoop,
    SemanticStagnation,
}

/// Interpretable behavioral features computed over the recent time window.
#[derive(Debug, Clone, Default)]
pub struct BehaviorFeatures {
    pub idle_seconds: u64,
    pub keys_per_min: f32,
    pub switches_per_min: f32,
    pub revisit_count: u32,
    pub revisit_score: f32,
    pub pingpong_score: f32,
    pub semantic_stagnation: f32,
    pub stuck_kind: StuckKind,
    pub last_app: String,
    pub last_title: String,
}

/// System-1 classification of whether the user appears stuck.
#[derive(Debug, Clone, Copy)]
pub struct StuckAssessment {
    pub is_stuck_prob: f32,
    pub interruptibility: f32,
    pub stuck_kind: StuckKind,
}

/// Action chosen by the contextual bandit policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuddyAction {
    Silent,
    DryQuip,
    OfferHelp,
}

/// Something Stupsy says to one session.
#[derive(Debug, Clone)]
pub struct Utterance {
    pub id: u64,
    pub stuck_kind: StuckKind,
    pub action: BuddyAction,
    /// For the user only. May name apps and windows.
    pub text: String,
    /// Safe to show to other people. Present only if the persona has a voice for them.
    pub shareable_text: Option<String>,
    pub diagnosis: Option<String>,
    pub next_step: Option<String>,
    /// Whether an on-device model wrote `text`, as opposed to a prepared line.
    pub from_model: bool,
}

/// User feedback used to update the on-device bandit policy.
#[derive(Debug, Clone, Copy)]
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
