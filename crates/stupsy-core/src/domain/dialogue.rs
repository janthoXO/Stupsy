//! Turns a decision into words: persona, prompts, prepared lines and the privacy check.

use super::tracker::Spoken;
use super::{BehaviorFeatures, BuddyAction, StuckKind};
use crate::ports::ModelReply;

const DEFAULT_NAME: &str = "Stupsy, a minimalist, observant desktop buddy";
const DEFAULT_MAX_CHARS: usize = 200;
const MAX_NAME_CHARS: usize = 100;
const MAX_INSTRUCTION_CHARS: usize = 2000;
const MAX_LINES: usize = 100;
const MAX_LINE_CHARS: usize = 500;

const APP: &str = "{app}";
const PLACEHOLDERS: [&str; 3] = ["{visits}", "{idle_seconds}", "{switches_per_min}"];

/// A prepared remark for one pattern. May contain placeholders such as `{visits}`.
#[derive(Debug, Clone)]
pub struct Line {
    pub stuck_kind: StuckKind,
    pub text: String,
}

/// How to talk to one audience.
#[derive(Debug, Clone, Default)]
pub struct Voice {
    /// Free-form guidance for the language model.
    pub instructions: String,
    /// 0 means the default.
    pub max_chars: usize,
    /// Used when there is no usable model reply. Patterns without a line use the built-in ones.
    pub lines: Vec<Line>,
}

/// The character a client wants Stupsy to speak as.
#[derive(Debug, Clone, Default)]
pub struct Persona {
    /// Completes "You are ...". Empty means Stupsy itself.
    pub name: String,
    pub to_user: Voice,
    /// Enables `shareable_text`.
    pub to_others: Option<Voice>,
}

impl Persona {
    /// Personas come from other programs, so check them once on the way in.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.chars().count() > MAX_NAME_CHARS {
            return Err(format!(
                "persona.name is longer than {MAX_NAME_CHARS} characters"
            ));
        }
        self.to_user.validate("to_user", true)?;
        match &self.to_others {
            Some(voice) => voice.validate("to_others", false),
            None => Ok(()),
        }
    }
}

impl Voice {
    fn max_chars(&self) -> usize {
        if self.max_chars == 0 {
            DEFAULT_MAX_CHARS
        } else {
            self.max_chars
        }
    }

    fn validate(&self, field: &str, may_name_app: bool) -> Result<(), String> {
        if self.instructions.chars().count() > MAX_INSTRUCTION_CHARS {
            return Err(format!(
                "{field}.instructions is longer than {MAX_INSTRUCTION_CHARS} characters"
            ));
        }
        if self.max_chars != 0 && !(20..=1000).contains(&self.max_chars) {
            return Err(format!(
                "{field}.max_chars must be 0 or between 20 and 1000"
            ));
        }
        if self.lines.len() > MAX_LINES {
            return Err(format!("{field}.lines has more than {MAX_LINES} entries"));
        }
        for line in &self.lines {
            if line.text.trim().is_empty() || line.text.chars().count() > MAX_LINE_CHARS {
                return Err(format!(
                    "{field}.lines: each text needs 1 to {MAX_LINE_CHARS} characters"
                ));
            }
            let mut rest = line.text.clone();
            for placeholder in PLACEHOLDERS {
                rest = rest.replace(placeholder, "");
            }
            if may_name_app {
                rest = rest.replace(APP, "");
            }
            if rest.contains(['{', '}']) {
                return Err(format!(
                    "{field}.lines: placeholder not allowed here in {:?}",
                    line.text
                ));
            }
        }
        Ok(())
    }

    /// The prepared line that was used longest ago, or never.
    fn pick(&self, built_in: &[&str], features: &BehaviorFeatures, spoken: &[Spoken]) -> String {
        let own = self
            .lines
            .iter()
            .filter(|l| l.stuck_kind == features.stuck_kind)
            .map(|l| l.text.as_str());
        let mut candidates: Vec<String> = own.map(|l| fill(l, features)).collect();
        if candidates.is_empty() {
            candidates = built_in.iter().map(|l| fill(l, features)).collect();
        }
        let line = candidates
            .into_iter()
            .map(|c| truncate(&c, self.max_chars()))
            .min_by_key(|c| spoken.iter().rposition(|s| s.text == *c));
        line.unwrap_or_default()
    }
}

