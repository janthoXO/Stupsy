//! Talks to the real server over a real socket, the way a client would.

use std::sync::mpsc;
use std::time::Duration;

use stupsy_core::adapters::HeuristicClassifierAdapter;
use stupsy_core::adapters::embedding::HashingEmbeddingAdapter;
use stupsy_core::domain::ActivitySnapshot;
use stupsy_core::domain::bandit::ContextualBandit;
use stupsy_core::engine::{Engine, Ports};
use stupsy_core::ports::{ActivitySensorPort, LanguageModelPort, ModelReply, PolicyStorePort};
use stupsyd::adapters::grpc;
use stupsyd::proto::v1::stupsy_service_client::StupsyServiceClient;
use stupsyd::proto::v1::subscribe_response::Event;
use stupsyd::proto::v1::{
    CheckNowRequest, Feedback, Line, Persona, StuckKind, SubmitFeedbackRequest, SubscribeRequest,
    Voice,
};
use stupsyd::runtime;
use tokio::net::TcpListener;
use tonic::service::Interceptor;
use tonic::transport::Channel;
use tonic::{Code, Request, Status};

/// Flips between two windows whenever it is sampled.
struct Fakes(std::sync::atomic::AtomicU64);

impl ActivitySensorPort for Fakes {
    fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot> {
        let n = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some(ActivitySnapshot {
            timestamp_ms: now_ms,
            app_name: "Code".into(),
            window_title: ["lib.rs", "cargo test"][(n % 2) as usize].into(),
            ..Default::default()
        })
    }
}

impl LanguageModelPort for Fakes {
    fn is_available(&self) -> bool {
        false
    }
    fn generate(&self, _: &str, _: &str) -> Option<ModelReply> {
        None
    }
}

impl PolicyStorePort for Fakes {
    fn load(&self) -> Option<ContextualBandit> {
        None
    }
    fn save(&self, _: &ContextualBandit) {}
}

async fn start_server(token: &'static str) -> Channel {
    let engine = Engine::new(Ports {
        sensor: Box::new(Fakes(0.into())),
        embedder: Box::new(HashingEmbeddingAdapter),
        classifier: Box::new(HeuristicClassifierAdapter),
        model: Box::new(Fakes(0.into())),
        store: Box::new(Fakes(0.into())),
    });
    let (commands, receiver) = mpsc::channel();
    std::thread::spawn(move || runtime::run(engine, receiver, Duration::from_millis(10)));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(grpc::serve(listener, token, commands));
    Channel::from_shared(format!("http://{address}"))
        .unwrap()
        .connect()
        .await
        .unwrap()
}

fn bearer(token: &'static str) -> impl Interceptor + Clone {
    move |mut request: Request<()>| -> Result<Request<()>, Status> {
        let value = format!("Bearer {token}").parse().unwrap();
        request.metadata_mut().insert("authorization", value);
        Ok(request)
    }
}

/// Both loop patterns get the same line, since either may be detected first.
fn cat(text: &str) -> SubscribeRequest {
    let lines = [StuckKind::RevisitLoop, StuckKind::PingPongLoop].map(|kind| Line {
        stuck_kind: kind.into(),
        text: text.into(),
    });
    SubscribeRequest {
        persona: Some(Persona {
            name: "a cat".into(),
            to_user: Some(Voice {
                lines: lines.into(),
                ..Default::default()
            }),
            to_others: Some(Voice::default()),
        }),
    }
}

#[tokio::test]
async fn rejects_calls_without_the_token() {
    let channel = start_server("secret").await;
    let mut anonymous = StupsyServiceClient::new(channel.clone());
    let error = anonymous.subscribe(cat("Meow.")).await.unwrap_err();
    assert_eq!(error.code(), Code::Unauthenticated);

    let mut wrong = StupsyServiceClient::with_interceptor(channel, bearer("guess"));
    let error = wrong.subscribe(cat("Meow.")).await.unwrap_err();
    assert_eq!(error.code(), Code::Unauthenticated);
}

#[tokio::test]
async fn subscribe_hear_react() {
    let channel = start_server("secret").await;
    let mut client = StupsyServiceClient::with_interceptor(channel, bearer("secret"));

    let error = client.subscribe(cat("{oops}")).await.unwrap_err();
    assert_eq!(error.code(), Code::InvalidArgument);

    let mut events = client
        .subscribe(cat("Meow, {app}."))
        .await
        .unwrap()
        .into_inner();
    let first = events.message().await.unwrap().unwrap().event.unwrap();
    let Event::Registered(registered) = first else {
        panic!("expected Registered, got {first:?}");
    };

    let utterance = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let event = events.message().await.unwrap().unwrap().event.unwrap();
            if let Event::Utterance(utterance) = event {
                return utterance;
            }
        }
    })
    .await
    .expect("an utterance");
    assert_eq!(utterance.text, "Meow, Code.");
    assert!(!utterance.shareable_text.unwrap().contains("Code"));

    let feedback = SubmitFeedbackRequest {
        utterance_id: utterance.id,
        feedback: Feedback::Dismissed.into(),
    };
    client.submit_feedback(feedback).await.unwrap();
    let error = client.submit_feedback(feedback).await.unwrap_err();
    assert_eq!(error.code(), Code::NotFound);

    // Asking still works during the quiet period that the dismissal started.
    let session_id = registered.session_id;
    let asked = client
        .check_now(CheckNowRequest { session_id })
        .await
        .unwrap();
    assert_eq!(asked.into_inner().utterance.unwrap().text, "Meow, Code.");
    let error = client
        .check_now(CheckNowRequest { session_id: 999 })
        .await
        .unwrap_err();
    assert_eq!(error.code(), Code::NotFound);
}
