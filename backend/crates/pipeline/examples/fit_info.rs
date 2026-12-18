//! Print what a FIT file holds: sport fields, record count, sample spacing, lap messages.
//! Usage: cargo run --example fit_info -- <file.fit>...
use fitparser::profile::MesgNum;

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("read");
        let recs = fitparser::from_bytes(&bytes).expect("parse");
        let mut kinds = std::collections::BTreeMap::new();
        for r in &recs {
            *kinds.entry(format!("{:?}", r.kind())).or_insert(0) += 1;
            if matches!(r.kind(), MesgNum::Sport | MesgNum::Session) {
                let f: Vec<String> = r
                    .fields()
                    .iter()
                    .filter(|f| {
                        ["sport", "sub_sport", "name", "num_laps", "total_timer_time"]
                            .contains(&f.name())
                    })
                    .map(|f| format!("{}={}", f.name(), f.value()))
                    .collect();
                println!("{:?}: {}", r.kind(), f.join(" "));
            }
            if r.kind() == MesgNum::Lap {
                let f: Vec<String> = r
                    .fields()
                    .iter()
                    .filter(|f| {
                        [
                            "total_timer_time",
                            "total_elapsed_time",
                            "lap_trigger",
                            "event",
                        ]
                        .contains(&f.name())
                    })
                    .map(|f| format!("{}={}", f.name(), f.value()))
                    .collect();
                println!("  lap: {}", f.join(" "));
            }
        }
        println!("{path}: {kinds:?}");
        match pipeline::parse::parse_any(&bytes, chrono::Utc::now()) {
            Ok(r) => {
                let n = r.points.len();
                let dur = if n > 1 {
                    r.points[n - 1].t - r.points[0].t
                } else {
                    0.0
                };
                println!(
                    "parsed: {n} points over {dur:.0}s ({:.2} Hz), activity {:?}",
                    n as f64 / dur.max(1.0),
                    r.activity
                );
            }
            Err(e) => println!("parse error: {e}"),
        }
    }
}
