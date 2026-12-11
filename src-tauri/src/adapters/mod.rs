pub mod apple_fm;
pub mod dialogue;
pub mod embedding;
pub mod macos_sensor;

use crate::domain::{BehaviorFeatures, BuddyAction, BuddyResponse, StuckAssessment, StuckKind};
use crate::ports::{DecisionClassifierPort, DialoguePort};

use self::apple_fm::AppleFoundationModelsAdapter;
use self::dialogue::TemplateDialogueAdapter;

/// Lightweight local System-1 classifier combining behavioral features.
pub struct HeuristicClassifierAdapter;

impl DecisionClassifierPort for HeuristicClassifierAdapter {
    fn assess(&self, features: &BehaviorFeatures) -> StuckAssessment {
        let idle_score = (features.idle_seconds as f32 / 120.0).clamp(0.0, 1.0);
        let stuck_prob = match features.stuck_kind {
            StuckKind::RevisitLoop => (0.45 + features.revisit_score * 0.5).clamp(0.0, 1.0),
            StuckKind::PingPongLoop => (0.45 + features.pingpong_score * 0.5).clamp(0.0, 1.0),
            StuckKind::Idle => (0.35 + idle_score * 0.55).clamp(0.0, 1.0),
            StuckKind::SemanticStagnation => {
                (0.4 + features.semantic_stagnation * 0.5).clamp(0.0, 1.0)
            }
            StuckKind::Flow => 0.08,
        };

        let interruptibility = if features.stuck_kind == StuckKind::Flow {
            0.1
        } else if features.idle_seconds >= 15 {
            0.85
        } else {
            0.6
        };

        StuckAssessment {
            is_stuck_prob: stuck_prob,
            interruptibility,
            stuck_kind: features.stuck_kind,
        }
    }
}

/// System-2 dialogue adapter that prefers Apple's on-device Foundation Models when available
/// and falls back to grounded local templates otherwise.
pub struct HybridDialogueAdapter {
    apple_fm: AppleFoundationModelsAdapter,
    fallback: TemplateDialogueAdapter,
}

impl Default for HybridDialogueAdapter {
    fn default() -> Self {
        Self {
            apple_fm: AppleFoundationModelsAdapter::default(),
            fallback: TemplateDialogueAdapter,
        }
    }
}

impl HybridDialogueAdapter {
    pub fn fm_available(&self) -> bool {
        self.apple_fm.is_available()
    }
}

impl DialoguePort for HybridDialogueAdapter {
    fn generate(
        &self,
        features: &BehaviorFeatures,
        action: BuddyAction,
        recent_quips: &[String],
    ) -> Option<BuddyResponse> {
        self.apple_fm
            .generate(features, action, recent_quips)
            .or_else(|| self.fallback.generate(features, action, recent_quips))
    }
}
