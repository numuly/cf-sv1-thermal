mod common;
use common::*;
use std::fs;
use sv::cli::execute;
use sv::config::Config;
use sv::json::Json;
use sv::model::{FanMode, PlMode, TierIntent, TurboMode};

const FULL: &str = r#"
[sv]
version = 1
firmware_handback = true

[governor]
tier = "performance"
skin_trust = false
low = 45
gap_reset = 31
reassert_cool = 310
reassert_quiet = 1810
bootstrap_at = "30,200"
pl_reassert = 61
pl_step_interval = 21
skin_gate_c = "off"
skin_gate_hyst_c = 4
die_reflex_c = 91

[fan]
mode = "pi"
duty_min = 2
duty_max = 99
target_c = 35
target_c_balanced = 27
target_c_performance = 29
target_idle_c = 35
idle_power_w = 6.5
load_power_w = 10.5
idle_dwell_s = 31
load_dwell_s = 6
load_kick_pct = 31
deadband_c = 2
kp_pct_c = 7
ki_centi_pct_c = 21
release_bleed_centi_pct = 400
rate_pct = 6
die_target_c = 89
die_scale = 6

[pl]
mode = "auto"
vendor_perf = true
vendor_min_busy_pct = 55
vendor_vr_fallback_c = 56

[turbo]
mode = "on"
"#;

#[test]
fn default_toml_matches_shipped_and_new_defaults_omitted() {
    let shipped = include_str!("../../systemd/config.toml");
    let d = Config::default();
    assert_eq!(d.to_toml(), shipped);
    assert_eq!(d.fan, FanMode::Pi);
    assert_eq!(d.pl, PlMode::Auto);
    assert_eq!(d.tier, TierIntent::Auto);
    assert_eq!(d.turbo, TurboMode::Auto);
    assert!(d.skin_trust);
    assert!(!d.vendor_perf);
    assert_eq!(d.vendor_min_busy_pct, 50);
    assert_eq!(d.vendor_vr_fallback_c, 55);
    assert_eq!(d.low, 40);
    assert_eq!(d.gap_reset, 30);
    assert_eq!(d.reassert_cool, 300);
    assert_eq!(d.reassert_quiet, 1800);
    assert_eq!(d.bootstrap_at, vec![45, 180]);
    assert_eq!(d.pl_reassert, 60);
    assert_eq!(d.pl_step_interval, 20);
    assert_eq!(d.skin_gate_c, Some(42));
    assert_eq!(d.skin_gate_hyst_c, 3);
    assert_eq!(d.die_reflex_c, 92);
    let t = &d.fan_tuning;
    assert_eq!((t.duty_min, t.duty_max, t.target_c), (0, 100, 34));
    assert_eq!((t.kp_pct_c, t.ki_centi_pct_c, t.rate_pct), (6, 20, 5));
    assert_eq!(Config::parse(shipped).expect("shipped parses"), d);
    let toml = d.to_toml();
    assert!(toml.contains("[fan]\nmode = \"pi\""), "{toml}");
    assert!(
        toml.contains("[pl]\nmode = \"auto\"\nvendor_perf = false"),
        "{toml}"
    );
    for key in [
        "skin_trust",
        "vendor_min_busy_pct",
        "vendor_vr_fallback_c",
        "bootstrap_at",
        "kp_pct_c",
        "low =",
    ] {
        assert!(!toml.contains(key), "default toml must omit {key}: {toml}");
    }
    // PI-only config with default tuning omits tuning keys.
    let pi = Config::parse("[fan]\nmode = \"pi\"\n").expect("pi");
    assert_eq!(pi.fan, FanMode::Pi);
    assert!(!pi.to_toml().contains("kp_pct_c"));
    assert_eq!(Config::parse(&pi.to_toml()).expect("roundtrip"), pi);
}

