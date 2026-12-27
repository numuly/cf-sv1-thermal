use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use sv::config::{Config, ConfigError};
use sv::json::Json;
use sv::model::{
    CURVE_COOL_BYTE, CURVE_QUIET_BYTE, CURVE_SKIN_GATE_C, CURVE_SKIN_HYST_C, Curve, FanMode,
    PlMode, TURBO_RECOVER_S, Tier, TierIntent, TurboMode,
};
use sv::policy::{
    AutoTier, FanPlan, TurboGuard, battery_failsafe, curve_desired, desired_no_turbo,
    effective_fan_plan, effective_pl_w, effective_tier, pl_envelope_step, pl_skin_backstop,
    tier_envelope_w,
};

fn parse(input: &str) -> Config {
    Config::parse(input).expect("config should parse")
}

fn parse_err(input: &str) -> String {
    Config::parse(input)
        .expect_err("config must fail")
        .to_string()
}

fn tmp_path(tag: &str) -> (PathBuf, PathBuf) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "sv-core-test-{}-{}-{}",
        std::process::id(),
        tag,
        nanos
    ));
    fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("config.toml");
    (dir, path)
}

#[test]
fn model_enum_parse_strings_and_curve_bytes() {
    assert_eq!(Tier::PowerSaver.as_str(), "power-saver");
    assert_eq!(Tier::Balanced.as_str(), "balanced");
    assert_eq!(Tier::Performance.as_str(), "performance");
    assert_eq!(Tier::parse("power-saver"), Some(Tier::PowerSaver));
    assert_eq!(Tier::parse("balanced"), Some(Tier::Balanced));
    assert_eq!(Tier::parse("performance"), Some(Tier::Performance));
    assert_eq!(Tier::parse("turbo"), None);
    assert_eq!(TierIntent::parse("auto"), Some(TierIntent::Auto));
    assert_eq!(
        TierIntent::parse("power-saver"),
        Some(TierIntent::Fixed(Tier::PowerSaver))
    );
    assert_eq!(TierIntent::parse("x"), None);
    assert_eq!(Curve::Cool.as_str(), "cool");
    assert_eq!(Curve::Quiet.as_str(), "quiet");
    assert_eq!(Curve::parse("cool"), Some(Curve::Cool));
    assert_eq!(Curve::parse("quiet"), Some(Curve::Quiet));
    assert_eq!(Curve::parse("hot"), None);
    assert_eq!(Curve::Cool.byte(), CURVE_COOL_BYTE);
    assert_eq!(Curve::Quiet.byte(), CURVE_QUIET_BYTE);
    assert_eq!(CURVE_COOL_BYTE, 0x00);
    assert_eq!(CURVE_QUIET_BYTE, 0x05);
    assert_eq!(TurboMode::parse("auto"), Some(TurboMode::Auto));
    assert_eq!(TurboMode::parse("on"), Some(TurboMode::On));
    assert_eq!(TurboMode::parse("off"), Some(TurboMode::Off));
    assert_eq!(TurboMode::parse("0xFF"), None);
    assert_eq!(TurboMode::On.as_str(), "on");
    assert_eq!(FanMode::Percent(50).mode_name(), "percent");
    assert_eq!(FanMode::Auto.mode_name(), "auto");
    assert_eq!(PlMode::Manual(10).mode_name(), "manual");
    assert_eq!(PlMode::Auto.mode_name(), "auto");
    assert_eq!(CURVE_SKIN_GATE_C, 42.0);
    assert_eq!(CURVE_SKIN_HYST_C, 3.0);
    assert_eq!(TURBO_RECOVER_S, 30);
}

