use std::collections::BTreeMap;
use sv::backend::Backend;
use sv::sysfs::{RAPL_ENERGY, RAPL_MAX, RaplSampler};

#[derive(Default)]
struct MockBackend {
    files: BTreeMap<String, Result<String, String>>,
}
impl MockBackend {
    fn set(&mut self, path: &str, v: impl Into<String>) {
        self.files.insert(path.to_string(), Ok(v.into()));
    }
    fn set_err(&mut self, path: &str, e: impl Into<String>) {
        self.files.insert(path.to_string(), Err(e.into()));
    }
}
impl Backend for MockBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        self.files
            .get(path)
            .cloned()
            .unwrap_or_else(|| Err("No such file or directory".into()))
    }
    fn write(&mut self, _path: &str, _value: &str) -> Result<(), String> {
        Ok(())
    }
    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }
    fn list(&mut self, _dir: &str) -> Vec<String> {
        vec![]
    }
    fn remove(&mut self, _path: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn rapl_permission_denied_yields_no_power_and_error() {
    let mut b = MockBackend::default();
    b.set_err(RAPL_ENERGY, "Permission denied (os error 13)");
    b.set(RAPL_MAX, "262143328850\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(105), None);
    let mut t = sv::sysfs::Telemetry::default();
    r.fill_telemetry(&mut t);
    assert_eq!(t.rapl_read_error.as_deref(), Some("permission_denied"));
    assert_eq!(t.rapl_energy_uj, None);
}

#[test]
fn rapl_parse_error_yields_no_power() {
    let mut b = MockBackend::default();
    b.set(RAPL_ENERGY, "not-a-number\n");
    b.set(RAPL_MAX, "262143328850\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(105), None);
    let mut t = sv::sysfs::Telemetry::default();
    r.fill_telemetry(&mut t);
    assert_eq!(t.rapl_read_error.as_deref(), Some("parse_error"));
}

#[test]
fn rapl_wraparound_with_max_computes_power() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "1000000\n");
    b.set(RAPL_ENERGY, "900000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None); // establish anchor
    // wrap: 1000000 - 900000 + 100000 = 200000 uj over 5s = 0.04W
    b.set(RAPL_ENERGY, "100000\n");
    r.sample(&mut b, 105);
    let w = r.observe_avg(105).unwrap();
    assert!((w - 0.04).abs() < 0.0001, "wrap power={w}");
}

#[test]
fn rapl_wraparound_without_max_yields_no_power() {
    let mut b = MockBackend::default();
    b.set_err(RAPL_MAX, "No such file or directory");
    b.set(RAPL_ENERGY, "900000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None); // establish anchor
    b.set(RAPL_ENERGY, "100000\n");
    r.sample(&mut b, 105);
    assert_eq!(r.observe_avg(105), None); // wrap but no max => cannot compute
}

#[test]
fn rapl_recovers_after_permission_denied() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "100000000\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    // permission lost
    b.set_err(RAPL_ENERGY, "Permission denied (os error 13)");
    r.sample(&mut b, 105);
    assert_eq!(r.observe_avg(105), None);
    // recovered
    b.set(RAPL_ENERGY, "2000000\n");
    r.sample(&mut b, 110);
    let w = r.observe_avg(110);
    // First sample after recovery establishes anchor; avg over 5s from 2000000->2000000? depends.
    // observe_avg uses obs_anchor: anchor was set at t=105? no, observe_avg at 105 consumed anchor.
    // After recovery sample at 110 set last_energy_uj=2000000 and last_sample.
    // observe_avg(110) will set anchor to (2000000,110) and return None (no prev anchor).
    assert_eq!(w, None);
    b.set(RAPL_ENERGY, "7000000\n");
    r.sample(&mut b, 115);
    let w = r.observe_avg(115).unwrap();
    // 5_000_000 uj / 5s = 1.0W
    assert!((w - 1.0).abs() < 0.0001, "recovered power={w}");
}

#[test]
fn rapl_dt_zero_returns_no_power() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "100000000\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None); // anchor
    b.set(RAPL_ENERGY, "2000000\n");
    r.sample(&mut b, 100); // same timestamp: no-op for sample
    // observe_avg at same timestamp as anchor => dt 0
    assert_eq!(r.observe_avg(100), None);
}

#[test]
fn rapl_large_energy_jump_fails_closed() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "0\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None);
    // 500W over 5s = 2_500_000_000 uj is physically implausible for this platform.
    // Sampler must fail closed (unknown power) rather than feeding bad data to gate.
    b.set(RAPL_ENERGY, "2500000000\n");
    r.sample(&mut b, 105);
    assert_eq!(r.observe_avg(105), None);
    let mut t = sv::sysfs::Telemetry::default();
    r.fill_telemetry(&mut t);
    assert_eq!(t.rapl_read_error.as_deref(), Some("rapl_power_implausible"));
    // Recovery: next valid interval should work.
    b.set(RAPL_ENERGY, "2505000000\n"); // +5_000_000 uj over 5s = 1W
    r.sample(&mut b, 110);
    assert_eq!(r.observe_avg(110), None); // fresh baseline after invalid sample
    b.set(RAPL_ENERGY, "2510000000\n");
    r.sample(&mut b, 115);
    let w = r.observe_avg(115).unwrap();
    assert!((w - 1.0).abs() < 0.01, "recovered power={w}");
}

