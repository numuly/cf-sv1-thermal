mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::{FanMode, TierIntent};
use sv::sysfs::{NO_TURBO, POWER_SUPPLY_ROOT, PROC_STAT, RAPL_ENERGY};

fn proc_text(g: u64) -> String {
    (0..4)
        .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
        .collect()
}
fn temp_mc(state: &std::rc::Rc<std::cell::RefCell<MockState>>, name: &str, mc: i32) {
    state.borrow_mut().files.insert(hw(name), format!("{mc}\n"));
}
const RAPL_BASE: u64 = 123_456_789_012;
fn set_load(state: &std::rc::Rc<std::cell::RefCell<MockState>>, sec: u64) {
    state.borrow_mut().files.insert(
        RAPL_ENERGY.into(),
        format!("{}\n", RAPL_BASE + sec * 10_000_000),
    );
}
fn marker_text(boottime: u64, speed: u8) -> String {
    format!("boottime={boottime}\nboot_id=boot\nspeed={speed}\n")
}
#[test]
fn pi_fan_daemon_acquires_releases_and_missing_skin_max() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-pi-daemon", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pi");
    {
        let s = state.borrow();
        let en = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
            .expect("pwm1_enable written");
        let pwm = s
            .writes
            .iter()
            .position(|(p, _)| p == &hw("pwm1"))
            .expect("pwm1 written");
        assert!(en < pwm, "pwm1_enable must precede pwm1");
    }
    let first = d.fan_duty();
    assert!(first > 0, "hot skin at start drives PI duty");
    assert!(
        state
            .borrow()
            .files
            .get(&hw("pwm1"))
            .unwrap()
            .trim()
            .parse::<u8>()
            .unwrap()
            == first
    );
    // Cool the skin; gate reaches Idle and cold-side bleed walks duty to 0 / release.
    temp_mc(&state, "temp1_input", 25000);
    temp_mc(&state, "temp2_input", 30000);
    temp_mc(&state, "temp3_input", 31000);
    temp_mc(&state, "temp4_input", 38000);
    for t in (5..=300).step_by(5) {
        d.tick_at(t).expect("cool tick");
        if d.fan_duty() == 0 {
            break;
        }
    }
    assert_eq!(d.fan_duty(), 0, "cold skin must bleed PI duty to release");
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("pwm1") && v == "0\n"),
        "release writes pwm1=0"
    );
    let _ = fs::remove_dir_all(&dir);

    // Missing skin after takeover -> duty_max (100) fail-safe in PI (startup missing skin is
    // held by the existing safety gate, covered in io_cli_daemon).
    let mut cfg2 = Config::default();
    cfg2.set_fan(FanMode::Pi).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-pi-missing-skin", &cfg2);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start missing skin");
    state2.borrow_mut().files.remove(&hw("temp2_input"));
    state2.borrow_mut().files.remove(&hw("temp3_input"));
    d2.tick_at(1).expect("missing skin tick");
    assert_eq!(d2.fan_duty(), 100);
    assert!(state2
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("pwm1") && v == "100\n"));
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn skin_trust_untrusted_fail_safe_cool_envelope_and_recovery() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-skin-trust", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    // Healthy samples through the 120 s settle window.
    for t in (5..=120).step_by(5) {
        d.tick_at(t).expect("healthy tick");
    }
    // Out-of-range cold skin: 2 C (<5) looks stuck-low. Debounce 3 ticks.
    temp_mc(&state, "temp2_input", 2000);
    temp_mc(&state, "temp3_input", 2000);
    d.tick_at(125).expect("bad1");
    assert_eq!(as_str(get(&state_json(&paths), "curve")), "quiet");
    d.tick_at(130).expect("bad2");
    assert_eq!(as_str(get(&state_json(&paths), "curve")), "quiet");
    d.tick_at(135).expect("bad3 untrusted");
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "curve")),
        "cool",
        "untrusted curve fails safe cool"
    );
    assert!(
        d.fan_duty() > 0,
        "die-envelope estimate drives PI instead of trusting cold 2 C skin"
    );
    assert!(state
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("pwm1") && v != "0\n"));
    // Recovery needs 300 s of all-pass with a healthy skin consistent with the die envelope.
    temp_mc(&state, "temp2_input", 33000);
    temp_mc(&state, "temp3_input", 32000);
    for t in (140..=460).step_by(5) {
        d.tick_at(t).expect("recovery ticks");
    }
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "curve")),
        "quiet",
        "trust recovered to quiet"
    );
    let _ = fs::remove_dir_all(&dir);

    // skin_trust=false uses raw skin (no fail-safe cool for out-of-range low skin).
    let mut cfg2 = Config {
        skin_trust: false,
        ..Config::default()
    };
    cfg2.set_fan(FanMode::Pi).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-skin-trust-off", &cfg2);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start off");
    for t in (5..=130).step_by(5) {
        d2.tick_at(t).expect("healthy");
    }
    temp_mc(&state2, "temp2_input", 2000);
    temp_mc(&state2, "temp3_input", 2000);
    // 5 %/tick rate limit: from 100 % to release takes 20 ticks.
    for t in (135..=260).step_by(5) {
        d2.tick_at(t).expect("bad");
        if d2.fan_duty() == 0 {
            break;
        }
    }
    assert_eq!(as_str(get(&state_json(&paths2), "curve")), "quiet");
    assert_eq!(
        d2.fan_duty(),
        0,
        "raw cold skin bleeds PI to release when trust disabled"
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn skin_trust_skill_and_missing_sensor_with_safety_gate() {
    // Invalid safety snapshot still holds FIRMWARE before any skin/PI control.
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-skin-safety", &cfg);
    state.borrow_mut().files.remove(&hw("panasonic_errors"));
    let d = Daemon::start(backend, paths.clone(), 0).expect("start hold");
    assert_eq!(d.phase(), Phase::Firmware);
    assert!(state.borrow().writes.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_daemon_staging_trip_suppression_and_off_failure() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-daemon", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start vendor cfg");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    set_load(&state, 1);
    d.tick_at(1).expect("busy1");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    set_load(&state, 2);
    d.tick_at(2).expect("busy2 stage");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    for t in 3..=7 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("staging tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    // Vendor on: no PL pair / manual PWM writes.
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(20));
    set_load(&state, 8);
    d.tick_at(8).expect("vendor on tick");
    let w = state.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")));
    // VR fallback trip leaves 0xFF with only heartbeat + off this tick.
    temp_mc(&state, "temp4_input", 56000);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(21));
    set_load(&state, 9);
    state.borrow_mut().clear_writes();
    d.tick_at(9).expect("trip");
    let w = state.borrow().writes.clone();
    assert!(w
        .iter()
        .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n"));
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")
        || p.as_str() == NO_TURBO));
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let _ = fs::remove_dir_all(&dir);

    // Off failure: pending non-fatal, no other controls, retried after 60 s.
    let cfg2 = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-vendor-off-fail", &cfg2);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start2");
    for (t, g) in [(1u64, 2u64), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)] {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(g));
        set_load(&state2, t);
        d2.tick_at(t).expect("to vendor");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    temp_mc(&state2, "temp4_input", 56000);
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(9));
    set_load(&state2, 8);
    state2.borrow_mut().clear_writes();
    d2.tick_at(8).expect("off fail tick");
    assert_eq!(d2.phase(), Phase::Managed);
    let w = state2.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_vendor_perf")));
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")
        || p.as_str() == NO_TURBO));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(10));
    set_load(&state2, 9);
    state2.borrow_mut().clear_writes();
    d2.tick_at(9).expect("off backoff tick");
    assert!(!state2
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_vendor_perf")));
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(11));
    set_load(&state2, 68);
    state2.borrow_mut().clear_writes();
    d2.tick_at(68).expect("off retry");
    assert!(state2
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n"));
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn vendor_daemon_startup_observed_on_leaves_before_controls_and_off_failure_pending() {
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-startup-on", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    let d = Daemon::start(backend, paths.clone(), 0).expect("start observed on");
    assert_eq!(d.phase(), Phase::Managed);
    let writes = state.borrow().writes.clone();
    let off = writes
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("off written first");
    assert!(
        !writes.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
            || p == &hw("panasonic_pl2_w")
            || p == &hw("pwm1")
            || p == &hw("pwm1_enable")
            || p.as_str() == NO_TURBO),
        "other controls suppressed on startup leave"
    );
    assert!(off > 0);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    let _ = fs::remove_dir_all(&dir);

    // Off failure at startup: pending non-fatal, no other controls until 60 s retry.
    let (dir2, paths2, backend2, state2) =
        daemon_fixture("p2-vendor-startup-fail", &Config::default());
    state2
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start pending off");
    assert_eq!(d2.phase(), Phase::Managed);
    let w = state2.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")
        || p.as_str() == NO_TURBO));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2.borrow_mut().clear_writes();
    d2.tick_at(30).expect("backoff tick");
    assert!(!state2
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_vendor_perf")));
    state2.borrow_mut().clear_writes();
    d2.tick_at(60).expect("retry off");
    assert!(state2
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n"));
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn manual_marker_drives_fan_in_auto_and_pi_and_restores() {
    // Auto mode: active marker writes pwm1_enable=1 then pwm1=N and is not overwritten.
    let (dir, paths, backend, state) = daemon_fixture("p2-manual-auto", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 55));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual auto");
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:55");
    {
        let s = state.borrow();
        let en = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
            .expect("enable written");
        let pwm = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1") && v == "55\n")
            .expect("pwm written");
        assert!(en < pwm, "pwm1_enable must precede pwm1");
    }
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    d.tick_at(1).expect("manual tick");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "manual duty stays without rewrite"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    // Marker removal restores automatic policy (auto curve releases manual fan).
    state.borrow_mut().files.remove(&paths.manual_fan_file);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    state.borrow_mut().clear_writes();
    d.tick_at(2).expect("restore auto");
    assert_eq!(
        as_str(get(&state_json(&paths), "fan")),
        "auto:cool",
        "marker removal restores curve policy"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "0\n");
    let _ = fs::remove_dir_all(&dir);

    // PI mode: manual wins and PI does not overwrite it.
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-manual-pi", &cfg);
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), marker_text(0, 55));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start manual pi");
    assert_eq!(as_str(get(&state_json(&paths2), "fan")), "manual:55");
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    state2.borrow_mut().clear_writes();
    for t in [1u64, 2] {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(t));
        d2.tick_at(t).expect("manual pi tick");
    }
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "PI must not write while manual marker owns the fan"
    );
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    state2.borrow_mut().files.remove(&paths2.manual_fan_file);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    d2.tick_at(3).expect("restore pi");
    assert_ne!(
        state2.borrow().files.get(&hw("pwm1")).unwrap(),
        "55\n",
        "PI resumes after marker removal"
    );
    let _ = fs::remove_dir_all(&dir2);

    // Clock/boot_id semantics: marker BOOTTIME/boot_id come from /proc, not daemon elapsed.
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-manual-clock", &Config::default());
    {
        let mut s = state3.borrow_mut();
        s.files.insert("/proc/uptime".into(), "500.0 0.0\n".into());
        s.files.insert(
            "/proc/sys/kernel/random/boot_id".into(),
            "boot-now\n".into(),
        );
        s.files.insert(
            paths3.manual_fan_file.clone(),
            "boottime=495\nboot_id=boot-now\nspeed=55\n".into(),
        );
    }
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("start manual clock");
    assert_eq!(as_str(get(&state_json(&paths3), "fan")), "manual:55");
    assert_eq!(state3.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    state3.borrow_mut().clear_writes();
    state3.borrow_mut().files.insert(
        paths3.manual_fan_file.clone(),
        "boottime=495\nboot_id=old-boot\nspeed=55\n".into(),
    );
    d3.tick_at(1).expect("old boot_id tick");
    assert_ne!(as_str(get(&state_json(&paths3), "fan")), "manual:55");
    assert!(!state3
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("pwm1") && v == "55\n"));
    assert_ne!(state3.borrow().files.get(&hw("pwm1")).unwrap().trim(), "55");
    state3.borrow_mut().clear_writes();
    state3.borrow_mut().files.insert(
        paths3.manual_fan_file.clone(),
        "boottime=600\nboot_id=boot-now\nspeed=55\n".into(),
    );
    d3.tick_at(2).expect("future boottime tick");
    assert_ne!(as_str(get(&state_json(&paths3), "fan")), "manual:55");
    assert!(!state3
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("pwm1") && v == "55\n"));
    let _ = fs::remove_dir_all(&dir3);
}