/// The words of an utterance, before it gets an id.
#[derive(Debug, Clone, PartialEq)]
pub struct Phrasing {
    pub text: String,
    pub shareable_text: Option<String>,
    pub diagnosis: Option<String>,
    pub next_step: Option<String>,
    pub from_model: bool,
}

/// Instructions for the language model.
pub fn instructions(persona: &Persona, action: BuddyAction, spoken: &[Spoken]) -> String {
    let name = match persona.name.trim() {
        "" => DEFAULT_NAME,
        name => name,
    };
    let to_others = match &persona.to_others {
        Some(voice) => format!(
            "shareableText is read by other people. Talk about the user in the third person, in at \
             most {} characters. Never mention app names, websites, file names or window titles. {}",
            voice.max_chars(),
            voice.instructions.trim()
        ),
        None => "Leave shareableText empty.".into(),
    };
    let action = match action {
        BuddyAction::OfferHelp => {
            "Offer help: give a one-sentence diagnosis and one concrete nextStep."
        }
        _ => "Make one dry remark. Leave diagnosis and nextStep empty.",
    };
    let recent: Vec<&str> = spoken.iter().map(|s| s.text.as_str()).collect();
    format!(
        "You are {name}.\n\
         Tone: dry, deadpan, understated, helpful without being peppy.\n\
         Never use exclamation marks or emojis.\n\
         {action}\n\
         text is read by the user. Address them directly, in at most {} characters. {}\n\
         {to_others}\n\
         Do not repeat these recent remarks: {}",
        persona.to_user.max_chars(),
        persona.to_user.instructions.trim(),
        recent.join(" | ")
    )
}

/// What the language model gets to know about the situation.
pub fn prompt(features: &BehaviorFeatures) -> String {
    let mut prompt = format!(
        "Pattern: {:?}\nApp: {}\nIdle seconds: {}\nVisits to the same window: {}\n\
         Window switches per minute: {:.0}\nKeys per minute: {:.0}",
        features.stuck_kind,
        features.last_app,
        features.idle_seconds,
        features.revisit_count,
        features.switches_per_min,
        features.keys_per_min,
    );
    if !features.last_title.is_empty() {
        prompt += &format!("\nWindow: {}", features.last_title);
    }
    prompt
}

/// Combines a model reply, if there is a usable one, with prepared lines.
pub fn phrase(
    persona: &Persona,
    features: &BehaviorFeatures,
    action: BuddyAction,
    spoken: &[Spoken],
    reply: Option<ModelReply>,
) -> Phrasing {
    let fits = |text: &str, voice: &Voice| {
        !text.trim().is_empty() && text.trim().chars().count() <= voice.max_chars()
    };
    let reply = reply.filter(|r| fits(&r.text, &persona.to_user));
    let from_model = reply.is_some();
    let reply = reply.unwrap_or_default();

    let help = (action == BuddyAction::OfferHelp).then(|| help_content(features));
    let text = if from_model {
        reply.text.trim().to_string()
    } else if let Some((message, ..)) = &help
        && !persona
            .to_user
            .lines
            .iter()
            .any(|l| l.stuck_kind == features.stuck_kind)
    {
        truncate(message, persona.to_user.max_chars())
    } else {
        persona
            .to_user
            .pick(quips(features.stuck_kind), features, spoken)
    };

    let shareable_text = persona.to_others.as_ref().map(|voice| {
        let candidate = reply.shareable_text.trim();
        if fits(candidate, voice) && !leaks(candidate, features, spoken) {
            candidate.to_string()
        } else {
            voice.pick(shareable_lines(features.stuck_kind), features, spoken)
        }
    });

    let or_default = |text: &str, default: String| match text.trim() {
        "" => default,
        text => text.to_string(),
    };
    let (diagnosis, next_step) = match help {
        Some((_, diagnosis, next_step)) => (
            Some(or_default(&reply.diagnosis, diagnosis)),
            Some(or_default(&reply.next_step, next_step)),
        ),
        None => (None, None),
    };

    Phrasing {
        text,
        shareable_text,
        diagnosis,
        next_step,
        from_model,
    }
}

