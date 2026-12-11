use std::collections::{HashMap, VecDeque};

use super::{ActivitySnapshot, BehaviorFeatures, StuckKind};

const DEFAULT_WINDOW_MS: u64 = 10 * 60 * 1000;
const UTTERANCE_COOLDOWN_MS: u64 = 5 * 60 * 1000;
const DISMISS_COOLDOWN_MS: u64 = 15 * 60 * 1000;
const MAX_NOVELTY_HISTORY: usize = 15;

/// Normalizes a window title or URL so minor noise (hashes, query params, unsaved markers)
/// does not hide revisit loops.
pub fn normalize_target(app_name: &str, window_title: &str) -> String {
    let trimmed = window_title.trim();
    let without_query = trimmed.split('?').next().unwrap_or(trimmed);
    let without_fragment = without_query.split('#').next().unwrap_or(without_query);
    let cleaned = without_fragment
        .trim_end_matches(" - Edited")
        .trim_end_matches(" *")
        .trim();

    if cleaned.is_empty() {
        app_name.to_lowercase()
    } else {
        format!("{}:{}", app_name.to_lowercase(), cleaned.to_lowercase())
    }
}

/// Sliding-window behavioral tracker + cooldown/novelty guards.
#[derive(Debug, Clone)]
pub struct ActivityTracker {
    window_ms: u64,
    events: VecDeque<ActivitySnapshot>,
    last_spoke_ms: Option<u64>,
    last_dismissed_ms: Option<u64>,
    recent_quips: VecDeque<String>,
}

impl Default for ActivityTracker {
    fn default() -> Self {
        Self {
            window_ms: DEFAULT_WINDOW_MS,
            events: VecDeque::new(),
            last_spoke_ms: None,
            last_dismissed_ms: None,
            recent_quips: VecDeque::new(),
        }
    }
}

impl ActivityTracker {
    /// Records a new activity sample and prunes events outside the sliding window.
    pub fn record(&mut self, mut snapshot: ActivitySnapshot) {
        if snapshot.normalized_target.is_empty() {
            snapshot.normalized_target =
                normalize_target(&snapshot.app_name, &snapshot.window_title);
        }
        let cutoff = snapshot.timestamp_ms.saturating_sub(self.window_ms);
        while let Some(front) = self.events.front() {
            if front.timestamp_ms < cutoff {
                self.events.pop_front();
            } else {
                break;
            }
        }
        self.events.push_back(snapshot);
    }

    pub fn recent_titles(&self, limit: usize) -> Vec<String> {
        self.events
            .iter()
            .rev()
            .take(limit)
            .map(|e| format!("{} — {}", e.app_name, e.window_title))
            .collect()
    }

    /// Computes behavioral features from the current sliding window.
    pub fn extract_features(&self, semantic_stagnation: f32) -> BehaviorFeatures {
        let Some(latest) = self.events.back() else {
            return BehaviorFeatures {
                idle_seconds: 0,
                switches_per_min: 0.0,
                revisit_count: 0,
                revisit_score: 0.0,
                pingpong_score: 0.0,
                semantic_stagnation: 0.0,
                stuck_kind: StuckKind::Flow,
                last_app: String::new(),
                last_target: String::new(),
            };
        };

        // Count distinct transitions between targets (ignores consecutive identical samples).
        let mut transitions: Vec<&str> = Vec::new();
        for ev in &self.events {
            let target = ev.normalized_target.as_str();
            if transitions.last().copied() != Some(target) {
                transitions.push(target);
            }
        }

        let switch_count = transitions.len().saturating_sub(1) as f32;
        let span_mins = self
            .events
            .front()
            .map(|first| {
                let dt = latest.timestamp_ms.saturating_sub(first.timestamp_ms) as f32 / 60_000.0;
                dt.max(1.0)
            })
            .unwrap_or(1.0);
        let switches_per_min = switch_count / span_mins;

        // Revisit count: max visits to any single target in the transition sequence.
        let mut counts: HashMap<&str, u32> = HashMap::new();
        for t in &transitions {
            *counts.entry(t).or_insert(0) += 1;
        }
        let revisit_count = counts.values().copied().max().unwrap_or(0);
        let revisit_score = ((revisit_count.saturating_sub(1)) as f32 / 4.0).clamp(0.0, 1.0);

        // Ping-pong score: A -> B -> A -> B alternations in transitions.
        let mut alternations = 0u32;
        for win in transitions.windows(4) {
            if win[0] == win[2] && win[1] == win[3] && win[0] != win[1] {
                alternations += 1;
            }
        }
        let pingpong_score = (alternations as f32 / 2.0).clamp(0.0, 1.0);

        let idle_score = (latest.idle_seconds as f32 / 120.0).clamp(0.0, 1.0);

        let stuck_kind = if revisit_score >= 0.5 && revisit_score >= pingpong_score {
            StuckKind::RevisitLoop
        } else if pingpong_score >= 0.5 {
            StuckKind::PingPongLoop
        } else if idle_score >= 0.5 {
            StuckKind::Idle
        } else if semantic_stagnation >= 0.78 && transitions.len() >= 4 {
            StuckKind::SemanticStagnation
        } else {
            StuckKind::Flow
        };

        BehaviorFeatures {
            idle_seconds: latest.idle_seconds,
            switches_per_min,
            revisit_count,
            revisit_score,
            pingpong_score,
            semantic_stagnation,
            stuck_kind,
            last_app: latest.app_name.clone(),
            last_target: latest.window_title.clone(),
        }
    }

