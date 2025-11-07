use clap::Parser;
use tracing_subscriber;

#[derive(Parser)]
struct Opts {
    /// listen address, e.g. 127.0.0.1:5000
    #[clap(long, default_value = "127.0.0.1:5000")]
    listen: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let opts = Opts::parse();
    tracing_subscriber::fmt::init();

    let server = melsec_mc_mock::MockServer::new();
    tracing::info!(listen = %opts.listen, "starting mock server");
    server.run_listener(&opts.listen).await?;
    Ok(())
}
