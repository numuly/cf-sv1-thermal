mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::epp::{
    cpu_index, desired_lever, discover_epp_nodes, epp_for, lever_check, write_epp_desired,
    AcEdgeState, CPU_ROOT, EPP_BALANCE, EPP_PERFORMANCE, EPP_POWER, EPP_REL,
};
use sv::intent::{ControlMode as EppControl, PolicySource};
use sv::model::{Tier, TierIntent, TurboMode};

#[test]
fn epp_for_table_system_sv_battery_manual_guard() {
    // System: no_turbo Off->1, On/Auto AC->0 battery->1; epp balance_performance.
    assert_eq!(
        epp_for(EppControl::System, Tier::Performance, true, TurboMode::Off),
        (1, EPP_BALANCE)
    );
    assert_eq!(
        epp_for(EppControl::System, Tier::Performance, true, TurboMode::On),
        (0, EPP_BALANCE)
    );
    assert_eq!(
        epp_for(EppControl::System, Tier::Performance, true, TurboMode::Auto),
        (0, EPP_BALANCE)
    );
    assert_eq!(
        epp_for(
            EppControl::System,
            Tier::Performance,
            false,
            TurboMode::Auto
        ),
        (1, EPP_BALANCE)
    );
    // Sv AC: per-tier epp, turbo on/off/auto.
    assert_eq!(
        epp_for(EppControl::Sv, Tier::Performance, true, TurboMode::Auto),
        (0, EPP_PERFORMANCE)
    );
    assert_eq!(
        epp_for(EppControl::Sv, Tier::Balanced, true, TurboMode::Auto),
        (0, EPP_BALANCE)
    );
    assert_eq!(
        epp_for(EppControl::Sv, Tier::PowerSaver, true, TurboMode::Auto),
        (1, EPP_POWER)
    );
    assert_eq!(
        epp_for(EppControl::Sv, Tier::Balanced, true, TurboMode::On),
        (0, EPP_BALANCE)
    );
    assert_eq!(
        epp_for(EppControl::Sv, Tier::Performance, true, TurboMode::Off),
        (1, EPP_PERFORMANCE)
    );
    // Sv battery/unknown: epp power; no_turbo only manual tier + turbo On -> 0.
    assert_eq!(
        epp_for(EppControl::Sv, Tier::Performance, false, TurboMode::Auto),
        (1, EPP_POWER)
    );
    assert_eq!(
        epp_for(EppControl::Sv, Tier::Performance, false, TurboMode::On),
        (1, EPP_POWER)
    );
    assert_eq!(
        sv::epp::epp_for_tier_choice(
            EppControl::Sv,
            Tier::Performance,
            false,
            TurboMode::On,
            true
        ),
        (0, EPP_POWER)
    );
}

