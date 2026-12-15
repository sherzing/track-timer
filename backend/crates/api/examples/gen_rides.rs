//! Write synthetic demo rides (no real GPS data) into a folder: `cargo run --example gen_rides -- <dir>`.
use pipeline::synth::{self, Scenario};
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let start = 1_765_000_000i64;
    for i in 0..4u64 {
        let sc = Scenario::mx(vec![5, 4], 10 + i);
        let s = synth::sample(&synth::truth(&sc), 1.0, 2.5, sc.seed);
        std::fs::write(
            dir.join(format!("garmin-{i}.synthetic.fit")),
            synth::write_fit(&s, start + i as i64 * 86_400, 22, 0, 10 + i as u32),
        )
        .unwrap();
    }
    let sc = Scenario::mx(vec![6], 50);
    let s = synth::sample(&synth::truth(&sc), 25.0, 0.5, sc.seed);
    std::fs::write(
        dir.join("racebox-0.synthetic.csv"),
        synth::write_csv(&s, start + 3 * 86_400 + 3600),
    )
    .unwrap();
}