#[test]
fn config_default_roundtrip_and_comments() {
    let cfg = Config::default();
    assert_eq!(cfg.version, 1);
    assert!(!cfg.firmware_handback);
    assert_eq!(cfg.tier, TierIntent::Auto);
    assert_eq!(cfg.fan, FanMode::Pi);
    assert_eq!(cfg.pl, PlMode::Auto);
    assert_eq!(cfg.turbo, TurboMode::Auto);
    assert!(!cfg.vendor_perf);
    let toml = cfg.to_toml();
    assert_eq!(parse(&toml), cfg);
    assert_eq!(cfg.to_string(), toml);
    assert_eq!(parse(""), cfg);
    assert_eq!(parse("# only a comment\n\n[sv] # section comment\n"), cfg);

    let text = r#"
# sample config
[sv]
version = 1
firmware_handback = true

[governor]
tier = "performance"

[fan]
mode = "percent" # inline comment
percent = 55

[pl]
mode = "manual"
watts = 12

[turbo]
mode = "on"
"#;
    let cfg = parse(text);
    assert!(cfg.firmware_handback);
    assert_eq!(cfg.tier, TierIntent::Fixed(Tier::Performance));
    assert_eq!(cfg.fan, FanMode::Percent(55));
    assert_eq!(cfg.pl, PlMode::Manual(12));
    assert_eq!(cfg.turbo, TurboMode::On);
    let round = parse(&cfg.to_toml());
    assert_eq!(round, cfg);
    assert!(cfg.to_toml().contains("percent = 55"));
    assert!(cfg.to_toml().contains("watts = 12"));
}

#[test]
fn config_rejects_unknown_retired_duplicate_and_bad_values() {
    assert!(parse_err("[fan]\nfoo = 1\n").contains("unknown key"));
    assert!(parse_err("[unknown]\nx = 1\n").contains("unknown section"));
    assert!(parse_err("high = 1\n").contains("outside a section"));
    for key in [
        "high",
        "reset_band",
        "quiet_hold",
        "skin_band_c",
        "ambient_c",
    ] {
        let e = parse_err(&format!("[governor]\n{key} = 1\n"));
        assert!(e.contains("retired key"), "key {key}: {e}");
    }
    assert!(parse_err("[sv]\nversion = 1\nversion = 1\n").contains("duplicate key"));
    assert!(parse_err("[sv]\n[sv]\n").contains("duplicate section"));
    assert!(parse_err("[sv]\nversion = 2\n").contains("unsupported version"));
    assert!(parse_err("[sv]\nversion = 0\n").contains("unsupported version"));
    assert!(parse_err("[sv]\nfirmware_handback = maybe\n").contains("true or false"));
    assert!(parse_err("[governor]\ntier = \"turbo\"\n").contains("invalid tier"));
    assert!(parse_err("[governor]\ntier = performance\n").contains("quoted string"));
    assert!(parse_err("[fan]\nmode = \"blow\"\n").contains("invalid fan mode"));
    assert!(parse_err("[fan]\nmode = \"percent\"\n").contains("requires percent"));
    for v in [0, 101, 255] {
        assert!(
            parse_err(&format!("[fan]\nmode = \"percent\"\npercent = {v}\n"))
                .contains("out of range")
        );
    }
    assert!(parse_err("[fan]\nmode = \"percent\"\npercent = x\n").contains("expected integer"));
    assert!(parse_err("[fan]\nmode = \"auto\"\npercent = 50\n").contains("stale percent"));
    assert!(parse_err("[pl]\nmode = \"manual\"\n").contains("requires watts"));
    for v in [0, 2, 21, 255] {
        assert!(
            parse_err(&format!("[pl]\nmode = \"manual\"\nwatts = {v}\n")).contains("out of range")
        );
    }
    assert!(parse_err("[pl]\nmode = \"manual\"\nwatts = 12.5\n").contains("expected integer"));
    assert!(parse_err("[pl]\nmode = \"auto\"\nwatts = 10\n").contains("stale watts"));
    assert!(parse_err("[turbo]\nmode = \"turbo\"\n").contains("invalid turbo mode"));
    assert!(
        parse_err("[fan]\nmode = \"auto\"\n[pl]\nmode = \"manual\"\nwatts = 3\n[pl2]\nx=1\n")
            .contains("unknown section")
    );
    assert_eq!(
        parse("[pl]\nmode = \"manual\"\nwatts = 3\n").pl,
        PlMode::Manual(3)
    );
    assert_eq!(
        parse("[pl]\nmode = \"manual\"\nwatts = 20\n").pl,
        PlMode::Manual(20)
    );
    assert_eq!(
        parse("[fan]\nmode = \"percent\"\npercent = 1\n").fan,
        FanMode::Percent(1)
    );
    assert_eq!(
        parse("[fan]\nmode = \"percent\"\npercent = 100\n").fan,
        FanMode::Percent(100)
    );

    let mut cfg = Config::default();
    cfg.set_tier(TierIntent::Fixed(Tier::PowerSaver))
        .expect("tier");
    cfg.set_fan(FanMode::Percent(40)).expect("fan");
    assert!(cfg.set_fan(FanMode::Percent(0)).is_err());
    assert!(cfg.set_fan(FanMode::Percent(101)).is_err());
    cfg.vendor_perf = true;
    assert!(cfg.set_pl(PlMode::Manual(20)).is_err());
    cfg.vendor_perf = false;
    cfg.set_pl(PlMode::Manual(20)).expect("pl");
    assert!(cfg.set_pl(PlMode::Manual(2)).is_err());
    assert!(cfg.set_pl(PlMode::Manual(21)).is_err());
    cfg.set_turbo(TurboMode::On).expect("turbo");
    cfg.set_firmware_handback(true).expect("handback");
    assert_eq!(cfg.fan, FanMode::Percent(40));
    assert_eq!(cfg.pl, PlMode::Manual(20));
}