#[test]
fn desired_lever_and_lever_check() {
    // Invalid control source -> conservative lever.
    assert_eq!(
        desired_lever(
            EppControl::Sv,
            PolicySource::Invalid,
            TierIntent::Fixed(Tier::Performance),
            Tier::Performance,
            true,
            TurboMode::On,
            PolicySource::File
        ),
        (1, EPP_BALANCE)
    );
    // Invalid turbo source forced Off even on AC.
    assert_eq!(
        desired_lever(
            EppControl::Sv,
            PolicySource::File,
            TierIntent::Fixed(Tier::Balanced),
            Tier::Balanced,
            true,
            TurboMode::On,
            PolicySource::Invalid
        ),
        (1, EPP_BALANCE)
    );
    // Auto tier under Sv uses auto turbo; manual tier + On on battery allows 0.
    assert_eq!(
        desired_lever(
            EppControl::Sv,
            PolicySource::File,
            TierIntent::Auto,
            Tier::Performance,
            true,
            TurboMode::Off,
            PolicySource::File
        ),
        (0, EPP_PERFORMANCE)
    );
    assert_eq!(
        desired_lever(
            EppControl::Sv,
            PolicySource::File,
            TierIntent::Fixed(Tier::Performance),
            Tier::Performance,
            false,
            TurboMode::On,
            PolicySource::File
        ),
        (0, EPP_POWER)
    );
    // lever_check: system checks no_turbo only; sv checks epp too.
    let nt = lever_check(EppControl::Sv, (1, EPP_BALANCE), Some(1), Some(EPP_BALANCE));
    assert_eq!(nt.dirty, None);
    assert_eq!(
        lever_check(EppControl::Sv, (1, EPP_BALANCE), Some(0), Some(EPP_BALANCE)).dirty,
        Some("no_turbo")
    );
    assert_eq!(
        lever_check(EppControl::Sv, (1, EPP_BALANCE), Some(1), Some(EPP_POWER)).dirty,
        Some("epp")
    );
    assert_eq!(
        lever_check(EppControl::Sv, (1, EPP_BALANCE), Some(1), None).dirty,
        Some("epp")
    );
    assert_eq!(
        lever_check(
            EppControl::System,
            (1, EPP_BALANCE),
            Some(1),
            Some(EPP_POWER)
        )
        .dirty,
        None,
        "system mode only checks no_turbo"
    );
    assert_eq!(
        desired_lever(
            EppControl::System,
            PolicySource::Missing,
            TierIntent::Auto,
            Tier::Balanced,
            true,
            TurboMode::Auto,
            PolicySource::Missing
        )
        .1,
        EPP_BALANCE
    );
}

#[test]
fn ac_edge_defaults_state_machine() {
    let mut st = AcEdgeState::new();
    // First read never triggers.
    assert_eq!(
        st.step(0, Some(false), EppControl::Sv, Some("power-saver")),
        None
    );
    // Same state no trigger.
    assert_eq!(
        st.step(5, Some(false), EppControl::Sv, Some("power-saver")),
        None
    );
    // Real edge: AC online -> unplug (battery true): power-saver/off.
    let e = st
        .step(20, Some(true), EppControl::Sv, Some("performance"))
        .expect("unplug edge");
    assert_eq!((e.tier, e.turbo), ("power-saver", "off"));
    assert!(st.pending());
    // Repeat tick returns same pending until failure/success; failure arms 60 s backoff.
    assert_eq!(
        st.step(25, Some(true), EppControl::Sv, Some("performance"))
            .map(|e| (e.tier, e.turbo)),
        Some(("power-saver", "off"))
    );
    assert!(st.note_result(false, 25).is_some());
    assert!(st.pending());
    assert_eq!(
        st.step(25, Some(true), EppControl::Sv, Some("performance")),
        None,
        "immediate retry is suppressed"
    );
    assert_eq!(
        st.step(84, Some(true), EppControl::Sv, Some("performance")),
        None,
        "59 s after failure still backed off"
    );
    assert_eq!(
        st.step(85, Some(true), EppControl::Sv, Some("performance"))
            .map(|e| (e.tier, e.turbo)),
        Some(("power-saver", "off")),
        "60 s after failure retries pending write"
    );
    // Warning limited to 60 s from first failure.
    assert!(st.note_result(false, 30).is_none());
    assert!(st.note_result(false, 84).is_none());
    assert!(st.note_result(false, 85).is_some());
    // Latest failure at 85 re-arms the 60 s retry window.
    assert_eq!(
        st.step(144, Some(true), EppControl::Sv, Some("performance")),
        None
    );
    assert_eq!(
        st.step(145, Some(true), EppControl::Sv, Some("performance"))
            .map(|e| (e.tier, e.turbo)),
        Some(("power-saver", "off"))
    );
    // Success consumes once.
    assert!(st.note_result(true, 145).is_none());
    assert!(!st.pending());
    assert_eq!(
        st.step(150, Some(true), EppControl::Sv, Some("performance")),
        None
    );
    // Plug back: balanced/on.
    let e = st
        .step(155, Some(false), EppControl::Sv, Some("performance"))
        .expect("plug edge");
    assert_eq!((e.tier, e.turbo), ("balanced", "on"));
    // Fail this edge, then a new edge resets backoff and is immediately writable.
    assert!(st.note_result(false, 156).is_some());
    assert_eq!(
        st.step(160, Some(false), EppControl::Sv, Some("performance")),
        None
    );
    let e = st
        .step(161, Some(true), EppControl::Sv, Some("performance"))
        .expect("new edge resets backoff");
    assert_eq!((e.tier, e.turbo), ("power-saver", "off"));
    // New edge first failure warns again and re-arms backoff.
    assert!(st.note_result(false, 161).is_some());
    assert_eq!(
        st.step(162, Some(true), EppControl::Sv, Some("performance")),
        None
    );
    // Changing manual tier drops pending and clears retry/warning state.
    assert_eq!(
        st.step(163, Some(true), EppControl::Sv, Some("balanced")),
        None
    );
    assert!(!st.pending());
    let e = st
        .step(164, Some(false), EppControl::Sv, Some("balanced"))
        .expect("edge after drop");
    assert_eq!((e.tier, e.turbo), ("balanced", "on"));
    // Auto tier / system never triggers.
    let mut auto = AcEdgeState::new();
    auto.step(0, Some(false), EppControl::Sv, None);
    assert_eq!(auto.step(1, Some(true), EppControl::Sv, None), None);
    let mut sys = AcEdgeState::new();
    sys.step(0, Some(false), EppControl::System, Some("performance"));
    assert_eq!(
        sys.step(1, Some(true), EppControl::System, Some("performance")),
        None
    );
    // None never triggers and resets previous; first known after None no trigger.
    let mut none_first = AcEdgeState::new();
    none_first.step(0, Some(false), EppControl::Sv, Some("performance"));
    assert_eq!(
        none_first.step(5, None, EppControl::Sv, Some("performance")),
        None
    );
    assert_eq!(
        none_first
            .step(10, Some(true), EppControl::Sv, Some("performance"))
            .map(|e| e.tier),
        None
    );
    assert_eq!(
        none_first
            .step(15, Some(true), EppControl::Sv, Some("performance"))
            .map(|e| e.tier),
        None
    );
}

