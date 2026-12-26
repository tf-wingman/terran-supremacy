use anyhow::{Context, Result, ensure};
use sqlx::postgres::PgPoolOptions;
use std::{env, net::Ipv4Addr, os::unix::fs::DirBuilderExt, path::PathBuf};
use terran_server::{api, fleet::Fleet, preview, run_store, store};
use tokio::net::TcpListener;

fn port(key: &str, default: u16) -> Result<u16> {
    let port = env::var(key).map_or(Ok(default), |s| s.parse())?;
    ensure!(port > 0, "Choose a non-zero port for {key}");
    Ok(port)
}

#[tokio::main]
async fn main() -> Result<()> {
    let editor = port("TERRAN_PORT", 7420)?;
    let preview_port = port("TERRAN_PREVIEW_PORT", 7820)?;
    let main = TcpListener::bind((Ipv4Addr::LOCALHOST, editor))
        .await
        .context("Editor port in use")?;
    let browser = TcpListener::bind((Ipv4Addr::LOCALHOST, preview_port))
        .await
        .context("Preview port in use")?;
    let root = env::var_os("TERRAN_PROJECTS")
        .map(PathBuf::from)
        .context("Configure TERRAN_PROJECTS or use scripts/play")?;
    ensure!(
        root.is_absolute(),
        "Set TERRAN_PROJECTS to an absolute directory"
    );
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&root)?;
    let url = env::var("TERRAN_DATABASE_URL")
        .context("Use scripts/play or configure TERRAN_DATABASE_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(12)
        .connect(&url)
        .await
        .context("Cannot open the Terran Supremacy database")?;
    ensure!(
        sqlx::query_scalar::<_, i32>("SELECT current_setting('server_version_num')::integer")
            .fetch_one(&pool)
            .await?
            >= 180000,
        "PostgreSQL 18 or newer is required"
    );
    let mut owner = pool.acquire().await?;
    ensure!(
        sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_lock(7420, 2)")
            .fetch_one(&mut *owner)
            .await?,
        "This database already has a running Terran Supremacy service"
    );
    sqlx::migrate!().run(&pool).await?;
    store::seed(&pool, &station::examples::library()).await?;
    run_store::recover(&mut owner).await?;
    let fleet = Fleet::new(pool, root.clone(), preview_port);
    println!("Terran Supremacy   http://127.0.0.1:{editor}/");
    tokio::try_join!(
        axum::serve(main, api::router(fleet, editor)),
        axum::serve(browser, preview::router(root, preview_port))
    )?;
    Ok(())
}