#[test]
fn config_atomic_write_and_load() {
    let (dir, path) = tmp_path("atomic");
    let mut cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    cfg.set_fan(FanMode::Percent(37)).expect("fan");
    cfg.set_pl(PlMode::Manual(13)).expect("pl");
    cfg.set_turbo(TurboMode::Off).expect("turbo");
    cfg.write_atomic(&path).expect("write");
    assert_eq!(Config::load(&path).expect("load"), cfg);
    assert_eq!(Config::parse_file(&path).expect("parse_file"), cfg);
    let tmp = dir.join(format!(".config.toml.tmp.{}", std::process::id()));
    assert!(!tmp.exists());
    assert_eq!(fs::read_to_string(&path).expect("read"), cfg.to_toml());
    fs::remove_dir_all(&dir).expect("cleanup");
    let missing = Config::load("/nonexistent/sv/config.toml");
    assert!(matches!(missing, Err(ConfigError(_))));
}

#[test]
fn auto_tier_corpus_and_holds() {
    let off = Some(false);

    let mut a = AutoTier::new();
    for t in [0, 5, 20, 40, 60] {
        let o = a.tick(t, Some(7), Some(8), off, None, false, false);
        assert_eq!(o.tier, Tier::Balanced);
        assert!(!o.changed);
    }

    let mut a = AutoTier::new();
    assert_eq!(
        a.tick(0, Some(8), Some(8), off, None, false, false).tier,
        Tier::Balanced
    );
    assert_eq!(
        a.tick(5, Some(8), Some(8), off, None, false, false).tier,
        Tier::Balanced
    );
    let o = a.tick(10, Some(8), Some(8), off, None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Performance, true, "load")
    );

    let mut a = AutoTier::new();
    let _ = a.tick(0, Some(8), Some(8), off, None, false, false);
    let _ = a.tick(10, Some(8), Some(8), off, None, false, false);
    assert_eq!(
        a.tick(15, Some(7), Some(8), off, None, false, false).tier,
        Tier::Performance
    );
    assert_eq!(
        a.tick(74, Some(7), Some(8), off, None, false, false).tier,
        Tier::Performance
    );
    let o = a.tick(75, Some(7), Some(8), off, None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, true, "idle")
    );

    let mut a = AutoTier::new();
    let _ = a.tick(0, Some(8), Some(8), off, None, false, false);
    let _ = a.tick(30, Some(8), Some(8), off, None, false, false);
    assert_eq!(a.tier, Tier::Performance);
    assert_eq!(
        a.tick(61, Some(7), Some(8), off, None, false, false).tier,
        Tier::Performance
    );
    let o = a.tick(121, Some(7), Some(8), off, None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, true, "idle")
    );

    let mut a = AutoTier::new();
    let o = a.tick(0, Some(8), Some(8), off, None, true, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, false, "hold (mode=system)")
    );
    let mut a = AutoTier::new();
    let o = a.tick(0, Some(8), Some(8), Some(true), None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, false, "battery")
    );
    let mut a = AutoTier::new();
    let o = a.tick(0, Some(8), Some(8), None, None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, false, "battery")
    );
    let mut a = AutoTier::new();
    let o = a.tick(0, Some(8), Some(8), off, None, false, true);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, false, "hold (sensor lost)")
    );
    let mut a = AutoTier::new();
    let o = a.tick(
        0,
        Some(8),
        Some(8),
        off,
        Some(Tier::PowerSaver),
        false,
        false,
    );
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::PowerSaver, false, "manual")
    );
    let mut a = AutoTier::new();
    let o = a.tick(0, None, Some(8), off, None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, false, "hold (no busy)")
    );
    let mut a = AutoTier::new();
    let o = a.tick(0, Some(8), None, off, None, false, false);
    assert_eq!(
        (o.tier, o.changed, o.reason),
        (Tier::Balanced, false, "hold (no cores)")
    );
    let mut a = AutoTier::new();
    let o = a.tick(0, Some(8), Some(0), off, None, false, false);
    assert_eq!(o.reason, "hold (no cores)");
}

