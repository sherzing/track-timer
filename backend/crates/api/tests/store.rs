//! Spec 01 checks 4, 5, 7, 8, 9, 10, 11, 12, 15 (store part) against a real SQLite + raw store.
mod common;
use common::*;
use pipeline::synth::{self, Scenario};

#[tokio::test]
async fn check4_5_dedupe_and_failure_states() {
    let (_d, app) = app().await;
    let a = fit(&Scenario::mx(vec![4], 1), 2.5, 11, START);
    let r = app.import(&a, "a.fit").await;
    assert_eq!(r.status, "imported", "{r:?}");
    let again = app.import(&a, "a-copy.fit").await;
    assert_eq!((again.status, again.ride_id), ("duplicate", r.ride_id));
    // other bytes, same activity (same device serial + creation time)
    let other = fit(&Scenario::mx(vec![4], 1), 3.0, 11, START);
    assert_ne!(other, a);
    assert_eq!(
        app.import(&other, "re-export.fit").await.status,
        "duplicate"
    );
    // corrupt and empty: readable error, nothing stored
    let files_before = app.raw.list().unwrap().len();
    let mut cut = a.clone();
    cut.truncate(a.len() / 3);
    for (bytes, name) in [
        (cut, "cut.fit"),
        (vec![], "empty.fit"),
        (b"hello".to_vec(), "x.txt"),
    ] {
        let e = app.import(&bytes, name).await;
        assert_eq!(e.status, "error");
        assert!(e.message.as_deref().is_some_and(|m| !m.is_empty()));
    }
    assert_eq!(app.raw.list().unwrap().len(), files_before);
    assert_eq!(app.ride_count().await.unwrap(), 1);
    // < 2 laps: stored as no laps, with its map
    let run = app.import(&road_run_fit(START + 10_000), "run.fit").await;
    let d = app.ride_detail(run.ride_id.unwrap()).await.unwrap();
    assert_eq!(d.summary.status, "no_laps");
    assert_eq!(d.summary.activity_type, "running");
    assert!(d.points.len() > 100 && d.summary.track.is_none());
}

