use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::domain::{BehaviorFeatures, BuddyAction, BuddyResponse};
use crate::ports::DialoguePort;

#[derive(Serialize)]
struct FmRequest<'a> {
    action: &'a str,
    stuck_kind: &'a str,
    app_name: &'a str,
    window_title: &'a str,
    idle_seconds: u64,
    revisit_count: u32,
    recent_quips: &'a [String],
}

#[derive(Deserialize)]
struct FmResponse {
    message: String,
    diagnosis: Option<String>,
    next_step: Option<String>,
}

/// Optional adapter that delegates System-2 generation to a local `stupsy-fm` Swift helper
/// backed by Apple's on-device `FoundationModels` framework.
pub struct AppleFoundationModelsAdapter {
    helper_path: Option<PathBuf>,
}

impl Default for AppleFoundationModelsAdapter {
    fn default() -> Self {
        let candidate = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|dir| dir.join("stupsy-fm")))
            .filter(|p| p.exists());
        Self {
            helper_path: candidate,
        }
    }
}

impl AppleFoundationModelsAdapter {
    pub fn is_available(&self) -> bool {
        let Some(path) = &self.helper_path else {
            return false;
        };
        Command::new(path)
            .arg("--check")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

impl DialoguePort for AppleFoundationModelsAdapter {
    fn generate(
        &self,
        features: &BehaviorFeatures,
        action: BuddyAction,
        recent_quips: &[String],
    ) -> Option<BuddyResponse> {
        if action == BuddyAction::Silent {
            return None;
        }
        let path = self.helper_path.as_ref()?;

        let req = FmRequest {
            action: match action {
                BuddyAction::DryQuip => "DryQuip",
                BuddyAction::OfferHelp => "OfferHelp",
                BuddyAction::Silent => return None,
            },
            stuck_kind: &format!("{:?}", features.stuck_kind),
            app_name: &features.last_app,
            window_title: &features.last_target,
            idle_seconds: features.idle_seconds,
            revisit_count: features.revisit_count,
            recent_quips,
        };

        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;

        if let Some(mut stdin) = child.stdin.take() {
            let payload = serde_json::to_vec(&req).ok()?;
            stdin.write_all(&payload).ok()?;
        }

        let output = child.wait_with_output().ok()?;
        if !output.status.success() {
            return None;
        }

        let parsed: FmResponse = serde_json::from_slice(&output.stdout).ok()?;
        Some(BuddyResponse {
            action,
            message: parsed.message,
            diagnosis: parsed.diagnosis,
            next_step: parsed.next_step,
            source: "apple-foundation-models".into(),
        })
    }
}
