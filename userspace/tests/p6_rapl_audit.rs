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

fn telem(r: &RaplSampler) -> sv::sysfs::Telemetry {
    let mut t = sv::sysfs::Telemetry::default();
    r.fill_telemetry(&mut t);
    t
}

#[test]
fn rapl_read_error_clears_after_recovery() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    assert_eq!(r.observe_avg(100), None); // anchor
    b.set(RAPL_ENERGY, "6000000\n");
    r.sample(&mut b, 105);
    assert!((r.observe_avg(105).unwrap() - 1.0).abs() < 0.01);
    assert_eq!(telem(&r).rapl_read_error, None);

    // mid-run permission loss
    b.set_err(RAPL_ENERGY, "Permission denied (os error 13)");
    r.sample(&mut b, 110);
    let t = telem(&r);
    assert_eq!(t.rapl_read_error.as_deref(), Some("permission_denied"));
    assert_eq!(t.rapl_energy_uj, None);
    assert_eq!(r.observe_avg(110), None);

    // recovery: first good sample establishes baseline, error clears
    b.set(RAPL_ENERGY, "11000000\n");
    r.sample(&mut b, 115);
    let t = telem(&r);
    assert_eq!(t.rapl_read_error, None, "read_error must clear on recovery");
    assert_eq!(t.rapl_energy_uj, Some(11000000));
    assert_eq!(r.observe_avg(115), None, "baseline only after recovery");

    b.set(RAPL_ENERGY, "16000000\n");
    r.sample(&mut b, 120);
    let w = r.observe_avg(120).unwrap();
    assert!((w - 1.0).abs() < 0.01, "power after recovery={w}");
    assert_eq!(telem(&r).rapl_read_error, None);
}

#[test]
fn rapl_max_read_failure_is_reported_but_nonwrap_power_still_computable() {
    // Edge: energy readable, max unreadable. No wrap happens, so power is computable.
    // Telemetry must still expose the max read error (not silently "ok").
    let mut b = MockBackend::default();
    b.set_err(RAPL_MAX, "Permission denied (os error 13)");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    let t = telem(&r);
    assert_eq!(t.rapl_read_error.as_deref(), Some("permission_denied"));
    assert_eq!(t.rapl_energy_uj, Some(1000000));
    assert_eq!(r.observe_avg(100), None); // anchor
    b.set(RAPL_ENERGY, "6000000\n");
    r.sample(&mut b, 105);
    let w = r.observe_avg(105).unwrap();
    assert!((w - 1.0).abs() < 0.01, "non-wrap power={w}");
    // error remains visible because max is still unavailable (and we re-read max when uncached)
    assert_eq!(
        telem(&r).rapl_read_error.as_deref(),
        Some("permission_denied")
    );
}

#[test]
fn rapl_cached_max_not_replaced_by_zero_or_missing() {
    // Once a valid max is cached, later missing/zero max reads must not poison sampling.
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "1000000\n");
    b.set(RAPL_ENERGY, "900000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    r.observe_avg(100);
    // max becomes unreadable later; cached max should still allow wrap computation.
    b.set_err(RAPL_MAX, "No such file or directory");
    b.set(RAPL_ENERGY, "100000\n"); // wrap
    r.sample(&mut b, 105);
    let w = r.observe_avg(105).unwrap();
    assert!((w - 0.04).abs() < 0.0001, "wrap with cached max={w}");
    assert_eq!(telem(&r).rapl_max_uj, Some(1000000));
}

#[test]
fn rapl_backward_energy_small_with_large_real_max_fails_closed() {
    // Small backward jump (counter glitch) with a realistic max looks like a huge wrap.
    // Must fail closed, not produce a plausible fake power.
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "5000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    r.observe_avg(100);
    b.set(RAPL_ENERGY, "4999000\n"); // 1ms worth backward glitch
    r.sample(&mut b, 101);
    assert_eq!(r.observe_avg(101), None);
    let t = telem(&r);
    assert_eq!(t.rapl_read_error.as_deref(), Some("rapl_power_implausible"));
}

#[test]
fn rapl_huge_forward_jump_after_stale_window_fails_closed() {
    // Simulates long gap / counter jump: delta is implausible.
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    r.observe_avg(100);
    // 30 seconds worth of 100W appears as one 1s sample => 3000W, impossible.
    b.set(RAPL_ENERGY, "3001000000\n");
    r.sample(&mut b, 101);
    assert_eq!(r.observe_avg(101), None);
    assert_eq!(
        telem(&r).rapl_read_error.as_deref(),
        Some("rapl_power_implausible")
    );
}

#[test]
fn rapl_backward_timestamp_fails_closed() {
    let mut b = MockBackend::default();
    b.set(RAPL_MAX, "262143328850\n");
    b.set(RAPL_ENERGY, "1000000\n");
    let mut r = RaplSampler::default();
    r.sample(&mut b, 100);
    r.observe_avg(100);
    b.set(RAPL_ENERGY, "6000000\n");
    r.sample(&mut b, 105);
    assert!((r.observe_avg(105).unwrap() - 1.0).abs() < 0.01);

    // time goes backwards: must not compute a bogus delta
    b.set(RAPL_ENERGY, "7000000\n");
    r.sample(&mut b, 104);
    assert_eq!(r.observe_avg(104), None);
    assert_eq!(
        telem(&r).rapl_read_error.as_deref(),
        Some("rapl_time_non_monotonic")
    );

    // recovery after monotonic time resumes
    b.set(RAPL_ENERGY, "8000000\n");
    r.sample(&mut b, 110);
    assert_eq!(r.observe_avg(110), None); // fresh baseline
    b.set(RAPL_ENERGY, "13000000\n");
    r.sample(&mut b, 115);
    let w = r.observe_avg(115).unwrap();
    assert!((w - 1.0).abs() < 0.01, "recovered after backward time={w}");
    assert_eq!(telem(&r).rapl_read_error, None);
}
