use crate::domain::{BehaviorFeatures, BuddyAction, BuddyResponse, StuckKind};
use crate::ports::DialoguePort;

const LOCAL_TEMPLATE_SOURCE: &str = "local-template";

/// Grounded, deadpan template-based System-2 dialogue adapter.
pub struct TemplateDialogueAdapter;

fn display_app(features: &BehaviorFeatures) -> &str {
    let trimmed = features.last_app.trim();
    if trimmed.is_empty() {
        "this window"
    } else {
        trimmed
    }
}

fn quip_candidates(features: &BehaviorFeatures) -> Vec<String> {
    let app = display_app(features);
    match features.stuck_kind {
        StuckKind::RevisitLoop => vec![
            format!(
                "{app} again — visit #{}. Probably hasn't changed since last time.",
                features.revisit_count
            ),
            format!(
                "Back in {app} for round {}. Bold to expect a different outcome.",
                features.revisit_count
            ),
            format!(
                "Visit #{} to {app}. At this point it counts as a commute.",
                features.revisit_count
            ),
        ],
        StuckKind::PingPongLoop => vec![
            format!("You and {app} are playing a very dedicated game of ping-pong."),
            format!(
                "Back to {app} already ({:.0} switches/min). Your shortcut keys deserve overtime.",
                features.switches_per_min
            ),
            format!("Rapid round-trip to {app}. Still looking for the tab that wasn't there?"),
        ],
        StuckKind::Idle => vec![
            format!(
                "{}s of stillness in {app}. Deep thought, or did you leave the desk?",
                features.idle_seconds
            ),
            format!(
                "{app} has sat untouched for {}s. Just checking the cursor still works.",
                features.idle_seconds
            ),
            format!(
                "{} seconds without a ripple in {app}. Even the scrollbar looks bored.",
                features.idle_seconds
            ),
        ],
        StuckKind::SemanticStagnation => vec![
            format!("Lots of motion in {app}, very little change of scenery."),
            format!("Still circling the same corner of {app}. Same problem, new scroll position."),
            format!("{app} hasn't budged conceptually, even if the mouse has."),
        ],
        StuckKind::Flow => vec![
            format!("Steady pace in {app}. Carry on, pretending I said nothing."),
            format!("Quietly moving along in {app}. Rare sighting."),
            format!("{app} looks under control. Nothing for me to complain about."),
        ],
    }
}

fn help_content(features: &BehaviorFeatures) -> (String, String, String) {
    let app = display_app(features);
    match features.stuck_kind {
        StuckKind::RevisitLoop => (
            format!(
                "You've circled back to {app} {} times. Want a cleaner exit?",
                features.revisit_count
            ),
            format!(
                "You have revisited the same target in {app} {} times without settling on a next move.",
                features.revisit_count
            ),
            "Write down the single question you need answered here, or close the extra tabs before switching again.".to_string(),
        ),
        StuckKind::PingPongLoop => (
            format!(
                "Lots of back-and-forth around {app} ({:.1} switches/min).",
                features.switches_per_min
            ),
            format!(
                "Rapid switching around {app} at {:.1} switches/min suggests you are splitting state across two windows.",
                features.switches_per_min
            ),
            "Put the two views side by side or stay in one window for two minutes to finish a single check.".to_string(),
        ),
        StuckKind::Idle => (
            format!(
                "Paused in {app} for {}s. Stuck on the opening move?",
                features.idle_seconds
            ),
            format!(
                "Input in {app} has been idle for {} seconds, which usually points to a decision or blank-page stall.",
                features.idle_seconds
            ),
            "Write a rough two-line attempt or a single failing test to create something concrete to react to.".to_string(),
        ),
        StuckKind::SemanticStagnation => (
            format!("You seem to be orbiting the same context in {app}."),
            format!(
                "Recent window titles around {app} keep repeating similar context without moving toward a new artifact."
            ),
            "State your current hypothesis in one plain sentence and test the smallest piece that could disprove it.".to_string(),
        ),
        StuckKind::Flow => (
            format!("Things look steady in {app}, if you still want a check-in."),
            format!("Your recent pace in {app} looks like steady progress rather than a stall."),
            "Keep your current thread going, and note the next checkpoint before stepping away.".to_string(),
        ),
    }
}

