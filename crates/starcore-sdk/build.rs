fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto/sc/game/telemetry/v1/api.proto");
    println!("cargo:rerun-if-changed=proto/sc/game/telemetry/v1/types.proto");
    println!("cargo:rerun-if-changed=src/generated/sc.game.telemetry.v1.rs");

    #[cfg(feature = "gen-proto")]
    generate()?;

    Ok(())
}

#[cfg(feature = "gen-proto")]
fn generate() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::path::PathBuf::from("src/generated");
    std::fs::create_dir_all(&out)?;

    // Always use the bundled compiler so regen works without a system protoc
    // (including on Windows). Ignore a stale PROTOC pointing at a missing binary.
    let protoc = protoc_bin_vendored::protoc_bin_path()
        .map_err(|e| format!("bundled protoc is unavailable for this host: {e}"))?;
    std::env::set_var("PROTOC", &protoc);

    tonic_build::configure()
        .out_dir(&out)
        .build_client(true)
        .build_server(true)
        .compile(&["proto/sc/game/telemetry/v1/api.proto"], &["proto"])?;

    Ok(())
}
