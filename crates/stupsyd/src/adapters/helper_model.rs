use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use stupsy_core::ports::{LanguageModelPort, ModelReply};

use crate::proto::helper::{GenerateRequest, GenerateResponse};

const TIMEOUT: Duration = Duration::from_secs(20);

/// Runs the platform's on-device model through a helper program. The protocol is specified in
/// `proto/stupsy/helper/v1/helper.proto`, so any platform can supply its own.
pub struct HelperModelAdapter {
    path: PathBuf,
    timeout: Duration,
}

impl HelperModelAdapter {
    /// Looks for `stupsy-fm` next to the running executable.
    pub fn beside_executable() -> Self {
        let mut path = std::env::current_exe().unwrap_or_default();
        path.set_file_name(format!("stupsy-fm{}", std::env::consts::EXE_SUFFIX));
        Self {
            path,
            timeout: TIMEOUT,
        }
    }

    /// The helper's output if it exits successfully in time.
    fn run(&self, args: &[&str], input: Vec<u8>) -> Option<Vec<u8>> {
        let mut child = Command::new(&self.path)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let mut stdout = child.stdout.take()?;
        let (sender, output) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
            drop(stdin);
            let mut output = Vec::new();
            let _ = stdout.read_to_end(&mut output);
            let _ = sender.send(output);
        });
        let output = output.recv_timeout(self.timeout).ok();
        if output.is_none() {
            let _ = child.kill();
        }
        let status = child.wait().ok()?;
        output.filter(|_| status.success())
    }
}

impl LanguageModelPort for HelperModelAdapter {
    fn is_available(&self) -> bool {
        self.run(&["--check"], Vec::new()).is_some()
    }

    fn generate(&self, instructions: &str, prompt: &str) -> Option<ModelReply> {
        let request = GenerateRequest {
            instructions: instructions.into(),
            prompt: prompt.into(),
        };
        let output = self.run(&[], serde_json::to_vec(&request).ok()?)?;
        let reply: GenerateResponse = serde_json::from_slice(&output).ok()?;
        Some(ModelReply {
            text: reply.text,
            shareable_text: reply.shareable_text,
            diagnosis: reply.diagnosis,
            next_step: reply.next_step,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Swift helper declares its structs by hand. This catches it drifting from the contract.
    #[test]
    fn apple_helper_matches_the_contract() {
        let swift = include_str!("../../../../helpers/apple/stupsy-fm.swift");
        for message in [
            serde_json::to_value(GenerateRequest::default()).unwrap(),
            serde_json::to_value(GenerateResponse::default()).unwrap(),
        ] {
            for field in message.as_object().unwrap().keys() {
                let declaration = format!("let {field}: String");
                assert!(swift.lines().any(|l| l.trim() == declaration), "{field}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_helper_and_gives_up_on_a_hanging_one() {
        use std::os::unix::fs::PermissionsExt;

        let path = std::env::temp_dir().join(format!("stupsy-fm-test-{}", std::process::id()));
        let helper = |script: &str| {
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
            HelperModelAdapter {
                path: path.clone(),
                timeout: Duration::from_secs(1),
            }
        };

        let echo = r#"grep -q '"prompt":"p"' && echo '{"text":"Hm.","nextStep":"Rest."}'"#;
        let reply = helper(echo).generate("i", "p").unwrap();
        assert_eq!(
            (reply.text.as_str(), reply.next_step.as_str()),
            ("Hm.", "Rest.")
        );

        assert!(helper("cat; exit 3").generate("i", "p").is_none());
        assert!(helper("exec sleep 60").generate("i", "p").is_none());
        assert!(!helper("exit 1").is_available());
        std::fs::remove_file(&path).unwrap();
        assert!(helper_missing(&path));
    }

    #[cfg(unix)]
    fn helper_missing(path: &std::path::Path) -> bool {
        let adapter = HelperModelAdapter {
            path: path.into(),
            timeout: TIMEOUT,
        };
        !adapter.is_available()
    }
}
