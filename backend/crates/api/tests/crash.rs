//! Spec 01 check 15: kill the real binary mid-import / before migration, then verify nothing is
//! half-written and every raw file matches its checksum; restore a backup on a "fresh host".
mod common;
use common::*;
use pipeline::synth::Scenario;
use std::path::Path;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_track-timer");

fn run(data: &Path, args: &[&str], crash: Option<&str>) -> std::process::Output {
    let mut c = Command::new(BIN);
    c.args(args)
        .env("TT_DATA_DIR", data)
        .env("RUST_LOG", "warn");
    if let Some(p) = crash {
        c.env("TT_CRASH_AT", p);
    } else {
        c.env_remove("TT_CRASH_AT");
    }
    c.output().unwrap()
}

async fn rides(data: &Path) -> i64 {
    api::store::App::open(data)
        .await
        .unwrap()
        .ride_count()
        .await
        .unwrap()
}

#[tokio::test]
async fn killed_mid_import_leaves_no_half_ride_and_reimport_works() {
    for point in ["after_raw_write", "in_import_txn"] {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        let f = d.path().join("ride.fit");
        std::fs::write(&f, fit(&Scenario::mx(vec![3], 1), 2.5, 1, START)).unwrap();
        let out = run(&data, &["import", f.to_str().unwrap()], Some(point));
        assert!(
            !out.status.success(),
            "{point}: process should have been killed"
        );
        assert_eq!(rides(&data).await, 0, "{point}: no half ride");
        let chk = run(&data, &["check"], None);
        assert!(
            chk.status.success(),
            "{point}: {}",
            String::from_utf8_lossy(&chk.stdout)
        );
        let ok = run(&data, &["import", f.to_str().unwrap()], None);
        assert!(
            String::from_utf8_lossy(&ok.stdout).contains("imported"),
            "{point}: {}",
            String::from_utf8_lossy(&ok.stdout)
        );
        assert_eq!(rides(&data).await, 1);
        let chk = run(&data, &["check"], None);
        assert!(
            chk.status.success() && String::from_utf8_lossy(&chk.stdout).starts_with("ok"),
            "{}",
            String::from_utf8_lossy(&chk.stdout)
        );
    }
}

#[tokio::test]
async fn killed_before_first_migration_then_starts_cleanly() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    assert!(
        !run(&data, &["check"], Some("before_migrate"))
            .status
            .success()
    );
    assert!(run(&data, &["check"], None).status.success());
}

#[tokio::test]
async fn backup_restores_every_ride_on_a_fresh_host() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    for i in 0..3u32 {
        let f = d.path().join(format!("{i}.fit"));
        std::fs::write(
            &f,
            fit(
                &Scenario::mx(vec![3], 40 + i as u64),
                2.5,
                40 + i,
                START + i as i64 * 86_400,
            ),
        )
        .unwrap();
        assert!(
            run(&data, &["import", f.to_str().unwrap()], None)
                .status
                .success()
        );
    }
    let bk = d.path().join("backup-1");
    let out = run(&data, &["backup", bk.to_str().unwrap()], None);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !run(&data, &["backup", bk.to_str().unwrap()], None)
            .status
            .success(),
        "never overwrite"
    );
    // "fresh host": the backup folder becomes the data dir
    assert!(run(&bk, &["check"], None).status.success());
    assert_eq!(rides(&bk).await, 3);
    let orig = api::store::App::open(&data)
        .await
        .unwrap()
        .lap_fingerprint()
        .await
        .unwrap();
    let restored = api::store::App::open(&bk).await.unwrap();
    assert_eq!(restored.lap_fingerprint().await.unwrap(), orig);
    restored.wipe_derived().await.unwrap();
    restored.rebuild_all().await.unwrap();
    assert_eq!(restored.lap_fingerprint().await.unwrap(), orig);
}
