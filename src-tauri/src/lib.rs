pub mod adapters;
pub mod domain;
pub mod ports;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{Emitter, Manager, State};

use crate::adapters::embedding::HashingEmbeddingAdapter;
use crate::adapters::macos_sensor::MacOsSensorAdapter;
use crate::adapters::{HeuristicClassifierAdapter, HybridDialogueAdapter};
use crate::domain::bandit::ContextualBandit;
use crate::domain::tracker::ActivityTracker;
use crate::domain::{
    ActivitySnapshot, BehaviorFeatures, BuddyAction, BuddyResponse, RewardFeedback,
    StuckAssessment, StuckKind,
};
use crate::ports::{
    ActivitySensorPort, DecisionClassifierPort, DialoguePort, EmbeddingPort,
};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct BuddyStatePayload {
    pub features: BehaviorFeatures,
    pub last_response: Option<BuddyResponse>,
    pub fm_available: bool,
}

#[derive(Debug, Clone, Serialize)]
struct StateTickPayload {
    features: BehaviorFeatures,
    fm_available: bool,
}

struct InnerState {
    tracker: ActivityTracker,
    bandit: ContextualBandit,
    last_features: BehaviorFeatures,
    last_assessment: Option<StuckAssessment>,
    last_response: Option<BuddyResponse>,
    fm_available: bool,
    bandit_path: Option<PathBuf>,
}

impl InnerState {
    fn save_bandit(&self) {
        if let Some(path) = &self.bandit_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_vec_pretty(&self.bandit) {
                let _ = std::fs::write(path, json);
            }
        }
    }
}

struct SharedState(Arc<Mutex<InnerState>>);

fn compute_semantic_stagnation(tracker: &ActivityTracker, embedder: &dyn EmbeddingPort) -> f32 {
    let titles = tracker.recent_titles(5);
    if titles.len() < 2 {
        return 0.0;
    }
    let vecs: Vec<Vec<f32>> = titles.iter().map(|t| embedder.embed_text(t)).collect();
    let mut sum = 0.0;
    let mut count = 0u32;
    for i in 0..vecs.len() {
        for j in (i + 1)..vecs.len() {
            sum += embedder.cosine_similarity(&vecs[i], &vecs[j]);
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        (sum / count as f32).clamp(0.0, 1.0)
    }
}

fn evaluate_and_maybe_speak(
    state: &mut InnerState,
    embedder: &dyn EmbeddingPort,
    classifier: &dyn DecisionClassifierPort,
    dialogue: &dyn DialoguePort,
    ts_ms: u64,
    force_check: bool,
) -> Option<BuddyResponse> {
    let stagnation = compute_semantic_stagnation(&state.tracker, embedder);
    let features = state.tracker.extract_features(stagnation);
    let assessment = classifier.assess(&features);
    state.last_features = features.clone();
    state.last_assessment = Some(assessment);

    if !force_check && !state.tracker.can_speak(ts_ms, &features) {
        return None;
    }

    let mut action = state.bandit.select_action(assessment, &features);
    if force_check && action == BuddyAction::Silent && features.stuck_kind != StuckKind::Flow {
        action = if assessment.is_stuck_prob >= 0.7 {
            BuddyAction::OfferHelp
        } else {
            BuddyAction::DryQuip
        };
    }

    let recent = state.tracker.recent_quips();
    let response = dialogue.generate(&features, action, &recent)?;
    state.tracker.record_utterance(ts_ms, &response.message);
    state.last_response = Some(response.clone());
    Some(response)
}

#[tauri::command]
fn get_buddy_state(state: State<SharedState>) -> Result<BuddyStatePayload, String> {
    let guard = state.0.lock().map_err(|_| "state lock poisoned".to_string())?;
    Ok(BuddyStatePayload {
        features: guard.last_features.clone(),
        last_response: guard.last_response.clone(),
        fm_available: guard.fm_available,
    })
}

#[tauri::command]
fn submit_feedback(state: State<SharedState>, feedback: RewardFeedback) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|_| "state lock poisoned".to_string())?;
    let action = guard
        .last_response
        .as_ref()
        .map(|r| r.action)
        .unwrap_or(BuddyAction::DryQuip);
    let assessment = guard.last_assessment.unwrap_or(StuckAssessment {
        is_stuck_prob: 0.5,
        interruptibility: 0.5,
        stuck_kind: guard.last_features.stuck_kind,
    });
    let features = guard.last_features.clone();
    guard.bandit.update(action, assessment, &features, feedback);
    if matches!(feedback, RewardFeedback::Dismissed) {
        guard.tracker.record_dismissal(now_ms());
    }
    guard.save_bandit();
    Ok(())
}