#[test]
fn effective_tier_and_battery_failsafe() {
    assert!(battery_failsafe(None));
    assert!(battery_failsafe(Some(true)));
    assert!(!battery_failsafe(Some(false)));
    assert_eq!(
        effective_tier(Some(Tier::Performance), Tier::Balanced, Some(false), false),
        Tier::Performance
    );
    assert_eq!(
        effective_tier(None, Tier::Performance, Some(false), false),
        Tier::Performance
    );
    assert_eq!(
        effective_tier(Some(Tier::Performance), Tier::Balanced, Some(true), false),
        Tier::PowerSaver
    );
    assert_eq!(
        effective_tier(Some(Tier::Performance), Tier::Balanced, None, false),
        Tier::PowerSaver
    );
    assert_eq!(
        effective_tier(
            Some(Tier::Performance),
            Tier::Performance,
            Some(false),
            true
        ),
        Tier::Balanced
    );
    assert_eq!(
        effective_tier(Some(Tier::Performance), Tier::Balanced, Some(true), true),
        Tier::Balanced
    );
    assert_eq!(
        effective_tier(None, Tier::Balanced, Some(false), false),
        Tier::Balanced
    );

    assert_eq!(tier_envelope_w(Tier::PowerSaver), 10);
    assert_eq!(tier_envelope_w(Tier::Balanced), 17);
    assert_eq!(tier_envelope_w(Tier::Performance), 20);
    assert_eq!(
        effective_pl_w(PlMode::Auto, Tier::Performance, Some(false)),
        20
    );
    assert_eq!(
        effective_pl_w(PlMode::Auto, Tier::Balanced, Some(false)),
        17
    );
    assert_eq!(
        effective_pl_w(PlMode::Auto, Tier::Performance, Some(true)),
        10
    );
    assert_eq!(
        effective_pl_w(PlMode::Auto, Tier::PowerSaver, Some(true)),
        10
    );
    assert_eq!(
        effective_pl_w(PlMode::Manual(20), Tier::Balanced, Some(false)),
        20
    );
    assert_eq!(
        effective_pl_w(PlMode::Manual(20), Tier::Balanced, Some(true)),
        10
    );
    assert_eq!(
        effective_pl_w(PlMode::Manual(8), Tier::Balanced, Some(true)),
        8
    );
    assert_eq!(
        effective_pl_w(PlMode::Manual(1), Tier::Balanced, Some(false)),
        3
    );
    assert_eq!(
        effective_pl_w(PlMode::Manual(255), Tier::Balanced, None),
        10
    );
}

