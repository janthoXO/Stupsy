//! A minimal client: finds the running stupsyd, subscribes as a cat and prints what it hears.
//! `cargo run --example listen`

use stupsyd::adapters::files::data_dir;
use stupsyd::proto::v1::stupsy_service_client::StupsyServiceClient;
use stupsyd::proto::v1::subscribe_response::Event;
use stupsyd::proto::v1::{
    CheckNowRequest, Endpoint, Line, Persona, StuckKind, SubscribeRequest, Voice,
};
use tonic::Request;
use tonic::transport::Channel;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let endpoint: Endpoint =
        serde_json::from_slice(&std::fs::read(data_dir()?.join("endpoint.json"))?)?;
    let bearer =
        format!("Bearer {}", endpoint.token).parse::<tonic::metadata::MetadataValue<_>>()?;
    let channel = Channel::from_shared(format!("http://{}", endpoint.address))?
        .connect()
        .await?;
    let mut client = StupsyServiceClient::with_interceptor(channel, move |mut r: Request<()>| {
        r.metadata_mut().insert("authorization", bearer.clone());
        Ok(r)
    });

    let persona = Persona {
        name: "a deadpan desk cat sitting on the user's keyboard".into(),
        to_user: Some(Voice {
            instructions: "Call the user your owner. One sentence.".into(),
            lines: vec![Line {
                stuck_kind: StuckKind::Idle.into(),
                text: "{idle_seconds} seconds without a key press. My spot is getting cold.".into(),
            }],
            ..Default::default()
        }),
        to_others: Some(Voice {
            instructions: "Say \"my owner\". Your readers are other cats.".into(),
            max_chars: 95,
            lines: vec![],
        }),
    };
    let request = SubscribeRequest {
        persona: Some(persona),
    };
    let mut events = client.subscribe(request).await?.into_inner();
    while let Some(message) = events.message().await? {
        println!("{:#?}", message.event);
        if let Some(Event::Registered(registered)) = message.event {
            let session_id = registered.session_id;
            let answer = client.check_now(CheckNowRequest { session_id }).await?;
            println!("CheckNow: {:#?}", answer.into_inner().utterance);
        }
    }
    Ok(())
}