#[test]
fn full_new_schema_parses_and_roundtrips() {
    let cfg = Config::parse(FULL).expect("full config");
    assert!(cfg.firmware_handback);
    assert_eq!(cfg.tier, TierIntent::Fixed(sv::model::Tier::Performance));
    assert!(!cfg.skin_trust);
    assert_eq!(cfg.low, 45);
    assert_eq!(cfg.gap_reset, 31);
    assert_eq!(cfg.reassert_cool, 310);
    assert_eq!(cfg.reassert_quiet, 1810);
    assert_eq!(cfg.bootstrap_at, vec![30, 200]);
    assert_eq!(cfg.pl_reassert, 61);
    assert_eq!(cfg.pl_step_interval, 21);
    assert_eq!(cfg.skin_gate_c, None);
    assert_eq!(cfg.skin_gate_hyst_c, 4);
    assert_eq!(cfg.die_reflex_c, 91);
    assert_eq!(cfg.fan, FanMode::Pi);
    let t = &cfg.fan_tuning;
    assert_eq!((t.duty_min, t.duty_max, t.target_c), (2, 99, 35));
    assert_eq!((t.target_c_balanced, t.target_c_performance), (27, 29));
    assert_eq!(
        (t.target_idle_c, t.idle_power_w, t.load_power_w),
        (35, 6.5, 10.5)
    );
    assert_eq!(
        (t.idle_dwell_s, t.load_dwell_s, t.load_kick_pct),
        (31, 6, 31)
    );
    assert_eq!((t.deadband_c, t.kp_pct_c, t.ki_centi_pct_c), (2, 7, 21));
    assert_eq!((t.release_bleed_centi_pct, t.rate_pct), (400, 6));
    assert_eq!((t.die_target_c, t.die_scale), (89, 6));
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(cfg.vendor_perf);
    assert_eq!(cfg.vendor_min_busy_pct, 55);
    assert_eq!(cfg.vendor_vr_fallback_c, 56);
    assert_eq!(cfg.turbo, TurboMode::On);
    let toml = cfg.to_toml();
    let round = Config::parse(&toml).expect("roundtrip parse");
    assert_eq!(round, cfg);
    assert_eq!(round.to_toml(), toml);
    // Numeric/unquoted skin_gate_c and empty bootstrap forms also parse.
    let numeric =
        Config::parse("[governor]\nskin_gate_c = 45\nbootstrap_at = \"\"\n").expect("num");
    assert_eq!(numeric.skin_gate_c, Some(45));
    assert!(numeric.bootstrap_at.is_empty());
    assert!(numeric.to_toml().contains("skin_gate_c = 45"));
    assert!(numeric.to_toml().contains("bootstrap_at = \"\""));
    let off = Config::parse("[governor]\nskin_gate_c = \"off\"\n").expect("off");
    assert_eq!(off.skin_gate_c, None);
    assert!(off.to_toml().contains("skin_gate_c = \"off\""));
}

#[test]
fn schema_rejects_invalid_new_values_and_unknown_keys() {
    for bad in [
        "[pl]\nmode = \"manual\"\nwatts = 12\nvendor_perf = true\n",
        "[pl]\nmode = \"auto\"\nvendor_min_busy_pct = 101\n",
        "[pl]\nmode = \"auto\"\nvendor_min_busy_pct = -1\n",
        "[pl]\nmode = \"auto\"\nvendor_vr_fallback_c = 0\n",
        "[governor]\nlow = 0\n",
        "[governor]\nlow = 61\n",
        "[governor]\ngap_reset = 0\n",
        "[governor]\nreassert_cool = 0\n",
        "[governor]\nreassert_quiet = 0\n",
        "[governor]\npl_reassert = 0\n",
        "[governor]\npl_step_interval = 0\n",
        "[governor]\nskin_gate_c = 0\n",
        "[governor]\nskin_gate_c = 61\n",
        "[governor]\nskin_gate_c = bad\n",
        "[governor]\nskin_gate_hyst_c = -1\n",
        "[governor]\nskin_gate_hyst_c = 41\n",
        "[governor]\ndie_reflex_c = 0\n",
        "[governor]\nbootstrap_at = \"180,45\"\n",
        "[governor]\nbootstrap_at = \"45,45\"\n",
        "[governor]\nbootstrap_at = \"0,45\"\n",
        "[governor]\nbootstrap_at = 45\n",
        "[governor]\nbootstrap_at = \"45,x\"\n",
        "[fan]\nmode = \"pi\"\npercent = 50\n",
        "[fan]\nmode = \"pi\"\nduty_min = 50\nduty_max = 40\n",
        "[fan]\nmode = \"pi\"\nduty_max = 101\n",
        "[fan]\nmode = \"pi\"\nkp_pct_c = 101\n",
        "[fan]\nmode = \"pi\"\nki_centi_pct_c = -1\n",
        "[fan]\nmode = \"pi\"\nrate_pct = 0\n",
        "[fan]\nmode = \"pi\"\nrelease_bleed_centi_pct = 10001\n",
        "[fan]\nmode = \"pi\"\ndeadband_c = -1\n",
        "[fan]\nmode = \"pi\"\ndie_scale = 0\n",
        "[fan]\nmode = \"pi\"\nidle_power_w = nan\n",
        "[fan]\nmode = \"pi\"\nload_power_w = -1\n",
        "[fan]\nmode = \"pi\"\nunknown_key = 1\n",
        "[governor]\nskin_trust = maybe\n",
        "[pl]\nmode = \"auto\"\nvendor_perf = maybe\n",
    ] {
        assert!(Config::parse(bad).is_err(), "must reject: {bad}");
    }
    // Setters enforce new invariants.
    let mut cfg = Config::parse(FULL).expect("full");
    assert!(
        cfg.set_pl(PlMode::Manual(12)).is_err(),
        "vendor_perf requires pl auto"
    );
    cfg.fan = FanMode::Pi;
    cfg.set_fan(FanMode::Percent(55))
        .expect("fan percent keeps tuning");
    let text = cfg.to_toml();
    assert!(text.contains("mode = \"percent\""));
    assert!(text.contains("percent = 55"));
    assert!(text.contains("kp_pct_c = 7"));
    assert_eq!(Config::parse(&text).expect("roundtrip"), cfg);
    let mut p = Config::line_default_for_test();
    assert!(!p.vendor_perf);
    assert!(p.set_fan(FanMode::Pi).is_ok());
    p.vendor_perf = true;
    assert!(p.set_pl(PlMode::Manual(20)).is_err());
    let mut p = Config {
        vendor_perf: false,
        ..p
    };
    assert!(p.set_pl(PlMode::Manual(20)).is_ok());
    let _ = fs::remove_dir_all(std::env::temp_dir().join("nonexistent-sv-test"));
}