#[test]
fn pl_envelope_step_and_skin_backstop_corpus() {
    type PlCase = (u8, u8, Option<f32>, Option<f32>, u8, bool, bool, u8);
    let cases: [PlCase; 13] = [
        (20, 20, Some(52.0), Some(70.0), 3, true, false, 17),
        (20, 20, Some(50.0), Some(70.0), 3, true, false, 19),
        (20, 17, Some(48.0), Some(70.0), 3, true, false, 17),
        (20, 20, Some(45.0), Some(92.0), 3, true, false, 17),
        (20, 20, Some(45.0), Some(88.0), 3, true, false, 19),
        (20, 10, Some(45.0), Some(70.0), 3, true, false, 11),
        (20, 10, Some(45.0), Some(70.0), 3, false, false, 10),
        (20, 10, Some(46.0), Some(70.0), 3, true, true, 10),
        (20, 10, Some(44.0), Some(70.0), 3, true, true, 11),
        (20, 10, None, None, 3, true, false, 10),
        (3, 10, Some(52.0), Some(70.0), 10, true, false, 3),
        (20, 10, Some(47.0), Some(70.0), 3, true, false, 11),
        (20, 10, Some(45.0), Some(85.0), 3, true, false, 11),
    ];
    for (ceiling, current, vr, die, floor, up, hyst, want) in cases {
        let got = pl_envelope_step(ceiling, current, vr, die, floor, up, hyst);
        assert_eq!(
            got, want,
            "case ceil={ceiling} cur={current} vr={vr:?} die={die:?}"
        );
    }
    let skin_cases: [(u8, Option<f32>, u8); 6] = [
        (12, Some(41.0), 12),
        (12, Some(42.0), 12),
        (12, Some(43.0), 9),
        (5, Some(43.0), 3),
        (3, Some(43.0), 3),
        (12, None, 12),
    ];
    for (after_vr, skin, want) in skin_cases {
        assert_eq!(pl_skin_backstop(after_vr, skin, 3), want);
    }
}