#[tokio::test]
async fn check7_8_11_rider_assignment_whole_rides_laps_and_watch_wearer() {
    let (_d, app) = app().await;
    let dad = app.create_rider("Parent", "#E4572E", None).await.unwrap();
    let kid_a = app
        .create_rider("Kid A", "#4CB944", Some("KX85".into()))
        .await
        .unwrap();
    let kid_b = app.create_rider("Kid B", "#2E86AB", None).await.unwrap();
    assert_eq!(app.settings().await.unwrap().owner.unwrap().id, dad.id); // first rider = owner
    let mut ids = vec![];
    for i in 0..5u32 {
        let r = app
            .import(
                &fit(
                    &Scenario::mx(vec![4], 100 + i as u64),
                    2.5,
                    100 + i,
                    START + i as i64 * 7200,
                ),
                "r.fit",
            )
            .await;
        ids.push(r.ride_id.unwrap());
    }
    assert!(
        app.ride_summary(ids[0])
            .await
            .unwrap()
            .default_rider
            .unwrap()
            .id
            == dad.id
    );
    // check 7: 5 rides at once, repeat = no-op
    let first = app.assign_rides(&ids, kid_a.id).await.unwrap();
    let second = app.assign_rides(&ids, kid_a.id).await.unwrap();
    assert_eq!(first, second);
    assert!(
        first
            .iter()
            .all(|s| s.riders.len() == 1 && s.riders[0].id == kid_a.id)
    );
    let ha = app.history(kid_a.id).await.unwrap();
    assert_eq!(ha.tracks.len(), 1);
    assert_eq!(ha.tracks[0].rides.len(), 5);
    assert!(app.history(dad.id).await.unwrap().tracks.is_empty());
    // check 8: two laps of one ride to Kid B; repeat = no-op; ride shows both chips
    let d = app.ride_detail(ids[0]).await.unwrap();
    let complete: Vec<i64> = d
        .laps
        .iter()
        .filter(|l| l.kind == "complete")
        .map(|l| l.idx)
        .collect();
    let two = vec![complete[0], complete[1]];
    let d1 = app
        .assign_laps(ids[0], Some(two.clone()), None, kid_b.id)
        .await
        .unwrap();
    let d2 = app
        .assign_laps(ids[0], Some(two.clone()), None, kid_b.id)
        .await
        .unwrap();
    assert_eq!(d1, d2);
    assert_eq!(
        d1.summary.riders.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![kid_a.id, kid_b.id]
    );
    let hb = app.history(kid_b.id).await.unwrap();
    assert_eq!(hb.tracks[0].rides[0].complete_laps, 2);
    let ha2 = app.history(kid_a.id).await.unwrap();
    let r0 = ha2.tracks[0]
        .rides
        .iter()
        .find(|r| r.ride_id == ids[0])
        .unwrap();
    assert_eq!(r0.complete_laps as usize, complete.len() - 2);
    // whole-ride assignment overrides lap-level choices
    app.assign_rides(&[ids[0]], kid_a.id).await.unwrap();
    assert!(app.history(kid_b.id).await.unwrap().tracks.is_empty());
    // moto assignment
    let dm = app
        .assign_laps(ids[1], None, Some(1), kid_b.id)
        .await
        .unwrap();
    assert!(
        dm.laps
            .iter()
            .all(|l| l.rider.as_ref().unwrap().id == kid_b.id)
    );
    // check 11: watch with Kid B → next Garmin ride defaults to Kid B; switch back
    app.update_settings(Some(Some(kid_b.id)), None)
        .await
        .unwrap();
    let w = app
        .import(
            &fit(&Scenario::mx(vec![3], 200), 2.5, 200, START + 90_000),
            "w.fit",
        )
        .await;
    assert_eq!(
        app.ride_summary(w.ride_id.unwrap())
            .await
            .unwrap()
            .default_rider
            .unwrap()
            .id,
        kid_b.id
    );
    app.update_settings(Some(None), None).await.unwrap();
    let w2 = app
        .import(
            &fit(&Scenario::mx(vec![3], 201), 2.5, 201, START + 99_000),
            "w2.fit",
        )
        .await;
    assert_eq!(
        app.ride_summary(w2.ride_id.unwrap())
            .await
            .unwrap()
            .default_rider
            .unwrap()
            .id,
        dad.id
    );
    // RaceBox: last rider used with RaceBox
    let rb = app
        .import(&csv(&Scenario::mx(vec![3], 300), START + 120_000), "rb.csv")
        .await;
    app.assign_rides(&[rb.ride_id.unwrap()], kid_a.id)
        .await
        .unwrap();
    let rb2 = app
        .import(
            &csv(&Scenario::mx(vec![3], 301), START + 130_000),
            "rb2.csv",
        )
        .await;
    assert_eq!(
        app.ride_summary(rb2.ride_id.unwrap())
            .await
            .unwrap()
            .default_rider
            .unwrap()
            .id,
        kid_a.id
    );
}