#[tauri::command]
fn simulate_event(
    app: tauri::AppHandle,
    state: State<SharedState>,
    app_name: String,
    window_title: String,
    idle_seconds: u64,
) -> Result<BuddyStatePayload, String> {
    let ts = now_ms();
    let mut guard = state.0.lock().map_err(|_| "state lock poisoned".to_string())?;
    guard.tracker.record(ActivitySnapshot {
        timestamp_ms: ts,
        app_name,
        window_title,
        normalized_target: String::new(),
        idle_seconds,
    });
    let embedder = HashingEmbeddingAdapter;
    let stagnation = compute_semantic_stagnation(&guard.tracker, &embedder);
    let features = guard.tracker.extract_features(stagnation);
    guard.last_features = features.clone();
    let payload = BuddyStatePayload {
        features: features.clone(),
        last_response: guard.last_response.clone(),
        fm_available: guard.fm_available,
    };
    let fm_available = guard.fm_available;
    drop(guard);

    let _ = app.emit(
        "stupsy://state",
        StateTickPayload {
            features,
            fm_available,
        },
    );
    Ok(payload)
}

#[tauri::command]
fn trigger_check_now(
    app: tauri::AppHandle,
    state: State<SharedState>,
) -> Result<Option<BuddyResponse>, String> {
    let ts = now_ms();
    let embedder = HashingEmbeddingAdapter;
    let classifier = HeuristicClassifierAdapter;
    let dialogue = HybridDialogueAdapter::default();

    let (response, features, fm_available) = {
        let mut guard = state.0.lock().map_err(|_| "state lock poisoned".to_string())?;
        let resp =
            evaluate_and_maybe_speak(&mut guard, &embedder, &classifier, &dialogue, ts, true);
        (resp, guard.last_features.clone(), guard.fm_available)
    };

    let _ = app.emit(
        "stupsy://state",
        StateTickPayload {
            features,
            fm_available,
        },
    );
    if let Some(ref resp) = response {
        let _ = app.emit("stupsy://utterance", resp.clone());
    }
    Ok(response)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let bandit_path = app
                .path()
                .app_data_dir()
                .ok()
                .map(|dir| dir.join("bandit_state.json"));

            let bandit = bandit_path
                .as_ref()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();

            let dialogue = HybridDialogueAdapter::default();
            let fm_available = dialogue.fm_available();

            let shared = Arc::new(Mutex::new(InnerState {
                tracker: ActivityTracker::default(),
                bandit,
                last_features: BehaviorFeatures {
                    idle_seconds: 0,
                    switches_per_min: 0.0,
                    revisit_count: 0,
                    revisit_score: 0.0,
                    pingpong_score: 0.0,
                    semantic_stagnation: 0.0,
                    stuck_kind: StuckKind::Flow,
                    last_app: String::new(),
                    last_target: String::new(),
                },
                last_assessment: None,
                last_response: None,
                fm_available,
                bandit_path,
            }));

            app.manage(SharedState(shared.clone()));

            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let sensor = MacOsSensorAdapter;
                let embedder = HashingEmbeddingAdapter;
                let classifier = HeuristicClassifierAdapter;
                let dialogue = HybridDialogueAdapter::default();

                loop {
                    std::thread::sleep(Duration::from_secs(3));
                    let ts = now_ms();
                    if let Some(snapshot) = sensor.sample(ts) {
                        let (resp, features, fm_avail) = {
                            let Ok(mut guard) = shared.lock() else {
                                continue;
                            };
                            guard.tracker.record(snapshot);
                            let resp = evaluate_and_maybe_speak(
                                &mut guard,
                                &embedder,
                                &classifier,
                                &dialogue,
                                ts,
                                false,
                            );
                            (resp, guard.last_features.clone(), guard.fm_available)
                        };

                        let _ = handle.emit(
                            "stupsy://state",
                            StateTickPayload {
                                features,
                                fm_available: fm_avail,
                            },
                        );
                        if let Some(utterance) = resp {
                            let _ = handle.emit("stupsy://utterance", utterance);
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_buddy_state,
            submit_feedback,
            simulate_event,
            trigger_check_now
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