trait DefaultLine {
    fn line_default_for_test() -> Config;
}
impl DefaultLine for Config {
    fn line_default_for_test() -> Config {
        Config::default()
    }
}

#[test]
fn cli_preserves_new_config_fields_on_write_and_reports_json() {
    let (dir, paths) = tmp_paths("p2-config-cli");
    let (mut backend, state) = mock_base();
    let cfg = Config::parse(FULL).expect("full");
    install_config(&state, &paths, &cfg);
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &["tier".into(), "balanced".into(), "--json".into()],
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = Json::parse(&r.stdout).expect("json");
    let data = get(&out, "data");
    let jcfg = get(data, "config");
    assert_eq!(as_str(get(jcfg, "tier")), "balanced");
    assert!(!as_bool(get(jcfg, "skin_trust")));
    assert_eq!(as_str(get(get(jcfg, "fan"), "mode")), "pi");
    assert!(as_bool(get(get(jcfg, "pl"), "vendor_perf")));
    let written = Config::load(&paths.config).expect("written config");
    assert_eq!(written.tier, TierIntent::Fixed(sv::model::Tier::Balanced));
    assert!(!written.skin_trust);
    assert_eq!(written.fan, FanMode::Pi);
    assert!(written.vendor_perf);
    assert_eq!(written.vendor_min_busy_pct, 55);
    assert_eq!(written.vendor_vr_fallback_c, 56);
    assert_eq!(written.fan_tuning.kp_pct_c, 7);
    assert_eq!(written.bootstrap_at, vec![30, 200]);
    assert_eq!(written.skin_gate_c, None);
    assert_eq!(written.turbo, TurboMode::On);
    assert_eq!(
        Config::parse(&written.to_toml()).expect("roundtrip"),
        written
    );

    // CLI manual pl disables vendor_perf explicitly (safe bounded manual) and reports it.
    let r = execute(
        &["pl".into(), "12".into(), "--json".into()],
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = Json::parse(&r.stdout).expect("ok json");
    let data = get(&out, "data");
    assert!(as_bool(get(data, "vendor_perf_disabled")));
    assert!(!as_bool(get(get(get(data, "config"), "pl"), "vendor_perf")));
    let written = Config::load(&paths.config).expect("manual config");
    assert_eq!(written.pl, PlMode::Manual(12));
    assert!(!written.vendor_perf);
    // Hand-written explicit vendor_perf=true + manual still fails closed.
    let bad = "[pl]\nmode = \"manual\"\nwatts = 12\nvendor_perf = true\n";
    assert!(Config::parse(bad).is_err());
    let _ = fs::remove_dir_all(&dir);
}