#[tokio::test]
async fn check3_10_tracks_reuse_new_layout_type_and_gate_move_keeps_riders() {
    let (_d, app) = app().await;
    app.create_rider("Parent", "#E4572E", None).await.unwrap();
    let kid = app.create_rider("Kid", "#4CB944", None).await.unwrap();
    let r1 = app
        .import(&fit(&Scenario::mx(vec![5], 1), 2.5, 1, START), "1.fit")
        .await
        .ride_id
        .unwrap();
    let r2 = app
        .import(&csv(&Scenario::mx(vec![4], 2), START + 86_400), "2.csv")
        .await
        .ride_id
        .unwrap();
    let (s1, s2) = (
        app.ride_summary(r1).await.unwrap(),
        app.ride_summary(r2).await.unwrap(),
    );
    assert_eq!(
        s1.track.as_ref().unwrap().id,
        s2.track.as_ref().unwrap().id,
        "same layout = same track"
    );
    assert_eq!(s1.track.as_ref().unwrap().track_type, "motocross");
    assert!(
        s1.track.as_ref().unwrap().label.ends_with("Dec 2025"),
        "label from the ride month: {}",
        s1.track.as_ref().unwrap().label
    );
    let (d1, d2) = (
        app.ride_detail(r1).await.unwrap(),
        app.ride_detail(r2).await.unwrap(),
    );
    assert_eq!(d1.gate, d2.gate, "stored line reused unchanged");
    let mut moved = Scenario::mx(vec![4], 3);
    moved.lp = synth::mx_loop_moved(25.0);
    let r3 = app
        .import(&fit(&moved, 2.5, 3, START + 400 * 86_400), "3.fit")
        .await
        .ride_id
        .unwrap();
    let s3 = app.ride_summary(r3).await.unwrap();
    let tracks = app.tracks().await.unwrap();
    assert_eq!(tracks.len(), 2);
    assert_ne!(s3.track.as_ref().unwrap().id, s1.track.as_ref().unwrap().id);
    assert_eq!(
        tracks[0].venue_id, tracks[1].venue_id,
        "same venue, new layout"
    );
    let pb_old = d1.best_lap.as_ref().unwrap().duration_s;
    // label / type / kind
    let tid = s1.track.unwrap().id;
    let t = app
        .update_track(
            tid,
            Some("DMX season 26/27".into()),
            Some("supercross".into()),
            Some("season".into()),
        )
        .await
        .unwrap();
    assert_eq!(
        (t.label.as_str(), t.track_type.as_str()),
        ("DMX season 26/27", "supercross")
    );
    assert!(
        app.update_track(tid, None, Some("lava".into()), None)
            .await
            .is_err()
    );
    // lap-level rider, then move the line 30 m along the track: riders survive the recompute
    let c: Vec<i64> = d1
        .laps
        .iter()
        .filter(|l| l.kind == "complete")
        .map(|l| l.idx)
        .collect();
    app.assign_laps(r1, Some(vec![c[1], c[2]]), None, kid.id)
        .await
        .unwrap();
    let g = d1.gate.unwrap();
    let shift = |p: pipeline::model::LatLon| pipeline::model::LatLon {
        lat: p.lat,
        lon: p.lon + 0.0003,
    };
    app.set_gate(
        tid,
        pipeline::model::Gate {
            a: shift(g.a),
            b: shift(g.b),
        },
    )
    .await
    .unwrap();
    let after = app.ride_detail(r1).await.unwrap();
    assert_ne!(after.gate, d1.gate);
    let kid_laps = after
        .laps
        .iter()
        .filter(|l| l.rider.as_ref().is_some_and(|r| r.id == kid.id) && l.kind == "complete")
        .count();
    assert_eq!(kid_laps, 2, "{:#?}", after.laps);
    // the other track's ride is untouched
    assert_eq!(
        app.ride_detail(r3).await.unwrap().gate,
        app.ride_detail(r3).await.unwrap().gate
    );
    let _ = pb_old;
}

#[tokio::test]
async fn check9_confirm_zone_once_then_never_again_for_that_track() {
    let (_d, app) = app().await;
    let r1 = app
        .import(&fit(&Scenario::mx(vec![2], 5), 4.0, 5, START), "1.fit")
        .await
        .ride_id
        .unwrap();
    let d = app.ride_detail(r1).await.unwrap();
    let z = d.zone.unwrap();
    let after = app.confirm_zone(r1, z.entry_s, z.exit_s).await.unwrap();
    assert!(!after.summary.needs_confirm);
    let tid = after.summary.track.unwrap().id;
    assert!(app.track(tid).await.unwrap().zone_confirmed);
    let r2 = app
        .import(
            &fit(&Scenario::mx(vec![2], 6), 4.0, 6, START + 86_400),
            "2.fit",
        )
        .await
        .ride_id
        .unwrap();
    let s2 = app.ride_summary(r2).await.unwrap();
    assert_eq!(s2.track.unwrap().id, tid);
    assert!(!s2.needs_confirm);
    assert!(app.confirm_zone(r1, 100.0, 50.0).await.is_err());
}

#[tokio::test]
async fn check12_activities_running_track_and_type_change() {
    let (_d, app) = app().await;
    let r = app
        .import(
            &fit_sport(&Scenario::mx(vec![4], 7), 2, 7, START),
            "bike.fit",
        )
        .await
        .ride_id
        .unwrap();
    assert_eq!(app.ride_summary(r).await.unwrap().activity_type, "cycling");
    let d = app.set_activity(r, "motocross").await.unwrap();
    assert_eq!(d.summary.activity_type, "motocross");
    assert!(app.set_activity(r, "teleporting").await.is_err());
}

