//! Accuracy report on the private golden rides (spec 01 checks 1–3). Runs the pipeline in memory,
//! in file-name order, reusing tracks found by earlier rides like the app does.
//!
//! Folder format (tests/golden, private repo):
//!   <name>.fit | <name>.csv        the ride as exported
//!   <name>.laps.txt                reference lap times, one per line (`95.2`, `1:35.2`), `#` comments
use anyhow::Result;
use pipeline::analyze::{self, KnownTrack, TrackDecision};
use pipeline::geo::{Projection, Xy};
use pipeline::model::LatLon;
use pipeline::parse;
use std::fmt::Write as _;
use std::path::Path;

fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    match s.split_once(':') {
        Some((m, r)) => Some(m.trim().parse::<f64>().ok()? * 60.0 + r.trim().parse::<f64>().ok()?),
        None => s.parse().ok(),
    }
}

/// Best alignment of our complete laps to the reference laps (they may start at another lap).
fn align(ours: &[f64], refs: &[f64]) -> (isize, Vec<(f64, f64)>) {
    let mut best: (f64, isize, Vec<(f64, f64)>) = (f64::INFINITY, 0, vec![]);
    for off in -(refs.len() as isize)..=(ours.len() as isize) {
        let pairs: Vec<(f64, f64)> = ours
            .iter()
            .enumerate()
            .filter_map(|(i, &o)| {
                refs.get((i as isize - off) as usize)
                    .filter(|_| i as isize >= off)
                    .map(|&r| (o, r))
            })
            .collect();
        if pairs.len() < (ours.len().min(refs.len()) / 2).max(1) {
            continue;
        }
        let mae = pairs.iter().map(|(o, r)| (o - r).abs()).sum::<f64>() / pairs.len() as f64;
        if mae < best.0 {
            best = (mae, off, pairs);
        }
    }
    (best.1, best.2)
}

pub fn run(dir: &Path, out: &Path) -> Result<bool> {
    let mut files: Vec<_> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("fit" | "FIT" | "csv")
                )
            })
            .collect(),
        Err(_) => vec![],
    };
    files.sort();
    let mut rep = String::from(
        "# Golden ride report\n\n_Private: generated from tests/golden, never committed._\n\n",
    );
    if files.is_empty() {
        rep.push_str("No golden rides found: skipped.\n");
        std::fs::create_dir_all(out.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(out, rep)?;
        println!("golden: no rides in {}, skipped", dir.display());
        return Ok(true);
    }
    let mut known: Vec<KnownTrack> = vec![];
    let (mut count_ok, mut n_ref) = (0, 0);
    writeln!(
        rep,
        "| ride | source | track | laps ours/ref | max lap error | mean abs error | crossing offset from gate centre (max) | confidence |\n|---|---|---|---|---|---|---|---|"
    )?;
    let mut details = String::new();
    for f in &files {
        let name = f.file_stem().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(f)?;
        let parsed = match parse::parse_any(&bytes, chrono::Utc::now()) {
            Ok(p) => p,
            Err(e) => {
                writeln!(rep, "| {name} | – | parse error: {e} | | | | | |")?;
                continue;
            }
        };
        let p = analyze::process(&parsed.points, parsed.activity, &known);
        let a = &p.analysis;
        let track = match &p.track {
            TrackDecision::Existing { id, mean_m, p95_m } => {
                format!("reused #{id} (mean {mean_m:.1} m, p95 {p95_m:.1} m)")
            }
            TrackDecision::New => {
                let id = known.len() as i64 + 1;
                known.push(KnownTrack {
                    id,
                    gate: a.gate.unwrap(),
                    shape: a.shape.clone(),
                    length_m: a.length_m,
                    entry: None,
                    exit: None,
                    zone_confirmed: false,
                });
                format!("new #{id}")
            }
            TrackDecision::None => "no loop".into(),
        };
        let ours: Vec<f64> = a.complete_laps().map(|l| l.duration_s).collect();
        // crossing offset along the gate from its centre
        let mut max_off: f64 = 0.0;
        if let Some(g) = a.gate {
            let pr = Projection::new(g.a);
            let (ga, gb) = (pr.fwd(g.a), pr.fwd(g.b));
            let c = ga.add(gb).scale(0.5);
            let along = gb.sub(ga).norm();
            for l in a.complete_laps() {
                if let Some(pos) = analyze::position_at(&parsed.points, l.start_s) {
                    let x: Xy = pr.fwd(LatLon {
                        lat: pos.lat,
                        lon: pos.lon,
                    });
                    max_off = max_off.max(x.sub(c).dot(along).abs());
                }
            }
        }
        let ref_path = f.with_extension("laps.txt");
        let refs: Vec<f64> = std::fs::read_to_string(&ref_path)
            .map(|s| s.lines().filter_map(parse_time).collect())
            .unwrap_or_default();
        let (cnt, max_err, mae) = if refs.is_empty() {
            (
                format!("{}/–", ours.len()),
                "no reference".to_string(),
                String::new(),
            )
        } else {
            n_ref += 1;
            if ours.len() == refs.len() {
                count_ok += 1;
            }
            let (_, pairs) = align(&ours, &refs);
            let errs: Vec<f64> = pairs.iter().map(|(o, r)| (o - r).abs()).collect();
            let mx = errs.iter().cloned().fold(0.0, f64::max);
            let m = errs.iter().sum::<f64>() / errs.len().max(1) as f64;
            writeln!(
                details,
                "\n## {name}\n\n| our lap | ref lap | error |\n|---|---|---|"
            )?;
            for (o, r) in &pairs {
                writeln!(details, "| {o:.2} | {r:.2} | {:+.2} |", o - r)?;
            }
            (
                format!("{}/{}", ours.len(), refs.len()),
                format!("{mx:.2} s"),
                format!("{m:.2} s"),
            )
        };
        writeln!(
            rep,
            "| {name} | {:?} | {track} | {cnt} | {max_err} | {mae} | {max_off:.1} m | {:.2} |",
            parsed.source, a.confidence
        )?;
    }
    writeln!(
        rep,
        "\n**Lap count matches reference: {count_ok}/{n_ref}** (spec check 1 needs ≥ 9/10).\n"
    )?;
    writeln!(
        rep,
        "Note: the reference line was set by hand in another app or by stopwatch, so per-lap differences also include the different line position (a lap measured from another point on the track differs by how the rider's speed varied between those two points)."
    )?;
    rep.push_str(&details);
    std::fs::create_dir_all(out.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(out, rep)?;
    println!(
        "golden: {} rides, lap count ok {count_ok}/{n_ref}, report {}",
        files.len(),
        out.display()
    );
    Ok(n_ref == 0 || count_ok * 10 >= n_ref * 9)
}
