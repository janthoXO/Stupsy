//! Serves `stupsy.v1.StupsyService`: checks the token and translates between proto and domain.

use std::pin::Pin;
use std::sync::mpsc::Sender;

use stupsy_core::domain::dialogue::{Line, Persona, Voice};
use stupsy_core::domain::{BuddyAction, RewardFeedback, StuckKind, Utterance};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status};

use crate::proto::v1 as pb;
use crate::proto::v1::stupsy_service_server::{StupsyService, StupsyServiceServer};
use crate::runtime::{Command, Event};

/// Events a client may fall behind by before it starts missing some.
const EVENT_BUFFER: usize = 16;

/// Serves until the listener fails. Any local process can reach a loopback port, so every call has
/// to carry the token, which only the current user can read.
pub async fn serve(
    listener: TcpListener,
    token: &str,
    commands: Sender<Command>,
) -> Result<(), tonic::transport::Error> {
    let expected = format!("Bearer {token}");
    let authenticate = move |request: Request<()>| {
        let sent = request.metadata().get("authorization");
        if sent.is_some_and(|sent| sent.as_bytes() == expected.as_bytes()) {
            Ok(request)
        } else {
            Err(Status::unauthenticated(
                "missing or wrong token, see endpoint.json",
            ))
        }
    };
    tonic::transport::Server::builder()
        .add_service(StupsyServiceServer::with_interceptor(
            Service { commands },
            authenticate,
        ))
        .serve_with_incoming(TcpListenerStream::new(listener))
        .await
}

struct Service {
    commands: Sender<Command>,
}

impl Service {
    async fn ask<T>(
        &self,
        command: impl FnOnce(oneshot::Sender<T>) -> Command,
    ) -> Result<T, Status> {
        let stopped = || Status::unavailable("the engine has stopped");
        let (reply, answer) = oneshot::channel();
        self.commands.send(command(reply)).map_err(|_| stopped())?;
        answer.await.map_err(|_| stopped())
    }
}

#[tonic::async_trait]
impl StupsyService for Service {
    type SubscribeStream =
        Pin<Box<dyn Stream<Item = Result<pb::SubscribeResponse, Status>> + Send>>;

    async fn subscribe(
        &self,
        request: Request<pb::SubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let persona = persona(request.into_inner().persona.unwrap_or_default())?;
        let (events, receiver) = mpsc::channel(EVENT_BUFFER);
        self.ask(|reply| Command::Register {
            persona,
            events,
            reply,
        })
        .await?
        .map_err(Status::invalid_argument)?;
        let stream = ReceiverStream::new(receiver).map(|event| Ok(event.into()));
        Ok(Response::new(Box::pin(stream)))
    }

    async fn check_now(
        &self,
        request: Request<pb::CheckNowRequest>,
    ) -> Result<Response<pb::CheckNowResponse>, Status> {
        let session = request.into_inner().session_id;
        let utterance = self
            .ask(|reply| Command::CheckNow { session, reply })
            .await?
            .ok_or_else(|| Status::not_found("no such session"))?;
        Ok(Response::new(pb::CheckNowResponse {
            utterance: utterance.map(Into::into),
        }))
    }

    async fn submit_feedback(
        &self,
        request: Request<pb::SubmitFeedbackRequest>,
    ) -> Result<Response<pb::SubmitFeedbackResponse>, Status> {
        let request = request.into_inner();
        let feedback = match request.feedback() {
            pb::Feedback::Engaged => RewardFeedback::Engaged,
            pb::Feedback::Ignored => RewardFeedback::Ignored,
            pb::Feedback::Dismissed => RewardFeedback::Dismissed,
            pb::Feedback::Unspecified => {
                return Err(Status::invalid_argument("feedback is not set"));
            }
        };
        let utterance_id = request.utterance_id;
        let known = self
            .ask(|reply| Command::Feedback {
                utterance_id,
                feedback,
                reply,
            })
            .await?;
        if !known {
            return Err(Status::not_found(
                "unknown utterance, or it already got feedback",
            ));
        }
        Ok(Response::new(pb::SubmitFeedbackResponse {}))
    }
}

fn persona(persona: pb::Persona) -> Result<Persona, Status> {
    Ok(Persona {
        name: persona.name,
        to_user: voice(persona.to_user.unwrap_or_default())?,
        to_others: persona.to_others.map(voice).transpose()?,
    })
}

fn voice(voice: pb::Voice) -> Result<Voice, Status> {
    let line = |line: pb::Line| {
        let stuck_kind = match line.stuck_kind() {
            pb::StuckKind::Flow => StuckKind::Flow,
            pb::StuckKind::Idle => StuckKind::Idle,
            pb::StuckKind::RevisitLoop => StuckKind::RevisitLoop,
            pb::StuckKind::PingPongLoop => StuckKind::PingPongLoop,
            pb::StuckKind::SemanticStagnation => StuckKind::SemanticStagnation,
            pb::StuckKind::Unspecified => {
                return Err(Status::invalid_argument("a line has no stuck_kind"));
            }
        };
        Ok(Line {
            stuck_kind,
            text: line.text,
        })
    };
    Ok(Voice {
        instructions: voice.instructions,
        max_chars: voice.max_chars as usize,
        lines: voice
            .lines
            .into_iter()
            .map(line)
            .collect::<Result<_, _>>()?,
    })
}

impl From<StuckKind> for pb::StuckKind {
    fn from(kind: StuckKind) -> Self {
        match kind {
            StuckKind::Flow => Self::Flow,
            StuckKind::Idle => Self::Idle,
            StuckKind::RevisitLoop => Self::RevisitLoop,
            StuckKind::PingPongLoop => Self::PingPongLoop,
            StuckKind::SemanticStagnation => Self::SemanticStagnation,
        }
    }
}

impl From<Utterance> for pb::Utterance {
    fn from(utterance: Utterance) -> Self {
        let action = match utterance.action {
            BuddyAction::Silent => pb::Action::Unspecified,
            BuddyAction::DryQuip => pb::Action::DryQuip,
            BuddyAction::OfferHelp => pb::Action::OfferHelp,
        };
        Self {
            id: utterance.id,
            stuck_kind: pb::StuckKind::from(utterance.stuck_kind).into(),
            action: action.into(),
            text: utterance.text,
            shareable_text: utterance.shareable_text,
            diagnosis: utterance.diagnosis,
            next_step: utterance.next_step,
            from_model: utterance.from_model,
        }
    }
}

impl From<Event> for pb::SubscribeResponse {
    fn from(event: Event) -> Self {
        use pb::subscribe_response::Event as PbEvent;
        let event = match event {
            Event::Registered {
                session,
                stuck_kind,
                model_available,
            } => PbEvent::Registered(pb::Registered {
                session_id: session,
                stuck_kind: pb::StuckKind::from(stuck_kind).into(),
                model_available,
            }),
            Event::StuckKindChanged(kind) => PbEvent::StuckKindChanged(pb::StuckKindChanged {
                stuck_kind: pb::StuckKind::from(kind).into(),
            }),
            Event::Utterance(utterance) => PbEvent::Utterance(utterance.into()),
        };
        Self { event: Some(event) }
    }
}