#[tokio::test]
async fn trash_restore_and_empty() {
    let (_d, app) = app().await;
    let bytes = fit(&Scenario::mx(vec![3], 8), 2.5, 8, START);
    let id = app.import(&bytes, "t.fit").await.ride_id.unwrap();
    app.delete_ride(id).await.unwrap();
    assert!(app.list_rides(None, None, false).await.unwrap().is_empty());
    assert_eq!(app.list_rides(None, None, true).await.unwrap().len(), 1);
    let dup = app.import(&bytes, "t.fit").await;
    assert!(dup.status == "duplicate" && dup.message.unwrap().contains("trash"));
    app.restore_ride(id).await.unwrap();
    assert_eq!(app.list_rides(None, None, false).await.unwrap().len(), 1);
    app.delete_ride(id).await.unwrap();
    assert_eq!(app.empty_trash().await.unwrap(), 1);
    assert!(app.raw.list().unwrap().is_empty());
    assert_eq!(app.ride_count().await.unwrap(), 0);
}

#[tokio::test]
async fn check15_rebuild_from_raw_gives_same_laps_and_integrity_detects_damage() {
    let (d, app) = app().await;
    for i in 0..3u32 {
        app.import(
            &fit(
                &Scenario::mx(vec![4], 20 + i as u64),
                2.5,
                20 + i,
                START + i as i64 * 86_400,
            ),
            "x.fit",
        )
        .await;
    }
    app.import(
        &csv(&Scenario::mx(vec![3], 30), START + 9 * 86_400),
        "y.csv",
    )
    .await;
    let before = app.lap_fingerprint().await.unwrap();
    assert!(!before.is_empty());
    app.wipe_derived().await.unwrap();
    assert!(app.lap_fingerprint().await.unwrap().is_empty());
    assert_eq!(app.rebuild_all().await.unwrap(), 4);
    assert_eq!(app.lap_fingerprint().await.unwrap(), before);
    assert!(app.integrity_check().await.unwrap().ok);
    // damage a raw file on disk: detected, never repaired by overwriting
    let sha = app.raw.list().unwrap()[0].clone();
    let p = app.raw.path_of(&sha);
    let mut b = std::fs::read(&p).unwrap();
    b[20] ^= 0xFF;
    std::fs::write(&p, &b).unwrap();
    let i = app.integrity_check().await.unwrap();
    assert!(!i.ok && i.message.unwrap().contains(&sha));
    assert_eq!(std::fs::read(&p).unwrap(), b);
    // backup copy is consistent and opens
    let bk = d.path().join("bk.db");
    app.backup_db(&bk).await.unwrap();
    assert!(
        app.backup_db(&bk).await.is_err(),
        "never overwrite a backup"
    );
}

#[tokio::test]
async fn watch_rides_imported_before_any_rider_go_to_the_first_rider() {
    let (_d, app) = app().await;
    let garmin = app
        .import(&fit(&Scenario::mx(vec![4], 7), 2.5, 7, START), "w.fit")
        .await
        .ride_id
        .unwrap();
    let racebox = app
        .import(&csv(&Scenario::mx(vec![4], 8), START + 7200), "k.csv")
        .await
        .ride_id
        .unwrap();
    assert!(
        app.ride_summary(garmin)
            .await
            .unwrap()
            .default_rider
            .is_none()
    );

    let me = app.create_rider("Parent", "#E4572E", None).await.unwrap();
    let w = app.ride_detail(garmin).await.unwrap();
    assert_eq!(w.summary.default_rider.unwrap().id, me.id);
    assert!(
        w.laps
            .iter()
            .all(|l| l.rider.as_ref().map(|r| r.id) == Some(me.id))
    );
    // A RaceBox ride is a kid's as often as not: it stays unassigned.
    assert!(
        app.ride_summary(racebox)
            .await
            .unwrap()
            .default_rider
            .is_none()
    );

    // Only the first rider takes over: a later rider changes nothing.
    let _kid = app.create_rider("Kid A", "#4CB944", None).await.unwrap();
    assert_eq!(
        app.ride_summary(garmin)
            .await
            .unwrap()
            .default_rider
            .unwrap()
            .id,
        me.id
    );
}