#[test]
fn curve_skin_red_line_corpus_and_vr_safety() {
    type CurveCase = (
        Option<f32>,
        Option<f32>,
        Option<f32>,
        Option<f32>,
        f32,
        Curve,
        Curve,
    );
    let cases: [CurveCase; 10] = [
        (
            Some(30.0),
            Some(92.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Quiet,
            Curve::Cool,
        ),
        (
            None,
            Some(40.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Quiet,
            Curve::Cool,
        ),
        (
            Some(43.0),
            Some(40.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Quiet,
            Curve::Cool,
        ),
        (
            Some(42.0),
            Some(40.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Quiet,
            Curve::Cool,
        ),
        (
            Some(41.0),
            Some(40.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Cool,
            Curve::Cool,
        ),
        (
            Some(41.0),
            Some(40.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Quiet,
            Curve::Quiet,
        ),
        (
            Some(39.0),
            Some(40.0),
            Some(40.0),
            Some(42.0),
            3.0,
            Curve::Cool,
            Curve::Quiet,
        ),
        (
            Some(41.0),
            Some(40.0),
            Some(40.0),
            Some(42.0),
            0.0,
            Curve::Cool,
            Curve::Quiet,
        ),
        (
            Some(46.0),
            Some(40.0),
            Some(40.0),
            None,
            3.0,
            Curve::Quiet,
            Curve::Quiet,
        ),
        (
            None,
            Some(40.0),
            Some(40.0),
            None,
            3.0,
            Curve::Quiet,
            Curve::Cool,
        ),
    ];
    for (skin, die, vr, gate, hyst, prev, want) in cases {
        assert_eq!(curve_desired(prev, skin, die, vr, gate, hyst), want);
    }
    assert_eq!(
        curve_desired(
            Curve::Quiet,
            Some(30.0),
            Some(40.0),
            Some(52.0),
            Some(42.0),
            3.0
        ),
        Curve::Cool
    );
}

#[test]
fn fan_plan_and_turbo_guard_corpus() {
    assert_eq!(
        effective_fan_plan(
            FanMode::Percent(80),
            true,
            Curve::Quiet,
            Some(30.0),
            Some(40.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Cool)
    );
    assert_eq!(
        effective_fan_plan(FanMode::Percent(70), false, Curve::Quiet, None, None, None),
        FanPlan::Manual(70)
    );
    assert_eq!(
        effective_fan_plan(
            FanMode::Quiet,
            false,
            Curve::Cool,
            Some(30.0),
            Some(40.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Quiet)
    );
    assert_eq!(
        effective_fan_plan(
            FanMode::Cool,
            false,
            Curve::Quiet,
            Some(30.0),
            Some(40.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Cool)
    );
    assert_eq!(
        effective_fan_plan(
            FanMode::Auto,
            false,
            Curve::Quiet,
            Some(35.0),
            Some(40.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Quiet)
    );
    assert_eq!(
        effective_fan_plan(
            FanMode::Auto,
            false,
            Curve::Quiet,
            Some(42.0),
            Some(40.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Cool)
    );
    assert_eq!(
        effective_fan_plan(
            FanMode::Auto,
            false,
            Curve::Quiet,
            None,
            Some(40.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Cool)
    );
    assert_eq!(
        effective_fan_plan(
            FanMode::Auto,
            false,
            Curve::Quiet,
            Some(30.0),
            Some(92.0),
            Some(40.0)
        ),
        FanPlan::AutoCurve(Curve::Cool)
    );

    let mut g = TurboGuard::new();
    let o = g.step(
        100,
        Some(42.0),
        None,
        Some(51.0),
        Some(84.0),
        Some(false),
        false,
        false,
        true,
    );
    assert!(o.allow);
    assert_eq!(o.reason, "ok");

    for (skin, skin2, vr, die) in [
        (Some(43.0), None, Some(40.0), Some(50.0)),
        (Some(40.0), None, Some(52.0), Some(50.0)),
        (Some(40.0), None, Some(40.0), Some(85.0)),
        (Some(30.0), Some(43.0), Some(40.0), Some(50.0)),
    ] {
        let mut g = TurboGuard::new();
        assert!(
            !g.step(1, skin, skin2, vr, die, Some(false), false, false, true)
                .allow
        );
    }

    let mut g = TurboGuard::new();
    let seq = [
        (100, Some(44.0), Some(40.0), Some(50.0), false),
        (110, Some(41.0), Some(40.0), Some(50.0), false),
        (111, Some(40.0), Some(48.0), Some(78.0), false),
        (140, Some(40.0), Some(48.0), Some(78.0), false),
        (141, Some(40.0), Some(48.0), Some(78.0), true),
    ];
    for (now, skin, vr, die, want) in seq {
        assert_eq!(
            g.step(now, skin, None, vr, die, Some(false), false, false, true)
                .allow,
            want,
            "recovery at {now}"
        );
    }

    let safe = (Some(30.0), Some(40.0), Some(60.0));
    let mut g = TurboGuard::new();
    assert!(
        !g.step(
            1,
            safe.0,
            None,
            safe.1,
            safe.2,
            Some(true),
            false,
            false,
            true
        )
        .allow
    );
    assert!(
        !g.step(2, safe.0, None, safe.1, safe.2, None, false, false, true)
            .allow
    );
    assert!(
        !g.step(
            3,
            safe.0,
            None,
            safe.1,
            safe.2,
            Some(false),
            false,
            true,
            true
        )
        .allow
    );
    assert!(
        !g.step(
            4,
            safe.0,
            None,
            safe.1,
            safe.2,
            Some(false),
            false,
            false,
            false
        )
        .allow
    );
    assert!(
        !g.step(
            5,
            None,
            None,
            safe.1,
            safe.2,
            Some(false),
            false,
            false,
            true
        )
        .allow
    );
    let mut g = TurboGuard::new();
    assert!(
        !g.step(
            1,
            safe.0,
            None,
            safe.1,
            safe.2,
            Some(true),
            false,
            false,
            true
        )
        .allow
    );
    assert!(
        g.step(
            2,
            safe.0,
            None,
            safe.1,
            safe.2,
            Some(false),
            false,
            false,
            true
        )
        .allow
    );

    let mut g = TurboGuard::new();
    assert!(
        g.step(
            100,
            Some(30.0),
            None,
            Some(40.0),
            Some(60.0),
            Some(true),
            true,
            false,
            true
        )
        .allow
    );
    assert!(
        !g.step(
            101,
            Some(45.0),
            None,
            Some(40.0),
            Some(60.0),
            Some(true),
            true,
            false,
            true
        )
        .allow
    );
    assert!(
        !g.step(
            102,
            None,
            None,
            Some(40.0),
            Some(60.0),
            Some(true),
            true,
            false,
            true
        )
        .allow
    );

    let mut g = TurboGuard::new();
    let dark = [
        (100, Some(60.0), true),
        (101, Some(85.0), false),
        (110, Some(80.0), false),
        (120, Some(78.0), false),
        (149, Some(78.0), false),
        (150, Some(78.0), true),
        (160, None, false),
    ];
    for (now, die, want) in dark {
        let o = g.step(now, None, None, None, die, Some(false), false, false, true);
        assert_eq!(o.allow, want, "dark at {now}");
        if die.is_none() {
            assert_eq!(o.reason, "sensor missing");
        }
    }
    let mut g = TurboGuard::new();
    assert_eq!(
        g.step(1, None, None, None, None, Some(true), false, false, true)
            .reason,
        "battery"
    );
    let mut g = TurboGuard::new();
    let o = g.step(
        1,
        Some(30.0),
        None,
        Some(40.0),
        Some(60.0),
        Some(false),
        false,
        true,
        true,
    );
    assert!(!o.allow);
    assert!(o.reason.contains("mode invalid"));

    assert_eq!(
        desired_no_turbo(TurboMode::Off, Tier::Performance, Some(false), true),
        1
    );
    assert_eq!(
        desired_no_turbo(TurboMode::On, Tier::Performance, Some(false), true),
        0
    );
    assert_eq!(
        desired_no_turbo(TurboMode::On, Tier::Performance, Some(false), false),
        1
    );
    assert_eq!(
        desired_no_turbo(TurboMode::Auto, Tier::Balanced, Some(false), true),
        0
    );
    assert_eq!(
        desired_no_turbo(TurboMode::Auto, Tier::PowerSaver, Some(false), true),
        1
    );
    assert_eq!(
        desired_no_turbo(TurboMode::Auto, Tier::Performance, Some(true), true),
        1
    );
    assert_eq!(
        desired_no_turbo(TurboMode::Auto, Tier::Performance, None, true),
        1
    );
    assert_eq!(
        desired_no_turbo(TurboMode::Auto, Tier::Performance, Some(false), false),
        1
    );
}

#[test]
fn json_escaping_nesting_order_and_helpers() {
    let s = "a\"b\\c\n\r\t\u{08}\u{0c}\u{01}";
    let json = Json::Str(s.to_string());
    assert_eq!(json.to_string(), "\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\"");
    assert_eq!(Json::Null.to_string(), "null");
    assert_eq!(Json::Bool(true).to_string(), "true");
    assert_eq!(Json::Num(-42).to_string(), "-42");
    assert_eq!(Json::Float(1.5).to_string(), "1.5");
    assert_eq!(Json::from("x").to_string(), "\"x\"");
    assert_eq!(Json::from(Some(7_i64)).to_string(), "7");
    assert_eq!(Json::from(Option::<i64>::None).to_string(), "null");

    let nested = Json::obj(vec![
        ("z", Json::Num(1)),
        (
            "a",
            Json::obj(vec![(
                "k",
                Json::arr(vec![Json::Bool(true), Json::Null, Json::Str("hi".into())]),
            )]),
        ),
    ]);
    assert_eq!(
        nested.to_string(),
        "{\"z\":1,\"a\":{\"k\":[true,null,\"hi\"]}}"
    );
    assert_eq!(
        Json::arr(vec![Json::Bool(false), Json::Num(2)]).to_string(),
        "[false,2]"
    );
}
