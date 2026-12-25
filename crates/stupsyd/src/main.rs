// Keeps a console window from flashing up when a GUI app starts the daemon.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;
use std::sync::mpsc;
use std::time::Duration;

use stupsy_core::adapters::HeuristicClassifierAdapter;
use stupsy_core::adapters::embedding::HashingEmbeddingAdapter;
use stupsy_core::engine::{Engine, Ports};
use stupsyd::adapters::files::{self, FilePolicyStore};
use stupsyd::adapters::helper_model::HelperModelAdapter;
use stupsyd::adapters::{grpc, platform_sensor};
use stupsyd::proto::v1::Endpoint;
use stupsyd::runtime;
use tokio::net::TcpListener;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(3);

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("stupsyd {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let dir = files::data_dir()?;
    let Some(_lock) = files::lock_instance(&dir)? else {
        eprintln!("stupsyd is already running");
        return Ok(());
    };

    let engine = Engine::new(Ports {
        sensor: platform_sensor(),
        embedder: Box::new(HashingEmbeddingAdapter),
        classifier: Box::new(HeuristicClassifierAdapter),
        model: Box::new(HelperModelAdapter::beside_executable()),
        store: Box::new(FilePolicyStore::new(&dir)),
    });
    let (commands, receiver) = mpsc::channel();
    std::thread::spawn(move || runtime::run(engine, receiver, SAMPLE_INTERVAL));

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret)?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let address = listener.local_addr()?.to_string();
    eprintln!(
        "stupsyd is listening on {address}, see {}",
        dir.join("endpoint.json").display()
    );
    files::write_endpoint(
        &dir,
        &Endpoint {
            address,
            token: token.clone(),
        },
    )?;
    grpc::serve(listener, &token, commands).await?;
    Ok(())
}
