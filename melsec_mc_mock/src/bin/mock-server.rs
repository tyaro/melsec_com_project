use clap::Parser;
use tracing_subscriber;

#[derive(Parser)]
struct Opts {
    /// listen address, e.g. 127.0.0.1:5000
    #[clap(long, default_value = "127.0.0.1:5000")]
    listen: String,
    /// optional admin HTTP bind address, e.g. 127.0.0.1:8000
    #[clap(long)]
    admin: Option<String>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let opts = Opts::parse();
    tracing_subscriber::fmt::init();

    let server = melsec_mc_mock::MockServer::new();
    tracing::info!(listen = %opts.listen, "starting mock server");

    // If admin address provided, start admin server in background
    if let Some(admin_bind) = opts.admin.clone() {
        let admin_srv = server.clone();
        tracing::info!(admin = %admin_bind, "starting admin HTTP server");
        tokio::spawn(async move {
            if let Err(e) = admin_srv.run_admin(&admin_bind).await {
                tracing::error!(%e, "admin server failed");
            }
        });
    }

    // Run the MC listener (blocks until error)
    server.run_listener(&opts.listen).await?;
    Ok(())
}
