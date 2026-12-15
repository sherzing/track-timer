//! track-timer server + maintenance CLI.
use api::{golden, http, rawstore, store};

use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use store::App;

const USAGE: &str = "track-timer <command>
  serve                    run the web app + API (env: TT_DATA_DIR, TT_LISTEN, TT_WEB_DIR, TT_COOKIE_SECURE)
  import <file>...         import ride files
  rebuild                  recompute all derived data from the raw files
  check                    integrity check (database + raw file checksums); exit 1 on problems
  backup <dest-dir>        consistent DB copy + raw files copy into a new folder
  set-password             read a new family password from stdin
  golden <dir> <report.md> accuracy report on golden rides";

fn data_dir() -> PathBuf {
    std::env::var("TT_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data"))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") => serve().await,
        Some("import") => {
            let app = App::open(&data_dir()).await?;
            let mut failed = false;
            for f in &args[1..] {
                let bytes = std::fs::read(f).with_context(|| f.clone())?;
                let r = app.import(&bytes, f).await;
                failed |= r.status == "error";
                println!("{}: {} {}", f, r.status, r.message.unwrap_or_default());
            }
            if failed {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("rebuild") => {
            let app = App::open(&data_dir()).await?;
            println!("rebuilt {} rides", app.rebuild_all().await?);
            Ok(())
        }
        Some("check") => {
            let app = App::open(&data_dir()).await?;
            let i = app.integrity_check().await?;
            println!(
                "{} {}",
                if i.ok { "ok" } else { "PROBLEM" },
                i.message.unwrap_or_default()
            );
            if !i.ok {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("backup") => {
            let dest = PathBuf::from(args.get(1).context("backup <dest-dir>")?);
            if dest.exists() {
                bail!("{} exists; backups never overwrite", dest.display());
            }
            let app = App::open(&data_dir()).await?;
            std::fs::create_dir_all(dest.join("raw"))?;
            app.backup_db(&dest.join("track-timer.db")).await?;
            let mut n = 0;
            for sha in app.raw.list()? {
                let to = dest.join("raw").join(&sha[..2]);
                std::fs::create_dir_all(&to)?;
                std::fs::copy(app.raw.path_of(&sha), to.join(&sha))?;
                if rawstore::sha256_file(&to.join(&sha))? != sha {
                    bail!("backup copy of {sha} does not verify");
                }
                n += 1;
            }
            println!(
                "backup ok: database + {n} raw files verified in {}",
                dest.display()
            );
            Ok(())
        }
        Some("set-password") => {
            let mut pw = String::new();
            std::io::stdin().read_line(&mut pw)?;
            App::open(&data_dir())
                .await?
                .set_password(pw.trim())
                .await?;
            println!("password changed; all sessions logged out");
            Ok(())
        }
        Some("golden") => {
            let (dir, out) = (
                args.get(1).context("golden <dir> <report>")?,
                args.get(2).context("golden <dir> <report>")?,
            );
            if !golden::run(&PathBuf::from(dir), &PathBuf::from(out))? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

async fn serve() -> Result<()> {
    let dir = data_dir();
    let app = App::open(&dir).await?;
    if let Some(p) = app.ensure_password().await? {
        tracing::warn!("no password set: created one, see {}", p.display());
    }
    let i = app.integrity_check().await?;
    if !i.ok {
        tracing::error!(
            "integrity problem: {}",
            i.message.clone().unwrap_or_default()
        );
    }
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(24 * 3600)).await;
                match app.integrity_check().await {
                    Ok(i) if !i.ok => {
                        tracing::error!("integrity problem: {}", i.message.unwrap_or_default())
                    }
                    Err(e) => tracing::error!("integrity check failed: {e:#}"),
                    _ => {}
                }
            }
        });
    }
    let web = std::env::var("TT_WEB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("../app/build/web"));
    let web = web.join("index.html").exists().then_some(web);
    if web.is_none() {
        tracing::warn!("no web build found (TT_WEB_DIR); serving the API only");
    }
    let ctx = http::Ctx {
        app,
        cookie_secure: std::env::var("TT_COOKIE_SECURE").is_ok_and(|v| v == "true" || v == "1"),
    };
    let listen = std::env::var("TT_LISTEN").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    tracing::info!(
        "track-timer listening on {listen}, data in {}",
        dir.display()
    );
    axum::serve(listener, http::router(ctx, web)).await?;
    Ok(())
}
