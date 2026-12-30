use sv::fan::{FanController, Gate, IdleGateCfg};
use sv::model::BootTime;

fn gate_cfg() -> IdleGateCfg {
    IdleGateCfg {
        idle_target_c: 34,
        load_target_c: 28,
        idle_power_w: 5.0,
        load_power_w: 10.0,
        idle_dwell_s: 60,
        load_dwell_s: 10,
        kick_pct: 30,
        deadband_c: 1,
        boot_grace: false,
    }
}

/// Repro for audit P1: unknown RAPL power while already Idle should not remain
/// in Idle gate for the full load dwell when VR/thermal risk is unknown.
/// Current behavior: desired becomes Load but dwell keeps Idle (bounded window).
#[test]
fn unknown_power_after_idle_does_not_hold_idle_gate() {
    let cfg = gate_cfg();
    let mut fan = FanController::default();
    // Establish Idle.
    let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(0), &cfg);
    assert!(step.initialized);
    assert_eq!(step.gate, Gate::Idle);

    // Power becomes unknown (RAPL read fail / permission lost). Skin still cool.
    // Conservative expectation: do not stay Idle for the full 10s dwell.
    let step = fan.gate_step(None, Some(30), 42, BootTime(1), &cfg);
    assert_eq!(
        step.gate,
        Gate::Load,
        "unknown power must fail-safe to Load immediately (no dwell blind window)"
    );
}

/// RAPL 恢复后回 Idle 仍需走 idle dwell（不能因 unknown-power 修复破坏防抖）。
#[test]
fn known_low_power_after_unknown_still_uses_idle_dwell() {
    let mut cfg = gate_cfg();
    cfg.idle_dwell_s = 30;
    let mut fan = FanController::default();
    // Establish Idle.
    assert_eq!(
        fan.gate_step(Some(3.0), Some(30), 42, BootTime(0), &cfg)
            .gate,
        Gate::Idle
    );

    // Unknown power -> immediate fail-safe Load.
    let step = fan.gate_step(None, Some(30), 42, BootTime(1), &cfg);
    assert_eq!(step.gate, Gate::Load);

    // Power recovers to known-low while cool: must NOT drop to Idle immediately.
    let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(2), &cfg);
    assert_eq!(
        step.gate,
        Gate::Load,
        "must respect idle dwell after recovery"
    );
    let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(31), &cfg);
    assert_eq!(step.gate, Gate::Load, "still within idle dwell");
    let step = fan.gate_step(Some(3.0), Some(30), 42, BootTime(32), &cfg);
    assert_eq!(
        step.gate,
        Gate::Idle,
        "may return to Idle only after idle dwell"
    );
}

/// unknown power + VR 热时，gate 立即 Load，使 daemon 的 VR floor 路径可生效。
/// （daemon 在 Gate::Load 下应用 vr>=45 => 45%, vr>=48 => 70% floor）
#[test]
fn unknown_power_immediate_load_enables_vr_floor_path() {
    let cfg = gate_cfg();
    let mut fan = FanController::default();
    assert_eq!(
        fan.gate_step(Some(3.0), Some(30), 42, BootTime(0), &cfg)
            .gate,
        Gate::Idle
    );

    let step = fan.gate_step(None, Some(30), 70, BootTime(1), &cfg); // VR hot in real daemon; gate must be Load
    assert_eq!(step.gate, Gate::Load);
    // Mirror daemon.rs duty_floor logic for Gate::Load.
    let vr_c = Some(48.0_f32);
    let duty_floor = match step.gate {
        Gate::Load => {
            let vr_floor = if vr_c.is_some_and(|v| v >= 48.0) {
                70
            } else if vr_c.is_some_and(|v| v >= 45.0) {
                45
            } else {
                0
            };
            Some(cfg.kick_pct.max(vr_floor))
        }
        Gate::Idle => None,
    };
    assert_eq!(duty_floor, Some(70));

    let vr_c = Some(45.0_f32);
    let duty_floor_45 = match step.gate {
        Gate::Load => {
            let vr_floor = if vr_c.is_some_and(|v| v >= 48.0) {
                70
            } else if vr_c.is_some_and(|v| v >= 45.0) {
                45
            } else {
                0
            };
            Some(cfg.kick_pct.max(vr_floor))
        }
        Gate::Idle => None,
    };
    assert_eq!(duty_floor_45, Some(45));
}