fn epp_writes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) -> Vec<(String, String)> {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p.ends_with("energy_performance_preference"))
        .cloned()
        .collect()
}
fn add_cpu_nodes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.dirs.insert(
        CPU_ROOT.into(),
        vec![
            "cpu0".into(),
            "cpu1".into(),
            "cpu10".into(),
            "cpufreq".into(),
            "cpuidle".into(),
        ],
    );
    for name in ["cpu0", "cpu1", "cpu10"] {
        let dir = format!("{CPU_ROOT}/{name}/cpufreq");
        s.files.insert(
            format!("{dir}/energy_performance_preference"),
            if name == "cpu1" {
                "balance_performance\n".into()
            } else {
                "power\n".into()
            },
        );
    }
    s.files
        .insert(format!("{CPU_ROOT}/cpufreq/{EPP_REL}"), "power\n".into());
    s.files
        .insert(format!("{CPU_ROOT}/cpuidle/{EPP_REL}"), "power\n".into());
}

#[test]
fn epp_path_discovery_cpu_digits_only_and_diff_only_writes() {
    assert_eq!(cpu_index("cpu0"), Some("0"));
    assert_eq!(cpu_index("cpu10"), Some("10"));
    assert_eq!(cpu_index("cpufreq"), None);
    assert_eq!(cpu_index("cpuidle"), None);
    assert_eq!(cpu_index("cpu"), None);
    assert_eq!(cpu_index("cpu0x"), None);
    let (mut b, state) = mock_base();
    add_cpu_nodes(&state);
    let nodes = discover_epp_nodes(&mut b, CPU_ROOT);
    let names: Vec<String> = nodes.iter().map(|(n, _)| n.clone()).collect();
    assert_eq!(names, vec!["cpu0", "cpu1", "cpu10"]);
    state.borrow_mut().clear_writes();
    let written = write_epp_desired(&mut b, CPU_ROOT, EPP_BALANCE).expect("write");
    assert_eq!(written, 2, "cpu1 already matches -> zero write");
    let writes = state.borrow().writes.clone();
    assert_eq!(
        writes.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
        vec![
            format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"),
            format!("{CPU_ROOT}/cpu10/cpufreq/energy_performance_preference"),
        ]
    );
    assert!(writes.iter().all(|(_, v)| v == "balance_performance\n"));
    state.borrow_mut().clear_writes();
    let written = write_epp_desired(&mut b, CPU_ROOT, EPP_BALANCE).expect("same");
    assert_eq!(written, 0);
    assert!(state.borrow().writes.is_empty());
    let (mut b2, state2) = mock_base();
    assert_eq!(discover_epp_nodes(&mut b2, CPU_ROOT), vec![]);
    assert_eq!(
        write_epp_desired(&mut b2, CPU_ROOT, EPP_POWER).expect("none"),
        0
    );
    assert!(state2.borrow().writes.is_empty());
    assert!(write_epp_desired(&mut b2, CPU_ROOT, "bogus").is_err());
}