#[test]
fn rapl_read_failure_recovery_establishes_fresh_baseline() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None); // anchor
    b.set(RAPL_ENERGY, "6000000\n"); // 1W over 5s
    r.sample(&mut b, 105);
    let w = r.observe_avg(105).unwrap();
    assert!((w - 1.0).abs() < 0.01, "pre-failure power={w}");

    // Failure window: energy jumps a lot while unreadable.
    b.set_err(RAPL_ENERGY, "Permission denied (os error 13)");
    r.sample(&mut b, 110);
    assert_eq!(r.observe_avg(110), None);

    // Recovery: first successful sample must NOT compute power from pre-failure anchor.
    b.set(RAPL_ENERGY, "90000000\n"); // big jump during outage; must not become a 16.8W spike
    r.sample(&mut b, 115);
    assert_eq!(
        r.observe_avg(115),
        None,
        "first recovery sample must be baseline-only"
    );

    // Second successful sample computes only post-recovery interval.
    b.set(RAPL_ENERGY, "95000000\n"); // +5_000_000 uj over 5s = 1W
    r.sample(&mut b, 120);
    let w = r.observe_avg(120).unwrap();
    assert!(
        (w - 1.0).abs() < 0.01,
        "post-recovery power must use fresh window, got {w}"
    );
}

#[test]
fn rapl_max_zero_fails_closed() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "0\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(105), None);
    let mut t = sv::sysfs::Telemetry::default();
    r.fill_telemetry(&mut t);
    assert_eq!(t.rapl_read_error.as_deref(), Some("rapl_max_invalid"));
}

#[test]
fn rapl_energy_exceeds_max_fails_closed() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "1000000\n");
    b.set(RAPL_ENERGY, "2000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(105), None);
    let mut t = sv::sysfs::Telemetry::default();
    r.fill_telemetry(&mut t);
    assert_eq!(
        t.rapl_read_error.as_deref(),
        Some("rapl_energy_out_of_range")
    );
}

#[test]
fn rapl_wraparound_boundary_just_after_wrap() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "1000000\n");
    b.set(RAPL_ENERGY, "999999\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None);
    // wrap to 1: delta = (1000000-999999) + 1 = 2 uj over 1s = 0.000002W
    b.set(RAPL_ENERGY, "1\n");
    r.sample(&mut b, 101);
    let w = r.observe_avg(101).unwrap();
    assert!((w - 0.000002).abs() < 0.0000001, "wrap boundary power={w}");
}

#[test]
fn rapl_long_interval_computes_average() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "0\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 0);
    assert_eq!(r.observe_avg(0), None);
    // 36_000_000 uj over 3600s = 10W
    b.set(RAPL_ENERGY, "36000000000\n");
    r.sample(&mut b, 3600);
    let w = r.observe_avg(3600).unwrap();
    assert!((w - 10.0).abs() < 0.001, "long interval power={w}");
}
