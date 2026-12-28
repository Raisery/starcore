use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let opts = starcore_server::ServeOptions::from_env().expect("STARCORE_BIND");
    if let Err(e) = starcore_server::serve(opts).await {
        tracing::error!("{e}");
        std::process::exit(1);
    }
}
