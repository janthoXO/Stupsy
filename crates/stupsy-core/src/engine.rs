use std::collections::{BTreeMap, VecDeque};

use crate::domain::bandit::ContextualBandit;
use crate::domain::dialogue::{self, Persona};
use crate::domain::tracker::{ActivityTracker, Spoken};
use crate::domain::{
    BehaviorFeatures, BuddyAction, RewardFeedback, StuckAssessment, StuckKind, Utterance,
};
use crate::ports::{
    ActivitySensorPort, DecisionClassifierPort, EmbeddingPort, LanguageModelPort, PolicyStorePort,
};

/// How many utterances can still receive feedback.
const MAX_OPEN_DECISIONS: usize = 64;

pub type SessionId = u64;

pub struct Ports {
    pub sensor: Box<dyn ActivitySensorPort>,
    pub embedder: Box<dyn EmbeddingPort>,
    pub classifier: Box<dyn DecisionClassifierPort>,
    pub model: Box<dyn LanguageModelPort>,
    pub store: Box<dyn PolicyStorePort>,
}

/// What led to an utterance, so that feedback trains the decision that caused it.
struct Decision {
    utterance_id: u64,
    action: BuddyAction,
    assessment: StuckAssessment,
    features: BehaviorFeatures,
}

/// What a tick produced.
#[derive(Default)]
pub struct Tick {
    /// Set when the detected pattern differs from the previous one.
    pub changed_to: Option<StuckKind>,
    pub utterances: Vec<(SessionId, Utterance)>,
}

/// Watches one user and talks to any number of sessions, each with its own persona. There is one
/// tracker and one policy because there is one user to annoy.
pub struct Engine {
    ports: Ports,
    tracker: ActivityTracker,
    bandit: ContextualBandit,
    sessions: BTreeMap<SessionId, Persona>,
    decisions: VecDeque<Decision>,
    stuck_kind: StuckKind,
    next_id: u64,
}

impl Engine {
    pub fn new(ports: Ports) -> Self {
        Self {
            bandit: ports.store.load().unwrap_or_default(),
            ports,
            tracker: ActivityTracker::default(),
            sessions: BTreeMap::new(),
            decisions: VecDeque::new(),
            stuck_kind: StuckKind::Flow,
            next_id: 1,
        }
    }

    pub fn register(&mut self, persona: Persona) -> Result<SessionId, String> {
        persona.validate()?;
        let id = self.new_id();
        self.sessions.insert(id, persona);
        Ok(id)
    }

    pub fn unregister(&mut self, session: SessionId) {
        self.sessions.remove(&session);
    }

    pub fn stuck_kind(&self) -> StuckKind {
        self.stuck_kind
    }

    pub fn model_available(&self) -> bool {
        self.ports.model.is_available()
    }

    /// Takes a sample and, if the moment is right, says something to every session.
    pub fn tick(&mut self, now_ms: u64) -> Tick {
        let Some(snapshot) = self.ports.sensor.sample(now_ms) else {
            return Tick::default();
        };
        self.tracker.record(snapshot);
        let (features, assessment) = self.assess();
        let changed_to = (features.stuck_kind != self.stuck_kind).then_some(features.stuck_kind);
        self.stuck_kind = features.stuck_kind;

        let mut utterances = Vec::new();
        if self.tracker.can_speak(now_ms, &features) {
            let action = self.bandit.select_action(assessment, &features);
            if action != BuddyAction::Silent {
                let sessions: Vec<SessionId> = self.sessions.keys().copied().collect();
                for id in sessions {
                    if let Some(said) = self.speak(id, now_ms, action, assessment, &features) {
                        utterances.push((id, said));
                    }
                }
            }
        }
        Tick {
            changed_to,
            utterances,
        }
    }

    /// A check-in the user asked for: skips the cooldowns, but still leaves flow alone.
    /// The outer `None` means there is no such session.
    pub fn check_now(&mut self, session: SessionId, now_ms: u64) -> Option<Option<Utterance>> {
        if !self.sessions.contains_key(&session) {
            return None;
        }
        let (features, assessment) = self.assess();
        let mut action = self.bandit.select_action(assessment, &features);
        if action == BuddyAction::Silent {
            if features.stuck_kind == StuckKind::Flow {
                return Some(None);
            }
            action = if assessment.is_stuck_prob >= 0.7 {
                BuddyAction::OfferHelp
            } else {
                BuddyAction::DryQuip
            };
        }
        Some(self.speak(session, now_ms, action, assessment, &features))
    }

