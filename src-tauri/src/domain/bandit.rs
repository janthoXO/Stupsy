use serde::{Deserialize, Serialize};

use super::{BehaviorFeatures, BuddyAction, RewardFeedback, StuckAssessment};

const DIM: usize = 5;

/// Lightweight on-device LinUCB arm state (diagonal approximation for zero-alloc speed).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LinUcbArm {
    /// Diagonal of A = I + sum(x_i^2)
    a_diag: [f32; DIM],
    /// b = sum(r_i * x_i)
    b: [f32; DIM],
}

impl Default for LinUcbArm {
    fn default() -> Self {
        Self {
            a_diag: [1.0; DIM],
            b: [0.0; DIM],
        }
    }
}

impl LinUcbArm {
    fn ucb_score(&self, x: &[f32; DIM], alpha: f32) -> f32 {
        let mut mean = 0.0;
        let mut var = 0.0;
        for i in 0..DIM {
            let theta_i = self.b[i] / self.a_diag[i];
            mean += theta_i * x[i];
            var += (x[i] * x[i]) / self.a_diag[i];
        }
        mean + alpha * var.sqrt()
    }

    fn update(&mut self, x: &[f32; DIM], reward: f32) {
        for i in 0..DIM {
            self.a_diag[i] += x[i] * x[i];
            self.b[i] += reward * x[i];
        }
    }
}

/// On-device contextual bandit with a conservative silence threshold.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextualBandit {
    alpha: f32,
    silence_threshold: f32,
    quip_arm: LinUcbArm,
    help_arm: LinUcbArm,
}

impl Default for ContextualBandit {
    fn default() -> Self {
        Self {
            alpha: 0.45,
            silence_threshold: 0.55,
            quip_arm: LinUcbArm::default(),
            help_arm: LinUcbArm::default(),
        }
    }
}

impl ContextualBandit {
    pub fn context_vector(assessment: StuckAssessment, features: &BehaviorFeatures) -> [f32; DIM] {
        [
            1.0,
            assessment.is_stuck_prob,
            assessment.interruptibility,
            features.revisit_score,
            features.pingpong_score,
        ]
    }

    /// Selects an action given System-1 assessment and behavioral features.
    pub fn select_action(
        &self,
        assessment: StuckAssessment,
        features: &BehaviorFeatures,
    ) -> BuddyAction {
        let x = Self::context_vector(assessment, features);
        let quip_ucb = self.quip_arm.ucb_score(&x, self.alpha) + assessment.interruptibility * 0.25;
        let help_ucb = self.help_arm.ucb_score(&x, self.alpha) + assessment.is_stuck_prob * 0.35;

        if quip_ucb <= self.silence_threshold && help_ucb <= self.silence_threshold {
            BuddyAction::Silent
        } else if help_ucb >= quip_ucb {
            BuddyAction::OfferHelp
        } else {
            BuddyAction::DryQuip
        }
    }

    /// Updates the chosen arm from user feedback.
    pub fn update(
        &mut self,
        action: BuddyAction,
        assessment: StuckAssessment,
        features: &BehaviorFeatures,
        feedback: RewardFeedback,
    ) {
        let x = Self::context_vector(assessment, features);
        let reward = feedback.as_scalar();
        match action {
            BuddyAction::Silent => {}
            BuddyAction::DryQuip => self.quip_arm.update(&x, reward),
            BuddyAction::OfferHelp => self.help_arm.update(&x, reward),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::StuckKind;

    fn calm_features() -> BehaviorFeatures {
        BehaviorFeatures {
            idle_seconds: 2,
            switches_per_min: 0.2,
            revisit_count: 1,
            revisit_score: 0.0,
            pingpong_score: 0.0,
            semantic_stagnation: 0.0,
            stuck_kind: StuckKind::Flow,
            last_app: "Code".into(),
            last_target: "main.rs".into(),
        }
    }

    #[test]
    fn defaults_to_silent_when_in_flow() {
        let bandit = ContextualBandit::default();
        let assessment = StuckAssessment {
            is_stuck_prob: 0.05,
            interruptibility: 0.1,
            stuck_kind: StuckKind::Flow,
        };
        assert_eq!(
            bandit.select_action(assessment, &calm_features()),
            BuddyAction::Silent
        );
    }

    #[test]
    fn dismissal_lowers_arm_score() {
        let mut bandit = ContextualBandit::default();
        let assessment = StuckAssessment {
            is_stuck_prob: 0.8,
            interruptibility: 0.8,
            stuck_kind: StuckKind::RevisitLoop,
        };
        let feats = calm_features();
        let x = ContextualBandit::context_vector(assessment, &feats);
        let before = bandit.quip_arm.ucb_score(&x, 0.0);
        bandit.update(
            BuddyAction::DryQuip,
            assessment,
            &feats,
            RewardFeedback::Dismissed,
        );
        let after = bandit.quip_arm.ucb_score(&x, 0.0);
        assert!(after < before);
    }
}