/// Whether `text` reuses a word from any app name or window title the model has seen, which
/// includes the ones behind earlier remarks, since those are in its instructions.
// ponytail: literal words only, so a paraphrase ("your editor") passes. Drop model-written
// shareable text and use prepared lines alone if that ever matters.
fn leaks(text: &str, features: &BehaviorFeatures, spoken: &[Spoken]) -> bool {
    let text = text.to_lowercase();
    let contains_word_of = |source: &str, min_chars: usize| {
        source
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| !w.is_empty() && w.chars().count() >= min_chars && text.contains(w))
    };
    // Short title words ("the", "to") would reject nearly everything.
    contains_word_of(&features.last_app, 1)
        || contains_word_of(&features.last_title, 4)
        || spoken
            .iter()
            .any(|s| contains_word_of(&s.app, 1) || contains_word_of(&s.title, 4))
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut short: String = text.chars().take(max_chars - 1).collect();
    short.push('…');
    short
}

fn display_app(features: &BehaviorFeatures) -> &str {
    match features.last_app.trim() {
        "" => "this window",
        app => app,
    }
}

fn fill(line: &str, features: &BehaviorFeatures) -> String {
    line.replace("{visits}", &features.revisit_count.to_string())
        .replace("{idle_seconds}", &features.idle_seconds.to_string())
        .replace(
            "{switches_per_min}",
            &format!("{:.0}", features.switches_per_min),
        )
        .replace(APP, display_app(features))
}

fn quips(kind: StuckKind) -> &'static [&'static str] {
    match kind {
        StuckKind::RevisitLoop => &[
            "{app} again — visit #{visits}. Probably hasn't changed since last time.",
            "Back in {app} for round {visits}. Bold to expect a different outcome.",
            "Visit #{visits} to {app}. At this point it counts as a commute.",
        ],
        StuckKind::PingPongLoop => &[
            "You and {app} are playing a very dedicated game of ping-pong.",
            "Back to {app} already ({switches_per_min} switches/min). Your shortcut keys deserve overtime.",
            "Rapid round-trip to {app}. Still looking for the tab that wasn't there?",
        ],
        StuckKind::Idle => &[
            "{idle_seconds}s of stillness in {app}. Deep thought, or did you leave the desk?",
            "{app} has sat untouched for {idle_seconds}s. Just checking the cursor still works.",
            "{idle_seconds} seconds without a ripple in {app}. Even the scrollbar looks bored.",
        ],
        StuckKind::SemanticStagnation => &[
            "Lots of motion in {app}, very little change of scenery.",
            "Still circling the same corner of {app}. Same problem, new scroll position.",
            "{app} hasn't budged conceptually, even if the mouse has.",
        ],
        StuckKind::Flow => &[
            "Steady pace in {app}. Carry on, pretending I said nothing.",
            "Quietly moving along in {app}. Rare sighting.",
            "{app} looks under control. Nothing for me to complain about.",
        ],
    }
}