#[test]
fn manual_marker_blocks_vendor_staging() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-manual-vendor-block", &cfg);
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 40));
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual block");
    for t in 1..=5u64 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("busy tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let w = state.borrow().writes.clone();
    assert!(
        !w.iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"),
        "manual marker must block staging/vendor on"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "40\n");
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:40");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_leave_manual_order_and_off_failure_retry() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-leave-manual", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start leave manual");
    for (t, g) in [(1u64, 2u64), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)] {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(g));
        set_load(&state, t);
        d.tick_at(t).expect("to vendor");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 60));
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(9));
    set_load(&state, 8);
    state.borrow_mut().clear_writes();
    d.tick_at(8).expect("vendor leave manual");
    let w = state.borrow().writes.clone();
    let off = w
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("off written");
    let en = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
        .expect("enable written");
    let pwm = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1") && v == "60\n")
        .expect("pwm written");
    assert!(off < en && en < pwm, "strict off -> enable -> pwm order");
    assert!(
        !w.iter()
            .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w")),
        "leave manual tick suppresses PL writes"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "60\n");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:60");
    let _ = fs::remove_dir_all(&dir);

    // Off failure: keep on, no manual writes, 60 s retry then off+manual.
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-vendor-leave-manual-fail", &cfg);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start leave fail");
    for (t, g) in [(1u64, 2u64), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)] {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(g));
        set_load(&state2, t);
        d2.tick_at(t).expect("to vendor2");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), marker_text(0, 60));
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(9));
    set_load(&state2, 8);
    state2.borrow_mut().clear_writes();
    d2.tick_at(8).expect("off fail leave manual");
    assert_eq!(d2.phase(), Phase::Managed);
    let w = state2.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_vendor_perf")
        || p == &hw("pwm1_enable")
        || p == &hw("pwm1")));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(10));
    set_load(&state2, 30);
    state2.borrow_mut().clear_writes();
    d2.tick_at(30).expect("off backoff leave manual");
    assert!(!state2
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_vendor_perf")
            || p == &hw("pwm1_enable")
            || p == &hw("pwm1")));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(11));
    set_load(&state2, 68);
    state2.borrow_mut().clear_writes();
    d2.tick_at(68).expect("off retry leave manual");
    let w = state2.borrow().writes.clone();
    let off = w
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("retry off written");
    let en = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
        .expect("retry enable written");
    let pwm = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1") && v == "60\n")
        .expect("retry pwm written");
    assert!(off < en && en < pwm);
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "60\n");
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert_eq!(as_str(get(&state_json(&paths2), "fan")), "manual:60");
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn vendor_staging_requires_actual_duty_and_idle_never_prespin() {
    // PI write refused: actual duty stays <90 so ready never grows and 0xFF is never entered.
    let mut cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-pi-refuse", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pi refuse");
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("pwm1"), usize::MAX);
    for t in 1..=10u64 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("pi refuse tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(50));
    set_load(&state, 50);
    d.tick_at(50).expect("staging wait");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(100));
    set_load(&state, 92);
    d.tick_at(92).expect("staging timeout");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"),
        "refused fan write must never enter vendor 0xFF"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    let _ = fs::remove_dir_all(&dir);

    // Idle (power < load): no staging pre-spin to 100 and no vendor entry.
    let cfg2 = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-vendor-idle", &cfg2);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start idle vendor");
    for t in 1..=7u64 {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        d2.tick_at(t).expect("idle staging tick");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    let w = state2.borrow().writes.clone();
    assert!(
        !w.iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "idle staging must not force pwm 100"
    );
    assert!(
        !w.iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"),
        "idle staging must not enter vendor"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(10));
    d2.tick_at(92).expect("idle staging timeout");
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert!(!state2
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn bootstrap_45_180_resume_short_suspend_and_drift_reassert() {
    let (dir, paths, backend, state) = daemon_fixture("p2-reassert-daemon", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();
    // Intermediate ticks keep the gap below gap_reset (30 s) so no resume fires.
    for t in [15u64, 30] {
        d.tick_at(t).expect("pre-bootstrap tick");
    }
    state.borrow_mut().clear_writes();
    d.tick_at(44).expect("44");
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")
            || p == &hw("panasonic_pl1_w")
            || p.as_str() == NO_TURBO));
    state.borrow_mut().clear_writes();
    d.tick_at(45).expect("45");
    let w = state.borrow().writes.clone();
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    assert!(w.iter().any(|(p, _)| p.as_str() == NO_TURBO));
    state.borrow_mut().clear_writes();
    d.tick_at(46).expect("46");
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")
            || p == &hw("panasonic_pl1_w")
            || p.as_str() == NO_TURBO));
    for t in [60u64, 90, 120, 150, 170] {
        d.tick_at(t).expect("tick");
    }
    state.borrow_mut().clear_writes();
    d.tick_at(180).expect("180");
    let w = state.borrow().writes.clone();
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    state.borrow_mut().clear_writes();
    d.tick_at(181).expect("181");
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")));
    let _ = fs::remove_dir_all(&dir);

    // Short 22 s BOOTTIME/MONOTONIC suspend forces re-assert below gap_reset=30.
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-resume-daemon", &Config::default());
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start resume");
    d2.tick_clock_at(1, 1, Some(1)).expect("normal clock tick");
    state2.borrow_mut().clear_writes();
    d2.tick_clock_at(2, 23, Some(1)).expect("22s suspend tick");
    let w = state2.borrow().writes.clone();
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    assert!(w.iter().any(|(p, _)| p.as_str() == NO_TURBO));
    // Ordinary equal-clock slow tick does not force.
    state2.borrow_mut().clear_writes();
    d2.tick_clock_at(3, 28, Some(6)).expect("slow tick");
    assert!(!state2
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")));
    let _ = fs::remove_dir_all(&dir2);

    // Drift on curve, PL pair and no_turbo -> immediate reassert and drift count.
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-drift-daemon", &Config::default());
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("start drift");
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_curve"), "quiet\n".into());
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "5\n".into());
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl2_w"), "5\n".into());
    state3
        .borrow_mut()
        .files
        .insert(NO_TURBO.into(), "1\n".into());
    state3.borrow_mut().clear_writes();
    d3.tick_at(1).expect("drift tick");
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_curve")).unwrap(),
        "cool\n"
    );
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "17\n"
    );
    assert_eq!(state3.borrow().files.get(NO_TURBO).unwrap(), "0\n");
    assert!(d3.drift_count() >= 3, "drift={}", d3.drift_count());
    let _ = fs::remove_dir_all(&dir3);
}

