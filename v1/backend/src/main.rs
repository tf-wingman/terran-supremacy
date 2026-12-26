#[tokio::main]
async fn main() -> anyhow::Result<()> {
    terran_server::run().await
}