impl DialoguePort for TemplateDialogueAdapter {
    fn generate(
        &self,
        features: &BehaviorFeatures,
        action: BuddyAction,
        recent_quips: &[String],
    ) -> Option<BuddyResponse> {
        match action {
            BuddyAction::Silent => None,
            BuddyAction::DryQuip => {
                let candidates = quip_candidates(features);
                let message = candidates
                    .iter()
                    .find(|candidate| !recent_quips.contains(candidate))
                    .or_else(|| candidates.first())
                    .cloned()
                    .unwrap_or_default();

                Some(BuddyResponse {
                    action: BuddyAction::DryQuip,
                    message,
                    diagnosis: None,
                    next_step: None,
                    source: LOCAL_TEMPLATE_SOURCE.into(),
                })
            }
            BuddyAction::OfferHelp => {
                let (message, diagnosis, next_step) = help_content(features);
                Some(BuddyResponse {
                    action: BuddyAction::OfferHelp,
                    message,
                    diagnosis: Some(diagnosis),
                    next_step: Some(next_step),
                    source: LOCAL_TEMPLATE_SOURCE.into(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_features(stuck_kind: StuckKind) -> BehaviorFeatures {
        BehaviorFeatures {
            idle_seconds: 95,
            switches_per_min: 14.0,
            revisit_count: 5,
            revisit_score: 0.8,
            pingpong_score: 0.7,
            semantic_stagnation: 0.6,
            stuck_kind,
            last_app: "Code".into(),
            last_target: "main.rs".into(),
        }
    }

    #[test]
    fn silent_returns_none() {
        let adapter = TemplateDialogueAdapter;
        let features = sample_features(StuckKind::RevisitLoop);

        assert!(adapter.generate(&features, BuddyAction::Silent, &[]).is_none());
    }

    #[test]
    fn dry_quip_skips_recent_quips_and_falls_back_to_first() {
        let adapter = TemplateDialogueAdapter;
        let features = sample_features(StuckKind::RevisitLoop);

        let first = adapter
            .generate(&features, BuddyAction::DryQuip, &[])
            .expect("first quip");
        assert_eq!(first.action, BuddyAction::DryQuip);
        assert!(first.diagnosis.is_none());
        assert!(first.next_step.is_none());
        assert_eq!(first.source, "local-template");
        assert!(first.message.contains("Code"));
        assert!(first.message.contains('5'));

        let second = adapter
            .generate(&features, BuddyAction::DryQuip, &[first.message.clone()])
            .expect("second quip");
        assert_ne!(second.message, first.message);

        let third = adapter
            .generate(
                &features,
                BuddyAction::DryQuip,
                &[first.message.clone(), second.message.clone()],
            )
            .expect("third quip");
        assert_ne!(third.message, first.message);
        assert_ne!(third.message, second.message);

        let fallback = adapter
            .generate(
                &features,
                BuddyAction::DryQuip,
                &[first.message.clone(), second.message, third.message],
            )
            .expect("fallback quip");
        assert_eq!(fallback.message, first.message);
    }

    #[test]
    fn offer_help_returns_structured_diagnosis_and_next_step_for_all_kinds() {
        let adapter = TemplateDialogueAdapter;
        let kinds = [
            StuckKind::RevisitLoop,
            StuckKind::PingPongLoop,
            StuckKind::Idle,
            StuckKind::SemanticStagnation,
            StuckKind::Flow,
        ];

        for kind in kinds {
            let features = sample_features(kind);
            let resp = adapter
                .generate(&features, BuddyAction::OfferHelp, &[])
                .expect("help response");

            assert_eq!(resp.action, BuddyAction::OfferHelp);
            assert_eq!(resp.source, "local-template");
            assert!(!resp.message.is_empty());

            let diagnosis = resp.diagnosis.as_deref().expect("diagnosis present");
            let next_step = resp.next_step.as_deref().expect("next_step present");
            assert!(!diagnosis.is_empty());
            assert!(!next_step.is_empty());
            assert!(diagnosis.contains("Code"));
        }
    }
}
