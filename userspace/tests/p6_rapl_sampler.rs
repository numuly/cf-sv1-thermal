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
        self.files.get(path).cloned().unwrap_or_else(|| Err("No such file or directory".into()))
    }
    fn write(&mut self, _path: &str, _value: &str) -> Result<(), String> { Ok(()) }
    fn exists(&self, path: &str) -> bool { self.files.contains_key(path) }
    fn list(&mut self, _dir: &str) -> Vec<String> { vec![] }
    fn remove(&mut self, _path: &str) -> Result<(), String> { Ok(()) }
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
fn rapl_large_energy_jump_reports_large_power_no_clamp() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "0\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None);
    // 500W over 5s = 2_500_000_000 uj (possible on bad reading; sampler does not clamp)
    b.set(RAPL_ENERGY, "2500000000\n");
    r.sample(&mut b, 105);
    let w = r.observe_avg(105).unwrap();
    assert!((w - 500.0).abs() < 0.01, "power={w}");
}