/// Built-in lines for other people. They never name what the user is looking at.
fn shareable_lines(kind: StuckKind) -> &'static [&'static str] {
    match kind {
        StuckKind::RevisitLoop => &[
            "My human keeps reopening the same thing. It has not changed.",
            "Visit #{visits} to the same window. My human remains hopeful.",
        ],
        StuckKind::PingPongLoop => &[
            "My human is playing window ping-pong again.",
            "My human is switching windows as if one of them will blink first.",
        ],
        StuckKind::Idle => &[
            "My human is a bit stuck right now.",
            "My human has gone very still. Probably thinking.",
        ],
        StuckKind::SemanticStagnation => &[
            "My human is circling the same problem again.",
            "My human is a bit stuck right now. Scenic route.",
        ],
        StuckKind::Flow => &["My human is actually working. Unsettling."],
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

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [StuckKind; 5] = [
        StuckKind::RevisitLoop,
        StuckKind::PingPongLoop,
        StuckKind::Idle,
        StuckKind::SemanticStagnation,
        StuckKind::Flow,
    ];

    fn sample_features(stuck_kind: StuckKind) -> BehaviorFeatures {
        BehaviorFeatures {
            idle_seconds: 95,
            switches_per_min: 14.0,
            revisit_count: 5,
            stuck_kind,
            last_app: "Code".into(),
            last_title: "secret_launch.rs".into(),
            ..Default::default()
        }
    }

    fn line(text: &str) -> Line {
        Line {
            stuck_kind: StuckKind::RevisitLoop,
            text: text.into(),
        }
    }

    fn cat() -> Persona {
        Persona {
            name: "a deadpan desk cat".into(),
            to_user: Voice {
                lines: vec![line("{app} again. I sat on it {visits} times.")],
                ..Default::default()
            },
            to_others: Some(Voice {
                max_chars: 40,
                ..Default::default()
            }),
        }
    }

    fn reply(text: &str, shareable_text: &str) -> Option<ModelReply> {
        Some(ModelReply {
            text: text.into(),
            shareable_text: shareable_text.into(),
            ..Default::default()
        })
    }

    fn said(text: &str, app: &str) -> Spoken {
        Spoken {
            text: text.into(),
            app: app.into(),
            title: String::new(),
        }
    }

    #[test]
    fn prepared_lines_rotate_by_least_recent_use() {
        let features = sample_features(StuckKind::RevisitLoop);
        let mut spoken = Vec::new();
        for _ in 0..4 {
            let quip = phrase(
                &Persona::default(),
                &features,
                BuddyAction::DryQuip,
                &spoken,
                None,
            );
            assert!(quip.text.contains("Code") && quip.text.contains('5'));
            assert!(quip.shareable_text.is_none() && quip.next_step.is_none());
            spoken.push(said(&quip.text, "Code"));
        }
        assert_ne!(spoken[0].text, spoken[1].text);
        assert_ne!(spoken[1].text, spoken[2].text);
        assert_eq!(spoken[3].text, spoken[0].text);
    }

    #[test]
    fn help_always_has_a_diagnosis_and_next_step() {
        for kind in KINDS {
            let features = sample_features(kind);
            let help = phrase(
                &Persona::default(),
                &features,
                BuddyAction::OfferHelp,
                &[],
                None,
            );
            assert!(!help.text.is_empty());
            assert!(help.diagnosis.unwrap().contains("Code"));
            assert!(!help.next_step.unwrap().is_empty());
        }
    }

    #[test]
    fn persona_shapes_prompt_and_prepared_lines() {
        let features = sample_features(StuckKind::RevisitLoop);
        let prompt = instructions(&cat(), BuddyAction::DryQuip, &[]);
        assert!(prompt.contains("a deadpan desk cat") && prompt.contains("at most 40 characters"));
        for action in [BuddyAction::DryQuip, BuddyAction::OfferHelp] {
            let phrasing = phrase(&cat(), &features, action, &[], None);
            assert_eq!(phrasing.text, "Code again. I sat on it 5 times.");
        }
    }

    #[test]
    fn model_reply_is_used_only_when_it_fits_and_does_not_leak() {
        let features = sample_features(StuckKind::Idle);
        let say = |r, spoken: &[Spoken]| phrase(&cat(), &features, BuddyAction::DryQuip, spoken, r);

        let good = say(reply("Still here.", "My owner naps."), &[]);
        assert!(good.from_model);
        assert_eq!(good.shareable_text.as_deref(), Some("My owner naps."));

        for leak in [
            "My owner stares at code.",
            "It is the LAUNCH thing.",
            "Slack, then nothing.",
        ] {
            let safe = say(reply("Hm.", leak), &[said("Slack again.", "Slack")]);
            assert!(safe.from_model);
            assert_ne!(safe.shareable_text.as_deref(), Some(leak));
        }

        let too_long = say(reply(&"a".repeat(201), "My owner naps."), &[]);
        assert!(!too_long.from_model && too_long.text.chars().count() <= 200);
    }

    #[test]
    fn built_in_shareable_lines_name_nothing_and_respect_the_limit() {
        for kind in KINDS {
            let features = sample_features(kind);
            for text in shareable_lines(kind) {
                assert!(!text.contains(APP));
            }
            let phrasing = phrase(&cat(), &features, BuddyAction::DryQuip, &[], None);
            assert!(phrasing.shareable_text.unwrap().chars().count() <= 40);
        }
    }

    #[test]
    fn validation_rejects_bad_personas() {
        assert!(cat().validate().is_ok());

        let mut leaky = cat();
        leaky.to_others.as_mut().unwrap().lines = vec![line("Stuck in {app}.")];
        assert!(leaky.validate().is_err());

        let mut typo = cat();
        typo.to_user.lines = vec![line("{vists} visits")];
        assert!(typo.validate().is_err());

        let mut tiny = cat();
        tiny.to_user.max_chars = 1;
        assert!(tiny.validate().is_err());
    }
}
