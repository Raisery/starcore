fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto/sc/game/telemetry/v1/api.proto");
    println!("cargo:rerun-if-changed=proto/sc/game/telemetry/v1/types.proto");
    tonic_build::configure()
        .build_client(true)
        .build_server(true)
        .compile(
            &["proto/sc/game/telemetry/v1/api.proto"],
            &["proto"],
        )?;
    Ok(())
}
