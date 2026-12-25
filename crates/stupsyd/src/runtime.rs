//! Runs the engine on one thread. A slow model therefore delays the next sample, but never blocks
//! the server.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use stupsy_core::domain::dialogue::Persona;
use stupsy_core::domain::{RewardFeedback, StuckKind, Utterance};
use stupsy_core::engine::{Engine, SessionId};
use tokio::sync::{mpsc, oneshot};

pub enum Event {
    Registered {
        session: SessionId,
        stuck_kind: StuckKind,
        model_available: bool,
    },
    StuckKindChanged(StuckKind),
    Utterance(Utterance),
}

pub enum Command {
    /// The session ends when the receiving end of `events` is dropped.
    Register {
        persona: Persona,
        events: mpsc::Sender<Event>,
        reply: oneshot::Sender<Result<(), String>>,
    },
    CheckNow {
        session: SessionId,
        reply: oneshot::Sender<Option<Option<Utterance>>>,
    },
    Feedback {
        utterance_id: u64,
        feedback: RewardFeedback,
        reply: oneshot::Sender<bool>,
    },
}

/// Blocks until every command sender is gone.
pub fn run(mut engine: Engine, commands: Receiver<Command>, interval: Duration) {
    let mut sessions: HashMap<SessionId, mpsc::Sender<Event>> = HashMap::new();
    let mut next_tick = Instant::now() + interval;
    loop {
        match commands.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
            Ok(command) => handle(&mut engine, &mut sessions, command),
            Err(RecvTimeoutError::Timeout) => {
                tick(&mut engine, &mut sessions);
                next_tick = Instant::now() + interval;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

// A failed send means the client has gone or stopped reading. Either way there is nobody to tell.
fn handle(
    engine: &mut Engine,
    sessions: &mut HashMap<SessionId, mpsc::Sender<Event>>,
    command: Command,
) {
    match command {
        Command::Register {
            persona,
            events,
            reply,
        } => {
            let result = engine.register(persona).map(|session| {
                let _ = events.try_send(Event::Registered {
                    session,
                    stuck_kind: engine.stuck_kind(),
                    model_available: engine.model_available(),
                });
                sessions.insert(session, events);
            });
            let _ = reply.send(result);
        }
        Command::CheckNow { session, reply } => {
            let _ = reply.send(engine.check_now(session, now_ms()));
        }
        Command::Feedback {
            utterance_id,
            feedback,
            reply,
        } => {
            let _ = reply.send(engine.feedback(utterance_id, feedback, now_ms()));
        }
    }
}

fn tick(engine: &mut Engine, sessions: &mut HashMap<SessionId, mpsc::Sender<Event>>) {
    sessions.retain(|id, events| {
        let open = !events.is_closed();
        if !open {
            engine.unregister(*id);
        }
        open
    });
    let tick = engine.tick(now_ms());
    if let Some(kind) = tick.changed_to {
        for events in sessions.values() {
            let _ = events.try_send(Event::StuckKindChanged(kind));
        }
    }
    for (id, utterance) in tick.utterances {
        if let Some(events) = sessions.get(&id) {
            let _ = events.try_send(Event::Utterance(utterance));
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
