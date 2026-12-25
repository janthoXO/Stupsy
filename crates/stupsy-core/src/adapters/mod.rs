//! Platform-neutral default implementations of the ports.

pub mod embedding;

use crate::domain::{BehaviorFeatures, StuckAssessment, StuckKind};
use crate::ports::DecisionClassifierPort;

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