#[test]
fn daemon_writes_epp_nodes_and_failure_failsafe() {
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-daemon", &Config::default());
    add_cpu_nodes(&state);
    state.borrow_mut().clear_writes();
    let _d = Daemon::start(backend, paths.clone(), 0).expect("start epp");
    let writes = state.borrow().writes.clone();
    let epp_writes: Vec<_> = writes
        .iter()
        .filter(|(p, _)| p.contains("energy_performance_preference"))
        .collect();
    assert_eq!(
        epp_writes.len(),
        2,
        "cpu1 matched balance_performance; cpu0/cpu10 written"
    );
    assert!(epp_writes.iter().all(|(_, v)| v == "balance_performance\n"));
    assert!(!writes
        .iter()
        .any(|(p, _)| p.contains("cpufreq/") && p.starts_with(&format!("{CPU_ROOT}/cpufreq"))));
    assert!(!writes.iter().any(|(p, _)| p.contains("cpuidle")));
    let _ = fs::remove_dir_all(&dir);

    // Battery -> epp power.
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-epp-batt", &Config::default());
    add_cpu_nodes(&state2);
    state2.borrow_mut().files.insert(
        format!("{}/AC/online", sv::sysfs::POWER_SUPPLY_ROOT),
        "0\n".into(),
    );
    state2.borrow_mut().clear_writes();
    let _d2 = Daemon::start(backend2, paths2.clone(), 0).expect("battery epp");
    let epp_writes: Vec<_> = state2
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p.contains("energy_performance_preference"))
        .cloned()
        .collect();
    assert_eq!(epp_writes.len(), 1, "only cpu1 differed from power");
    assert!(epp_writes.iter().all(|(_, v)| v == "power\n"));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&format!(
                "{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"
            ))
            .unwrap(),
        "power\n"
    );
    let _ = fs::remove_dir_all(&dir2);

    // Write failure -> fail-safe abort/firmware ownership.
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-epp-fail", &Config::default());
    add_cpu_nodes(&state3);
    state3.borrow_mut().fail_writes.insert(
        format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"),
        1,
    );
    let err = match Daemon::start(backend3, paths3.clone(), 0) {
        Ok(_) => panic!("expected epp failure"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("cpu0"), "{err}");
    assert_eq!(
        state3
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    assert_eq!(as_str(get(&state_json(&paths3), "phase")), "error");
    let _ = fs::remove_dir_all(&dir3);
    let _ = Phase::Error;
}

#[test]
fn daemon_system_mode_transition_epp_once_and_sv_resumes_correction() {
    let cfg = Config {
        tier: TierIntent::Fixed(Tier::Performance),
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-system-once", &cfg);
    add_cpu_nodes(&state);
    state.borrow_mut().clear_writes();
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start sv default");
    assert_eq!(d.phase(), Phase::Managed);
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3, "sv performance writes all differing nodes");
    assert!(w.iter().all(|(_, v)| v == "performance\n"));
    // Simulate PPD/other change then mode=system: write neutral once.
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("system transition tick");
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3, "system transition writes neutral once");
    assert!(w.iter().all(|(_, v)| v == "balance_performance\n"));
    // PPD changes again: system mode must not fight over EPP.
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state.borrow_mut().clear_writes();
    d.tick_at(2).expect("system steady tick");
    assert!(
        epp_writes(&state).is_empty(),
        "system mode must not rewrite EPP"
    );
    for name in ["cpu0", "cpu1", "cpu10"] {
        assert_eq!(
            state
                .borrow()
                .files
                .get(&format!(
                    "{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"
                ))
                .unwrap(),
            "power\n"
        );
    }
    // Sv mode re-applies its desired lever from the same nodes.
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(3).expect("sv tick");
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3, "all three power nodes corrected to performance");
    assert!(w.iter().all(|(_, v)| v == "performance\n"));
    // Sv mode corrects subsequent PPD/other drift.
    state.borrow_mut().files.insert(
        format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"),
        "power\n".into(),
    );
    state.borrow_mut().clear_writes();
    d.tick_at(4).expect("sv correction tick");
    let w = epp_writes(&state);
    assert_eq!(w.len(), 1, "only drifted cpu0 rewritten in sv mode");
    assert_eq!(
        w[0].0,
        format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference")
    );
    assert_eq!(w[0].1, "performance\n");
    // Back to system: transition writes neutral balance_performance once again.
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(5).expect("sv to system tick");
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3);
    assert!(w.iter().all(|(_, v)| v == "balance_performance\n"));
    state.borrow_mut().files.insert(
        format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"),
        "power\n".into(),
    );
    state.borrow_mut().clear_writes();
    d.tick_at(6).expect("system steady tick 2");
    assert!(epp_writes(&state).is_empty());
    let _ = fs::remove_dir_all(&dir);

    // No cpuN nodes: managed system transition is a silent skip (no error/no write).
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-epp-system-nonodes", &cfg);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start no nodes");
    state2
        .borrow_mut()
        .files
        .insert(paths2.mode_file.clone(), "system\n".into());
    state2.borrow_mut().clear_writes();
    d2.tick_at(1).expect("no nodes tick");
    assert!(epp_writes(&state2).is_empty());
    assert_eq!(d2.phase(), Phase::Managed);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn daemon_mode_file_overrides_handback_on_start_reload_and_epp_failure() {
    let mut cfg = Config {
        tier: TierIntent::Fixed(Tier::Performance),
        ..Config::default()
    };
    cfg.set_firmware_handback(true).unwrap();

    // A) config handback=true + valid mode=sv -> managed takeover (mode overrides config).
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-handback-sv", &cfg);
    add_cpu_nodes(&state);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state.borrow_mut().clear_writes();
    let d = Daemon::start(backend, paths.clone(), 0).expect("mode sv overrides handback");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "managed\n"
    );
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3);
    assert!(w.iter().all(|(_, v)| v == "performance\n"));
    let _ = fs::remove_dir_all(&dir);

    // B1) config handback=true + mode=system -> handback with neutral EPP once.
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-handback-sys", &cfg);
    add_cpu_nodes(&state);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state.borrow_mut().clear_writes();
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start system handback");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let w = epp_writes(&state);
    assert_eq!(w.len(), 2, "neutral EPP once for differing cpu0/cpu10");
    assert!(w.iter().all(|(_, v)| v == "balance_performance\n"));
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state.borrow_mut().clear_writes();
    assert!(d.tick_at(1).is_err(), "firmware phase does not tick");
    assert!(
        epp_writes(&state).is_empty(),
        "no EPP overwrite after handback"
    );
    let _ = fs::remove_dir_all(&dir);

    // B2) config handback=true + missing mode -> config handback with neutral EPP once.
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-handback-missing", &cfg);
    add_cpu_nodes(&state);
    state.borrow_mut().clear_writes();
    let d = Daemon::start(backend, paths.clone(), 0).expect("start missing mode handback");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let w = epp_writes(&state);
    assert_eq!(w.len(), 2);
    assert!(w.iter().all(|(_, v)| v == "balance_performance\n"));
    let _ = fs::remove_dir_all(&dir);

    // C) config handback=false + mode=system -> handback neutral EPP once.
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-sys-override", &Config::default());
    add_cpu_nodes(&state);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "managed\n".into());
    state.borrow_mut().clear_writes();
    let d = Daemon::start(backend, paths.clone(), 0).expect("start mode system handback");
    assert_eq!(d.phase(), Phase::Firmware);
    let w = epp_writes(&state);
    assert_eq!(w.len(), 2);
    assert!(w.iter().all(|(_, v)| v == "balance_performance\n"));
    assert!(state
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n"));
    let _ = fs::remove_dir_all(&dir);

    // Invalid mode file is conservative System -> handback.
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-invalid-mode", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "s v\n".into());
    state.borrow_mut().clear_writes();
    let d = Daemon::start(backend, paths.clone(), 0).expect("invalid mode handback");
    assert_eq!(d.phase(), Phase::Firmware);
    let _ = fs::remove_dir_all(&dir);

    // D) reload mode overrides config both ways (managed -> firmware -> managed).
    let (dir, paths, backend, state) = daemon_fixture(
        "p2-epp-reload-mode",
        &Config {
            tier: TierIntent::Fixed(Tier::Performance),
            ..Config::default()
        },
    );
    add_cpu_nodes(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start reload mode");
    assert_eq!(d.phase(), Phase::Managed);
    install_config(&state, &paths, &cfg);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state.borrow_mut().clear_writes();
    d.reload_at(5).expect("reload handback config with mode sv");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "managed\n"
    );
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state.borrow_mut().clear_writes();
    d.reload_at(10).expect("reload mode system handback");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3, "reload handback writes neutral once");
    assert!(w.iter().all(|(_, v)| v == "balance_performance\n"));
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state.borrow_mut().clear_writes();
    assert!(d.tick_at(11).is_err());
    assert!(epp_writes(&state).is_empty());
    // Back to mode=sv: explicit takeover and Sv EPP correction despite config handback=true.
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state.borrow_mut().clear_writes();
    d.reload_at(15).expect("reload mode sv takeover");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "managed\n"
    );
    let w = epp_writes(&state);
    assert_eq!(w.len(), 3, "Sv corrects EPP after takeover");
    assert!(w.iter().all(|(_, v)| v == "performance\n"));
    let _ = fs::remove_dir_all(&dir);

    // E) neutral EPP failure on start handback -> fail-safe firmware ownership/error.
    let (dir, paths, backend, state) = daemon_fixture("p2-epp-neutral-fail", &Config::default());
    add_cpu_nodes(&state);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state.borrow_mut().fail_writes.insert(
        format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"),
        1,
    );
    let err = match Daemon::start(backend, paths.clone(), 0) {
        Ok(_) => panic!("expected neutral EPP failure"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("neutral handback write failed"), "{err}");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    assert_eq!(as_str(get(&state_json(&paths), "phase")), "error");
    let _ = fs::remove_dir_all(&dir);

    // E2) neutral EPP failure on reload handback -> abort, not managed.
    let (dir, paths, backend, state) =
        daemon_fixture("p2-epp-neutral-reload-fail", &Config::default());
    add_cpu_nodes(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start reload neutral fail");
    assert_eq!(d.phase(), Phase::Managed);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    for name in ["cpu0", "cpu1", "cpu10"] {
        state.borrow_mut().files.insert(
            format!("{CPU_ROOT}/{name}/cpufreq/energy_performance_preference"),
            "power\n".into(),
        );
    }
    state.borrow_mut().fail_writes.insert(
        format!("{CPU_ROOT}/cpu0/cpufreq/energy_performance_preference"),
        1,
    );
    let err = d.reload_at(5).expect_err("reload neutral fail");
    assert!(err.to_string().contains("neutral handback write failed"));
    assert_eq!(d.phase(), Phase::Error);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    assert_eq!(as_str(get(&state_json(&paths), "phase")), "error");
    let _ = fs::remove_dir_all(&dir);
}
