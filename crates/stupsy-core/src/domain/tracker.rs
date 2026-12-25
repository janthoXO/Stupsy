use std::collections::{HashMap, VecDeque};

use super::{ActivitySnapshot, BehaviorFeatures, StuckKind};

const DEFAULT_WINDOW_MS: u64 = 10 * 60 * 1000;
const UTTERANCE_COOLDOWN_MS: u64 = 5 * 60 * 1000;
const DISMISS_COOLDOWN_MS: u64 = 15 * 60 * 1000;
const MAX_SPOKEN_HISTORY: usize = 15;

// Calibration knobs for the sensor's blind spots.
/// Typing at least this fast means the user is working, whatever the windows do.
const TYPING_FLOW_KEYS_PER_MIN: f32 = 60.0;
const TYPING_WINDOW_MS: u64 = 2 * 60 * 1000;
/// Visits (after the first) and A-B-A-B alternations that count as a full-strength loop.
const FULL_REVISIT_LOOP: f32 = 4.0;
const FULL_PINGPONG_LOOP: f32 = 2.0;
/// Without titles a target is a whole window, not a document or tab. Returning to one is far more
/// ordinary, so it takes more of it to look like a loop.
const UNTITLED_LOOP_FACTOR: f32 = 2.5;

/// Something Stupsy said, and what the user was looking at when it did.
#[derive(Debug, Clone)]
pub struct Spoken {
    pub text: String,
    pub app: String,
    pub title: String,
}

/// Normalizes a window title or URL so minor noise (hashes, query params, unsaved markers)
/// does not hide revisit loops.
fn normalize_target(app_name: &str, window_id: u64, window_title: &str) -> String {
    let trimmed = window_title.trim();
    let without_query = trimmed.split('?').next().unwrap_or(trimmed);
    let without_fragment = without_query.split('#').next().unwrap_or(without_query);
    let cleaned = without_fragment
        .trim_end_matches(" - Edited")
        .trim_end_matches(" *")
        .trim();

    if cleaned.is_empty() {
        format!("{}#{window_id}", app_name.to_lowercase())
    } else {
        format!("{}:{}", app_name.to_lowercase(), cleaned.to_lowercase())
    }
}

/// Sliding-window behavioral tracker + cooldown/novelty guards.
#[derive(Debug, Clone)]
pub struct ActivityTracker {
    window_ms: u64,
    /// Each snapshot with its normalized target.
    events: VecDeque<(String, ActivitySnapshot)>,
    last_spoke_ms: Option<u64>,
    last_dismissed_ms: Option<u64>,
    spoken: VecDeque<Spoken>,
}

impl Default for ActivityTracker {
    fn default() -> Self {
        Self {
            window_ms: DEFAULT_WINDOW_MS,
            events: VecDeque::new(),
            last_spoke_ms: None,
            last_dismissed_ms: None,
            spoken: VecDeque::new(),
        }
    }
}

impl ActivityTracker {
    /// Records a new activity sample and prunes events outside the sliding window.
    pub fn record(&mut self, snapshot: ActivitySnapshot) {
        let target = normalize_target(
            &snapshot.app_name,
            snapshot.window_id,
            &snapshot.window_title,
        );
        let cutoff = snapshot.timestamp_ms.saturating_sub(self.window_ms);
        while let Some((_, front)) = self.events.front() {
            if front.timestamp_ms < cutoff {
                self.events.pop_front();
            } else {
                break;
            }
        }
        self.events.push_back((target, snapshot));
    }

    /// The latest distinct targets that have a title, newest first.
    pub fn recent_titles(&self, limit: usize) -> Vec<String> {
        let mut seen: Vec<&str> = Vec::new();
        let mut titles = Vec::new();
        for (target, e) in self.events.iter().rev() {
            if titles.len() == limit {
                break;
            }
            if !e.window_title.is_empty() && !seen.contains(&target.as_str()) {
                seen.push(target);
                titles.push(format!("{} — {}", e.app_name, e.window_title));
            }
        }
        titles
    }

    fn keys_per_min(&self, latest: &ActivitySnapshot) -> f32 {
        let since = latest.timestamp_ms.saturating_sub(TYPING_WINDOW_MS);
        let Some((_, first)) = self.events.iter().find(|(_, e)| e.timestamp_ms >= since) else {
            return 0.0;
        };
        let keys = latest.key_presses.wrapping_sub(first.key_presses) as f32;
        let mins = (latest.timestamp_ms - first.timestamp_ms) as f32 / 60_000.0;
        // Dividing by at least a minute keeps a two-second burst from looking like sustained typing.
        keys / mins.max(1.0)
    }