    /// Hard cooldown & flow guards to prevent annoying interruptions.
    pub fn can_speak(&self, now_ms: u64, features: &BehaviorFeatures) -> bool {
        if let Some(last) = self.last_spoke_ms {
            if now_ms.saturating_sub(last) < UTTERANCE_COOLDOWN_MS {
                return false;
            }
        }
        if let Some(dismissed) = self.last_dismissed_ms {
            if now_ms.saturating_sub(dismissed) < DISMISS_COOLDOWN_MS {
                return false;
            }
        }
        // Suppress during steady flow (low idle, no loop).
        if features.stuck_kind == StuckKind::Flow && features.idle_seconds < 10 {
            return false;
        }
        true
    }

    pub fn record_utterance(&mut self, now_ms: u64, message: &str) {
        self.last_spoke_ms = Some(now_ms);
        if self.recent_quips.len() >= MAX_NOVELTY_HISTORY {
            self.recent_quips.pop_front();
        }
        self.recent_quips.push_back(message.to_string());
    }

    pub fn record_dismissal(&mut self, now_ms: u64) {
        self.last_dismissed_ms = Some(now_ms);
    }

    pub fn is_novel(&self, candidate: &str) -> bool {
        !self.recent_quips.iter().any(|q| q == candidate)
    }

    pub fn recent_quips(&self) -> Vec<String> {
        self.recent_quips.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(ts: u64, app: &str, title: &str, idle: u64) -> ActivitySnapshot {
        ActivitySnapshot {
            timestamp_ms: ts,
            app_name: app.to_string(),
            window_title: title.to_string(),
            normalized_target: String::new(),
            idle_seconds: idle,
        }
    }

    #[test]
    fn detects_revisit_loop() {
        let mut tracker = ActivityTracker::default();
        tracker.record(snap(1_000, "Safari", "docs.rs/foo?p=1", 2));
        tracker.record(snap(20_000, "Code", "main.rs", 1));
        tracker.record(snap(40_000, "Safari", "docs.rs/foo#top", 3));
        tracker.record(snap(60_000, "Terminal", "cargo test", 1));
        tracker.record(snap(80_000, "Safari", "docs.rs/foo", 4));

        let feats = tracker.extract_features(0.2);
        assert_eq!(feats.revisit_count, 3);
        assert_eq!(feats.stuck_kind, StuckKind::RevisitLoop);
    }

    #[test]
    fn detects_pingpong_loop() {
        let mut tracker = ActivityTracker::default();
        tracker.record(snap(1_000, "Code", "lib.rs", 2));
        tracker.record(snap(10_000, "Terminal", "cargo test", 2));
        tracker.record(snap(20_000, "Code", "lib.rs", 2));
        tracker.record(snap(30_000, "Terminal", "cargo test", 2));

        let feats = tracker.extract_features(0.1);
        assert!(feats.pingpong_score >= 0.5);
    }

    #[test]
    fn enforces_dismiss_cooldown() {
        let mut tracker = ActivityTracker::default();
        tracker.record_dismissal(100_000);
        let feats = BehaviorFeatures {
            idle_seconds: 90,
            switches_per_min: 1.0,
            revisit_count: 4,
            revisit_score: 0.75,
            pingpong_score: 0.0,
            semantic_stagnation: 0.0,
            stuck_kind: StuckKind::RevisitLoop,
            last_app: "Safari".into(),
            last_target: "docs".into(),
        };
        assert!(!tracker.can_speak(200_000, &feats));
        assert!(tracker.can_speak(1_100_000, &feats));
    }
}
