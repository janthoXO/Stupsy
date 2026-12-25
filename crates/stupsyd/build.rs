fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../../proto");
    let files = protox::compile(
        ["stupsy/v1/stupsy.proto", "stupsy/helper/v1/helper.proto"],
        ["../../proto"],
    )?;

    // These messages travel as protobuf JSON.
    let json = "#[derive(serde::Serialize, serde::Deserialize)] #[serde(rename_all = \"camelCase\", default)]";
    tonic_prost_build::configure()
        .type_attribute(".stupsy.v1.Endpoint", json)
        .type_attribute(".stupsy.helper.v1", json)
        .compile_fds(files)?;
    Ok(())
}