#[test]
fn intent_files_merge_into_daemon_and_ac_edge_writes_defaults() {
    let (dir, paths, backend, state) = daemon_fixture("p2-intent-daemon", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "performance\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "off\n".into());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start intent");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "effective_tier")), "performance");
    assert_eq!(as_i64(get(&st, "pl1_w")), 17);
    assert_eq!(as_i64(get(&st, "pl2_w")), 20);
    assert_eq!(
        state.borrow().files.get(NO_TURBO).unwrap(),
        "1\n",
        "turbo off from intent file"
    );
    // Invalid tier file -> conservative Manual(Balanced), effective balanced.
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "bogus\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "auto\n".into());
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    d.tick_at(1).expect("invalid tier tick");
    assert_eq!(
        as_str(get(&state_json(&paths), "effective_tier")),
        "balanced"
    );
    assert_eq!(state.borrow().files.get(NO_TURBO).unwrap(), "0\n");
    // System mode forces balanced regardless of manual performance tier.
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "performance\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    d.tick_at(2).expect("system tick");
    assert_eq!(
        as_str(get(&state_json(&paths), "effective_tier")),
        "balanced"
    );
    // Invalid mode file -> System safe.
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "bogus\n".into());
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    d.tick_at(3).expect("invalid mode tick");
    assert_eq!(
        as_str(get(&state_json(&paths), "effective_tier")),
        "balanced"
    );
    let _ = fs::remove_dir_all(&dir);

    // AC edge writes /var/lib/sv/{tier,turbo} only on a real edge in sv+manual.
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-ac-edge", &cfg);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start ac");
    assert!(
        !state2.borrow().files.contains_key(&paths2.tier_file),
        "first read no write"
    );
    state2
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "0\n".into());
    d2.tick_at(1).expect("unplug");
    assert_eq!(
        state2.borrow().files.get(&paths2.tier_file).unwrap(),
        "power-saver\n"
    );
    assert_eq!(
        state2.borrow().files.get(&paths2.turbo_file).unwrap(),
        "off\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "1\n".into());
    d2.tick_at(2).expect("plug");
    assert_eq!(
        state2.borrow().files.get(&paths2.tier_file).unwrap(),
        "balanced\n"
    );
    assert_eq!(
        state2.borrow().files.get(&paths2.turbo_file).unwrap(),
        "on\n"
    );
    let _ = fs::remove_dir_all(&dir2);

    // Failed AC edge write is non-fatal, stays pending and retries with warning bound.
    let cfg3 = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        ..Config::default()
    };
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-ac-edge-fail", &cfg3);
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("start ac fail");
    state3
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "0\n".into());
    state3
        .borrow_mut()
        .fail_writes
        .insert(paths3.turbo_file.clone(), 1);
    d3.tick_at(1).expect("failed edge tick");
    assert_eq!(d3.phase(), Phase::Managed);
    assert_eq!(state3.borrow().files.get(&paths3.turbo_file), None);
    d3.tick_at(2).expect("retry edge tick");
    assert_eq!(d3.phase(), Phase::Managed);
    assert_eq!(
        state3.borrow().files.get(&paths3.turbo_file),
        Some(&"off\n".to_string())
    );
    assert!(
        !state_json(&paths3).to_string().contains("last_error"),
        "successful retry clears the AC edge warning"
    );
    let _ = fs::remove_dir_all(&dir3);
}