    /// Computes behavioral features from the current sliding window.
    pub fn extract_features(&self, semantic_stagnation: f32) -> BehaviorFeatures {
        let Some((_, latest)) = self.events.back() else {
            return BehaviorFeatures::default();
        };
        let keys_per_min = self.keys_per_min(latest);
        let loop_factor = if self.events.iter().all(|(_, e)| e.window_title.is_empty()) {
            UNTITLED_LOOP_FACTOR
        } else {
            1.0
        };

        // Count distinct transitions between targets (ignores consecutive identical samples).
        let mut transitions: Vec<&str> = Vec::new();
        for (target, _) in &self.events {
            let target = target.as_str();
            if transitions.last().copied() != Some(target) {
                transitions.push(target);
            }
        }

        let switch_count = transitions.len().saturating_sub(1) as f32;
        let span_mins = self
            .events
            .front()
            .map(|(_, first)| {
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
        let revisit_score = (revisit_count.saturating_sub(1) as f32
            / (FULL_REVISIT_LOOP * loop_factor))
            .clamp(0.0, 1.0);

        // Ping-pong score: A -> B -> A -> B alternations in transitions.
        let mut alternations = 0u32;
        for win in transitions.windows(4) {
            if win[0] == win[2] && win[1] == win[3] && win[0] != win[1] {
                alternations += 1;
            }
        }
        let pingpong_score =
            (alternations as f32 / (FULL_PINGPONG_LOOP * loop_factor)).clamp(0.0, 1.0);

        let idle_score = (latest.idle_seconds as f32 / 120.0).clamp(0.0, 1.0);

        let stuck_kind = if keys_per_min >= TYPING_FLOW_KEYS_PER_MIN {
            StuckKind::Flow
        } else if revisit_score >= 0.5 && revisit_score >= pingpong_score {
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
            keys_per_min,
            switches_per_min,
            revisit_count,
            revisit_score,
            pingpong_score,
            semantic_stagnation,
            stuck_kind,
            last_app: latest.app_name.clone(),
            last_title: latest.window_title.clone(),
        }
    }

    /// Hard cooldown & flow guards to prevent annoying interruptions.
    pub fn can_speak(&self, now_ms: u64, features: &BehaviorFeatures) -> bool {
        let within = |since: Option<u64>, cooldown| {
            since.is_some_and(|since| now_ms.saturating_sub(since) < cooldown)
        };
        // Suppress during steady flow (low idle, no loop).
        let in_flow = features.stuck_kind == StuckKind::Flow && features.idle_seconds < 10;
        !in_flow
            && !within(self.last_spoke_ms, UTTERANCE_COOLDOWN_MS)
            && !within(self.last_dismissed_ms, DISMISS_COOLDOWN_MS)
    }

    pub fn record_utterance(&mut self, now_ms: u64, spoken: Spoken) {
        self.last_spoke_ms = Some(now_ms);
        if self.spoken.len() >= MAX_SPOKEN_HISTORY {
            self.spoken.pop_front();
        }
        self.spoken.push_back(spoken);
    }

    pub fn record_dismissal(&mut self, now_ms: u64) {
        self.last_dismissed_ms = Some(now_ms);
    }

    /// What was said lately, oldest first.
    pub fn spoken(&self) -> Vec<Spoken> {
        self.spoken.iter().cloned().collect()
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
            idle_seconds: idle,
            ..Default::default()
        }
    }

    /// Flips between two untitled windows of one app, as macOS reports them.
    fn untitled_pingpong(samples: u64, keys_per_sample: u32) -> ActivityTracker {
        let mut tracker = ActivityTracker::default();
        for i in 0..samples {
            tracker.record(ActivitySnapshot {
                timestamp_ms: i * 10_000,
                app_name: "Code".into(),
                window_id: i % 2,
                key_presses: (u32::MAX - 5).wrapping_add(i as u32 * keys_per_sample),
                ..Default::default()
            });
        }
        tracker
    }

    #[test]
    fn untitled_windows_need_a_longer_loop() {
        let kind = |samples| {
            untitled_pingpong(samples, 0)
                .extract_features(0.0)
                .stuck_kind
        };
        assert_eq!(kind(4), StuckKind::Flow);
        assert_eq!(kind(6), StuckKind::PingPongLoop);
    }

    #[test]
    fn steady_typing_is_flow_even_across_counter_wraparound() {
        let feats = untitled_pingpong(12, 15).extract_features(0.0);
        assert!(
            (feats.keys_per_min - 90.0).abs() < 1.0,
            "{}",
            feats.keys_per_min
        );
        assert_eq!(feats.stuck_kind, StuckKind::Flow);
    }

    #[test]
    fn recent_titles_are_distinct_and_skip_untitled_windows() {
        let mut tracker = ActivityTracker::default();
        for (i, title) in ["a.rs", "a.rs", "", "b.rs", "b.rs"].into_iter().enumerate() {
            tracker.record(snap(i as u64, "Code", title, 0));
        }
        assert_eq!(tracker.recent_titles(5), ["Code — b.rs", "Code — a.rs"]);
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
            stuck_kind: StuckKind::RevisitLoop,
            ..Default::default()
        };
        assert!(!tracker.can_speak(200_000, &feats));
        assert!(tracker.can_speak(1_100_000, &feats));
    }
}