    /// Learns from a reaction. Returns `false` if the utterance is unknown, too old, or already
    /// got feedback.
    pub fn feedback(&mut self, utterance_id: u64, feedback: RewardFeedback, now_ms: u64) -> bool {
        let position = self
            .decisions
            .iter()
            .position(|d| d.utterance_id == utterance_id);
        let Some(decision) = position.and_then(|i| self.decisions.remove(i)) else {
            return false;
        };
        self.bandit.update(
            decision.action,
            decision.assessment,
            &decision.features,
            feedback,
        );
        if matches!(feedback, RewardFeedback::Dismissed) {
            self.tracker.record_dismissal(now_ms);
        }
        self.ports.store.save(&self.bandit);
        true
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn assess(&self) -> (BehaviorFeatures, StuckAssessment) {
        let features = self.tracker.extract_features(self.semantic_stagnation());
        let assessment = self.ports.classifier.assess(&features);
        (features, assessment)
    }

    /// Mean pairwise similarity of the latest distinct window titles.
    fn semantic_stagnation(&self) -> f32 {
        let embedder = &self.ports.embedder;
        let titles = self.tracker.recent_titles(5);
        let vecs: Vec<_> = titles.iter().map(|t| embedder.embed_text(t)).collect();
        let mut sum = 0.0;
        let mut count = 0.0;
        for (i, a) in vecs.iter().enumerate() {
            for b in &vecs[i + 1..] {
                sum += embedder.cosine_similarity(a, b);
                count += 1.0;
            }
        }
        if count == 0.0 {
            0.0
        } else {
            (sum / count).clamp(0.0, 1.0)
        }
    }

    fn speak(
        &mut self,
        session: SessionId,
        now_ms: u64,
        action: BuddyAction,
        assessment: StuckAssessment,
        features: &BehaviorFeatures,
    ) -> Option<Utterance> {
        let persona = self.sessions.get(&session)?;
        let spoken = self.tracker.spoken();
        let reply = self.ports.model.generate(
            &dialogue::instructions(persona, action, &spoken),
            &dialogue::prompt(features),
        );
        let phrasing = dialogue::phrase(persona, features, action, &spoken, reply);

        for text in std::iter::once(&phrasing.text).chain(&phrasing.shareable_text) {
            self.tracker.record_utterance(
                now_ms,
                Spoken {
                    text: text.clone(),
                    app: features.last_app.clone(),
                    title: features.last_title.clone(),
                },
            );
        }
        let id = self.new_id();
        if self.decisions.len() == MAX_OPEN_DECISIONS {
            self.decisions.pop_front();
        }
        self.decisions.push_back(Decision {
            utterance_id: id,
            action,
            assessment,
            features: features.clone(),
        });
        Some(Utterance {
            id,
            stuck_kind: features.stuck_kind,
            action,
            text: phrasing.text,
            shareable_text: phrasing.shareable_text,
            diagnosis: phrasing.diagnosis,
            next_step: phrasing.next_step,
            from_model: phrasing.from_model,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::adapters::HeuristicClassifierAdapter;
    use crate::adapters::embedding::HashingEmbeddingAdapter;
    use crate::domain::ActivitySnapshot;
    use crate::ports::ModelReply;

    /// Flips between two windows on every sample.
    struct PingPong;
    impl ActivitySensorPort for PingPong {
        fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot> {
            Some(ActivitySnapshot {
                timestamp_ms: now_ms,
                app_name: "Code".into(),
                window_title: ["lib.rs", "cargo test"][(now_ms / 3000 % 2) as usize].into(),
                ..Default::default()
            })
        }
    }

    struct NoModel;
    impl LanguageModelPort for NoModel {
        fn is_available(&self) -> bool {
            false
        }
        fn generate(&self, _: &str, _: &str) -> Option<ModelReply> {
            None
        }
    }

    #[derive(Clone, Default)]
    struct MemoryStore(Arc<Mutex<u32>>);
    impl PolicyStorePort for MemoryStore {
        fn load(&self) -> Option<ContextualBandit> {
            None
        }
        fn save(&self, _: &ContextualBandit) {
            *self.0.lock().unwrap() += 1;
        }
    }

    fn engine(store: &MemoryStore) -> Engine {
        Engine::new(Ports {
            sensor: Box::new(PingPong),
            embedder: Box::new(HashingEmbeddingAdapter),
            classifier: Box::new(HeuristicClassifierAdapter),
            model: Box::new(NoModel),
            store: Box::new(store.clone()),
        })
    }

    fn run(engine: &mut Engine, ticks: std::ops::Range<u64>) -> Vec<(SessionId, Utterance)> {
        ticks
            .flat_map(|i| engine.tick(i * 3000).utterances)
            .collect()
    }

    #[test]
    fn speaks_once_to_every_session_then_cools_down() {
        let mut engine = engine(&MemoryStore::default());
        assert!(run(&mut engine, 0..10).is_empty(), "nobody is listening");

        let a = engine.register(Persona::default()).unwrap();
        let b = engine.register(Persona::default()).unwrap();
        let said = run(&mut engine, 10..50);
        assert_eq!(said.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [a, b]);

        engine.unregister(a);
        let later = run(&mut engine, 50..150);
        assert_eq!(later.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [b]);
    }

    #[test]
    fn feedback_counts_once_and_is_saved() {
        let store = MemoryStore::default();
        let mut engine = engine(&store);
        let session = engine.register(Persona::default()).unwrap();
        run(&mut engine, 0..10);

        let said = engine.check_now(session, 30_000).unwrap().unwrap();
        assert!(engine.feedback(said.id, RewardFeedback::Dismissed, 30_000));
        assert!(!engine.feedback(said.id, RewardFeedback::Dismissed, 30_000));
        assert_eq!(*store.0.lock().unwrap(), 1);
        // The dismissal silences it for 15 minutes, well past the normal 5.
        assert!(run(&mut engine, 10..300).is_empty());
    }

    #[test]
    fn check_now_needs_a_session_and_respects_flow() {
        let mut engine = engine(&MemoryStore::default());
        assert!(engine.check_now(99, 0).is_none());
        let session = engine.register(Persona::default()).unwrap();
        assert!(engine.check_now(session, 0).unwrap().is_none());
    }
}
