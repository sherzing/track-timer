use pipeline::model::ActivityType;
use pipeline::parse::{self, ParseError};
use pipeline::synth::{self, Scenario};

#[test]
fn fit_roundtrip_through_real_parser() {
    let sc = Scenario::mx(vec![3], 1);
    let tr = synth::truth(&sc);
    let s = synth::sample(&tr, 1.0, 2.0, 1);
    let bytes = synth::write_fit(&s, 1_765_000_000, 22, 0, 4242);
    let start = chrono::DateTime::from_timestamp(0, 0).unwrap();
    let r = parse::parse_any(&bytes, start).expect("parse");
    assert_eq!(r.activity, ActivityType::Motocross);
    assert_eq!(r.started_at.timestamp(), 1_765_000_000);
    assert_eq!(r.source_id.as_deref(), Some("fit:4242:1765000000"));
    assert!(r.points.len() > 300, "{}", r.points.len());
    let p = r.points[10];
    assert!((p.lat - s[10].1.lat).abs() < 1e-6 && (p.lon - s[10].1.lon).abs() < 1e-6);
    assert!((p.speed - s[10].2).abs() < 0.01);
}

#[test]
fn running_and_cycling_sports_map() {
    let s = synth::sample(&synth::truth(&Scenario::mx(vec![1], 2)), 1.0, 1.0, 2);
    let st = chrono::DateTime::from_timestamp(0, 0).unwrap();
    let run = parse::parse_any(&synth::write_fit(&s, 1_765_000_000, 1, 0, 1), st).unwrap();
    assert_eq!(run.activity, ActivityType::Running);
    let bike = parse::parse_any(&synth::write_fit(&s, 1_765_000_000, 2, 8, 1), st).unwrap();
    assert_eq!(bike.activity, ActivityType::Mtb); // sub_sport 8 = mountain
}

#[test]
fn corrupt_and_empty_files_are_readable_errors() {
    let st = chrono::DateTime::from_timestamp(0, 0).unwrap();
    assert_eq!(parse::parse_any(b"", st).unwrap_err(), ParseError::Empty);
    let s = synth::sample(&synth::truth(&Scenario::mx(vec![1], 3)), 1.0, 1.0, 3);
    let mut bytes = synth::write_fit(&s, 1_765_000_000, 22, 0, 1);
    let n = bytes.len();
    bytes.truncate(n / 2); // cut in half
    let e = parse::parse_any(&bytes, st).unwrap_err();
    assert!(matches!(e, ParseError::Corrupt("FIT", _)), "{e:?}");
    assert!(!e.to_string().is_empty());
    assert!(matches!(
        parse::parse_any(b"hello world", st),
        Err(ParseError::Unsupported(_))
    ));
    // FIT without positions
    let none = synth::write_fit(&[], 1_765_000_000, 22, 0, 1);
    assert_eq!(parse::parse_any(&none, st).unwrap_err(), ParseError::Empty);
}

#[test]
fn csv_roundtrip_25hz() {
    let s = synth::sample(&synth::truth(&Scenario::mx(vec![1], 4)), 25.0, 0.5, 4);
    let bytes = synth::write_csv(&s, 1_765_000_000);
    let r = parse::parse_any(&bytes, chrono::DateTime::from_timestamp(0, 0).unwrap()).unwrap();
    assert_eq!(r.points.len(), s.len());
    assert!((r.points[100].t - s[100].0).abs() < 0.002);
}

#[test]
fn sport_names_ending_in_mx_are_motocross() {
    use pipeline::model::ActivityType;
    use pipeline::parse::fit::activity_from;
    // Watch apps for motocross often record as sport "generic" and only say MX in the name.
    for name in ["TrackMX", "Some App MX II", "mx", "Moto-MX 2"] {
        assert_eq!(
            activity_from(Some("generic"), Some("generic"), Some(name)),
            ActivityType::Motocross,
            "{name}"
        );
    }
    for name in ["Mixed", "Max run", "Remix"] {
        assert_ne!(
            activity_from(Some("generic"), Some("generic"), Some(name)),
            ActivityType::Motocross,
            "{name}"
        );
    }
}
