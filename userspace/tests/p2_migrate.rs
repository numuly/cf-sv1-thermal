mod common;
use common::tmp_paths;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use sv::config::Config;
use sv::migrate::{MigrationError, MigrationOutcome, backup_path_for, migrate, plan_migration};
use sv::model::{FanMode, PlMode, TierIntent};

fn write_old(dir: &Path, text: &str) -> std::path::PathBuf {
    let p = dir.join("sv.conf");
    fs::write(&p, text).expect("write old");
    p
}

#[test]
fn plan_maps_full_old_ini_and_warns_retired_unknown() {
    let old = r#"
# old installed /etc/sv.conf
[governor]
low = 45
interval = 5
gap_reset = 31
reassert_cool = 310
reassert_quiet = 1810
bootstrap_at = 30, 200
pl_per_tier = true
pl_reassert = 61
pl_step_interval = 21
fan_continuous = true
fan_kp_pct_c = 7
fan_ki_centi_pct_c = 21
fan_release_bleed_centi_pct = 400
fan_rate_pct = 6
fan_deadband_c = 2
fan_target_c = 35
fan_target_c_performance = 29
fan_target_c_balanced = 27
fan_target_idle_c = 35
fan_idle_power_w = 6.5
fan_load_power_w = 10.5
fan_idle_dwell_s = 31
fan_load_dwell_s = 6
fan_load_kick_pct = 31
fan_die_target_c = 89
fan_die_scale = 6
fan_duty_min = 2
fan_duty_max = 99
vendor_perf = true
vendor_min_busy_pct = 55
vendor_vr_fallback_c = 56
skin_trust = false
skin_gate_c = 41
skin_gate_hyst_c = 4
die_reflex_c = 91
high = 50
reset_band = 4
quiet_hold = 300
skin_band_c = 2
ambient_c = 1
socket = /run/sv/control.sock
heartbeat = /run/sv-sentinel/heartbeat
dry_run = false
intent_file = /var/lib/sv/tier
mode_file = /var/lib/sv/mode
turbo_file = /var/lib/sv/turbo
[other]
custom = 1
"#;
    let plan = plan_migration(old, Path::new("/etc/sv.conf"));
    assert!(plan.errors.is_empty(), "{:?}", plan.errors);
    assert_eq!(plan.backup_path, Path::new("/etc/sv.conf.bak"));
    assert_eq!(plan.config.fan, FanMode::Pi);
    assert_eq!(plan.config.pl, PlMode::Auto);
    assert!(!plan.config.skin_trust);
    assert!(plan.config.vendor_perf);
    assert_eq!(plan.config.vendor_min_busy_pct, 55);
    assert_eq!(plan.config.vendor_vr_fallback_c, 56);
    assert_eq!(plan.config.low, 45);
    assert_eq!(plan.config.gap_reset, 31);
    assert_eq!(plan.config.reassert_cool, 310);
    assert_eq!(plan.config.reassert_quiet, 1810);
    assert_eq!(plan.config.pl_reassert, 61);
    assert_eq!(plan.config.pl_step_interval, 21);
    assert_eq!(plan.config.bootstrap_at, vec![30, 200]);
    assert_eq!(plan.config.skin_gate_c, Some(41));
    assert_eq!(plan.config.skin_gate_hyst_c, 4);
    assert_eq!(plan.config.die_reflex_c, 91);
    let t = &plan.config.fan_tuning;
    assert_eq!(t.kp_pct_c, 7);
    assert_eq!(t.ki_centi_pct_c, 21);
    assert_eq!(t.release_bleed_centi_pct, 400);
    assert_eq!(t.rate_pct, 6);
    assert_eq!(t.deadband_c, 2);
    assert_eq!(t.target_c, 35);
    assert_eq!(t.target_c_performance, 29);
    assert_eq!(t.target_c_balanced, 27);
    assert_eq!(t.target_idle_c, 35);
    assert_eq!(t.idle_power_w, 6.5);
    assert_eq!(t.load_power_w, 10.5);
    assert_eq!(t.idle_dwell_s, 31);
    assert_eq!(t.load_dwell_s, 6);
    assert_eq!(t.load_kick_pct, 31);
    assert_eq!(t.die_target_c, 89);
    assert_eq!(t.die_scale, 6);
    assert_eq!(t.duty_min, 2);
    assert_eq!(t.duty_max, 99);

    assert!(plan.toml.contains("skin_trust = false"));
    assert!(plan.toml.contains("bootstrap_at = \"30,200\""));
    assert!(!plan.toml.contains("high ="));
    for key in [
        "high",
        "reset_band",
        "quiet_hold",
        "skin_band_c",
        "ambient_c",
    ] {
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.contains("retired") && w.contains(key)),
            "retired {key}: {:?}",
            plan.warnings
        );
    }
    for key in [
        "interval",
        "socket",
        "heartbeat",
        "dry_run",
        "intent_file",
        "mode_file",
        "turbo_file",
        "custom",
    ] {
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.contains(key) && w.contains("not migrated")),
            "unknown {key}: {:?}",
            plan.warnings
        );
    }
    let parsed = Config::parse(&plan.toml).expect("generated TOML parses");
    assert_eq!(parsed, plan.config);
    assert_eq!(parsed.to_toml(), plan.toml);
}

#[test]
fn plan_fan_continuous_false_keeps_auto_and_warns_tuning() {
    let old = "[governor]\nfan_continuous = false\nfan_kp_pct_c = 7\nfan_target_c = 35\n";
    let plan = plan_migration(old, Path::new("/etc/sv.conf"));
    assert!(plan.errors.is_empty());
    assert_eq!(plan.config.fan, FanMode::Auto);
    assert_eq!(plan.config.fan_tuning.kp_pct_c, 6);
    assert_eq!(plan.config.fan_tuning.target_c, 34);
    assert_eq!(
        plan.warnings
            .iter()
            .filter(|w| w.contains("not migrated because fan_continuous is not true"))
            .count(),
        2
    );
    let no_flag = plan_migration("[governor]\nfan_kp_pct_c = 7\n", Path::new("/etc/sv.conf"));
    assert!(no_flag.errors.is_empty());
    assert_eq!(no_flag.config.fan, FanMode::Pi);
    assert!(no_flag.warnings.iter().any(|w| w.contains("fan_kp_pct_c")));
}

#[test]
fn plan_pl_modes_conflicts_and_invalid_fail_closed() {
    // pl_per_tier true -> auto; pl_watts -> manual 12.
    let p = plan_migration(
        "[governor]\npl_per_tier = true\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(p.errors.is_empty());
    assert_eq!(p.config.pl, PlMode::Auto);
    for w in [3u8, 12, 20] {
        let p = plan_migration(
            &format!("[governor]\npl_watts = {w}\n"),
            Path::new("/etc/sv.conf"),
        );
        assert!(p.errors.is_empty(), "{w}: {:?}", p.errors);
        assert_eq!(p.config.pl, PlMode::Manual(w));
        assert!(
            !p.config.vendor_perf,
            "manual PL must disable default vendor_perf"
        );
        assert!(p.toml.contains("vendor_perf = false"));
        let parsed = Config::parse(&p.toml).expect("manual parse");
        assert_eq!(parsed.pl, PlMode::Manual(w));
        assert_eq!(parsed, p.config);
    }
    // Conflict pl_per_tier + pl_watts -> error and no TOML bytes committed by apply.
    let p = plan_migration(
        "[governor]\npl_per_tier = true\npl_watts = 12\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(!p.errors.is_empty());
    assert!(p.errors.iter().any(|e| e.contains("mutually exclusive")));
    for bad in ["0", "2", "21", "255", "abc"] {
        let p = plan_migration(
            &format!("[governor]\npl_watts = {bad}\n"),
            Path::new("/etc/sv.conf"),
        );
        assert!(!p.errors.is_empty(), "bad pl_watts {bad}");
    }
    let p = plan_migration("[governor]\npl_watts = \n", Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty());
    assert!(p.warnings.iter().any(|w| w.contains("pl_watts is empty")));
    // vendor_perf requires pl_per_tier=true and no pl_watts.
    let p = plan_migration(
        "[governor]\nvendor_perf = true\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(
        p.errors
            .iter()
            .any(|e| e.contains("vendor_perf=true requires"))
    );
    let p = plan_migration(
        "[governor]\nvendor_perf = true\npl_per_tier = true\npl_watts = 15\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(!p.errors.is_empty());
    let p = plan_migration(
        "[governor]\npl_per_tier = true\nvendor_perf = true\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(p.config.vendor_perf);
    assert_eq!(p.config.pl, PlMode::Auto);
    let parsed = Config::parse(&p.toml).expect("vendor parse");
    assert_eq!(parsed, p.config);
    for (line, needle) in [
        ("vendor_min_busy_pct = 101", "out of range"),
        ("vendor_min_busy_pct = -1", "out of range"),
        ("vendor_vr_fallback_c = 0", "out of range"),
        ("vendor_vr_fallback_c = abc", "out of range"),
        ("fan_continuous = maybe", "true/false"),
        ("pl_per_tier = 1", "true/false"),
    ] {
        let p = plan_migration(
            &format!("[governor]\npl_per_tier = true\n{line}\n"),
            Path::new("/etc/sv.conf"),
        );
        assert!(
            p.errors.iter().any(|e| e.contains(needle)),
            "{line}: {:?}",
            p.errors
        );
    }
}

#[test]
fn plan_timers_bootstrap_skin_gate_and_roundtrip() {
    let old = r#"
[governor]
low = 41
gap_reset = 2
reassert_cool = 5
reassert_quiet = 6
bootstrap_at = 15, 90
pl_reassert = 7
pl_step_interval = 8
skin_gate_c =
skin_gate_hyst_c = 0
die_reflex_c = 90
"#;
    let p = plan_migration(old, Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.config.low, 41);
    assert_eq!(p.config.gap_reset, 2);
    assert_eq!(p.config.reassert_cool, 5);
    assert_eq!(p.config.reassert_quiet, 6);
    assert_eq!(p.config.bootstrap_at, vec![15, 90]);
    assert_eq!(p.config.pl_reassert, 7);
    assert_eq!(p.config.pl_step_interval, 8);
    assert_eq!(p.config.skin_gate_c, None);
    assert_eq!(p.config.skin_gate_hyst_c, 0);
    assert_eq!(p.config.die_reflex_c, 90);
    assert!(p.toml.contains("skin_gate_c = \"off\""));
    assert!(p.toml.contains("bootstrap_at = \"15,90\""));
    let parsed = Config::parse(&p.toml).expect("parse");
    assert_eq!(parsed, p.config);
    assert_eq!(parsed.to_toml(), p.toml);

    let p = plan_migration("[governor]\nskin_gate_c = off\n", Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty());
    assert_eq!(p.config.skin_gate_c, None);
    let p = plan_migration("[governor]\nskin_gate_c = 45\n", Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty());
    assert_eq!(p.config.skin_gate_c, Some(45));
    let p = plan_migration("[governor]\nskin_gate_c = hot\n", Path::new("/etc/sv.conf"));
    assert!(!p.errors.is_empty());
    // bootstrap blank disables; non-ascending/duplicate/out-of-range fail.
    let p = plan_migration("[governor]\nbootstrap_at =\n", Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty());
    assert!(p.config.bootstrap_at.is_empty());
    assert!(p.toml.contains("bootstrap_at = \"\""));
    assert_eq!(
        Config::parse(&p.toml).expect("empty boot").bootstrap_at,
        Vec::<u64>::new()
    );
    for bad in ["180, 45", "45, 45", "0, 45", "45, 3601", "x"] {
        let p = plan_migration(
            &format!("[governor]\nbootstrap_at = {bad}\n"),
            Path::new("/etc/sv.conf"),
        );
        assert!(!p.errors.is_empty(), "bootstrap {bad}");
    }
    // Invalid timer values fail closed.
    for bad in [
        "low = 0",
        "low = 61",
        "gap_reset = 0",
        "reassert_cool = 0",
        "skin_gate_hyst_c = -1",
        "die_reflex_c = 0",
    ] {
        let p = plan_migration(&format!("[governor]\n{bad}\n"), Path::new("/etc/sv.conf"));
        assert!(!p.errors.is_empty(), "{bad}");
    }
}

#[test]
fn plan_defaultish_output_roundtrips_and_keeps_systemd_config_compat() {
    let old = "[governor]\nlow = 40\ngap_reset = 30\nreassert_cool = 300\nreassert_quiet = 1800\nbootstrap_at = 45, 180\npl_per_tier = true\nfan_continuous = true\nskin_trust = true\nskin_gate_c = 42\nskin_gate_hyst_c = 3\ndie_reflex_c = 92\n";
    let p = plan_migration(old, Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(p.warnings.is_empty(), "no unknown keys: {:?}", p.warnings);
    assert_eq!(p.config.fan, FanMode::Pi);
    // Non-default fan mode is emitted; all defaults omitted.
    let cfg = Config::parse(&p.toml).expect("parse");
    assert_eq!(cfg, p.config);
    assert_eq!(cfg.to_toml(), p.toml);
    // Default config output must still equal systemd/config.toml byte for byte.
    let shipped = include_str!("../../systemd/config.toml");
    assert_eq!(Config::default().to_toml(), shipped);
    // And default old knobs (fan_continuous omitted/false, defaults) roundtrip to default TOML.
    let p2 = plan_migration("[governor]\nlow = 40\n", Path::new("/etc/sv.conf"));
    assert!(p2.errors.is_empty());
    assert!(!p2.config.vendor_perf);
    assert_eq!(p2.toml, shipped);
}

#[test]
fn old_machine_fixture_migrates_preserving_explicit_vendor_true() {
    let old = include_str!("fixtures/old-machine-sv.conf");
    assert_eq!(old.len(), 12494);
    assert!(old.contains("pl_per_tier = true"));
    assert!(old.contains("fan_continuous = true"));
    assert!(old.contains("vendor_perf = true"));
    assert!(old.contains("vendor_vr_fallback_c = 55"));
    assert!(!old.contains("\nskin_trust"));
    let plan = plan_migration(old, Path::new("/etc/sv.conf"));
    assert!(plan.errors.is_empty(), "{:?}", plan.errors);
    let d = Config::default();
    assert_eq!(plan.config.fan, FanMode::Pi);
    assert_eq!(plan.config.pl, PlMode::Auto);
    assert!(plan.config.vendor_perf);
    assert!(plan.config.skin_trust);
    assert_eq!(plan.config.vendor_vr_fallback_c, 55);
    assert_eq!(plan.config.vendor_min_busy_pct, 50);
    assert_eq!(plan.config.fan_tuning, d.fan_tuning);
    let expected = Config {
        vendor_perf: true, // explicit in the old fixture; new default is false
        ..Config::default()
    };
    assert_eq!(plan.config, expected);
    let shipped = include_str!("../../systemd/config.toml");
    assert!(!d.vendor_perf);
    assert_eq!(d.to_toml(), shipped);
    assert_eq!(plan.toml, expected.to_toml());
    assert_ne!(plan.toml, shipped);
    let parsed = Config::parse(&plan.toml).expect("generated TOML parses");
    assert_eq!(parsed, expected);
    assert_eq!(parsed.to_toml(), plan.toml);
    let mut extra: Vec<String> = plan.warnings.clone();
    extra.sort();
    assert_eq!(extra.len(), 3, "{extra:?}");
    for key in ["interval", "socket", "dry_run"] {
        assert!(
            plan.warnings.iter().any(|w| w.contains(key)),
            "{key}: {:?}",
            plan.warnings
        );
    }
    assert!(plan.warnings.iter().all(|w| w.contains("no equivalent")));
}

#[test]
fn explicit_vendor_false_preserved_and_missing_defaults_false() {
    let old = "[governor]\npl_per_tier = true\nfan_continuous = true\nvendor_perf = false\n";
    let p = plan_migration(old, Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(!p.config.vendor_perf);
    assert_eq!(p.config.fan, FanMode::Pi);
    assert!(p.toml.contains("vendor_perf = false"));
    let parsed = Config::parse(&p.toml).expect("explicit false parses");
    assert!(!parsed.vendor_perf);
    assert_eq!(parsed, p.config);
    let p = plan_migration(
        "[governor]\npl_per_tier = true\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(!p.config.vendor_perf);
    assert!(p.toml.contains("vendor_perf = false"));
    // Explicit vendor_perf=true with pl_per_tier=true is still preserved.
    let p = plan_migration(
        "[governor]\npl_per_tier = true\nvendor_perf = true\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(p.config.vendor_perf);
    assert!(p.toml.contains("vendor_perf = true"));
    // Explicit vendor_perf=true with manual PL (with or without pl_per_tier) still fails.
    for old in [
        "[governor]\npl_watts = 12\nvendor_perf = true\n",
        "[governor]\npl_per_tier = true\npl_watts = 12\nvendor_perf = true\n",
    ] {
        let p = plan_migration(old, Path::new("/etc/sv.conf"));
        assert!(!p.errors.is_empty(), "{old}: {:?}", p.errors);
    }
    // Manual PL without explicit vendor_perf stays valid with vendor_perf=false.
    let p = plan_migration("[governor]\npl_watts = 12\n", Path::new("/etc/sv.conf"));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.config.pl, PlMode::Manual(12));
    assert!(!p.config.vendor_perf);
    assert_eq!(Config::parse(&p.toml).expect("manual parse"), p.config);
}

#[test]
fn migrate_apply_dry_run_backup_target_and_failure_semantics() {
    let (dir, paths) = tmp_paths("migrate-apply");
    let old = write_old(
        &dir,
        "[governor]\npl_per_tier = true\nfan_continuous = true\nhigh = 50\n",
    );
    let old_bytes = fs::read(&old).expect("old bytes");
    let new = paths.config.clone();
    let new_path = Path::new(&new);
    let backup = Path::new(&paths.tier_file).with_file_name("sv.conf.bak");
    assert_eq!(backup_path_for(&old), backup);

    // Old missing -> no-op.
    let missing = migrate(Path::new(&dir.join("missing.conf")), new_path, false).expect("noop");
    assert_eq!(
        missing,
        MigrationOutcome {
            applied: false,
            dry_run: false,
            noop: true,
            backup_written: false,
            new_written: false,
            plan: None,
        }
    );
    assert!(!new_path.exists());

    // Dry-run: never creates target or backup, old untouched, plan/warnings returned.
    let dry = migrate(&old, new_path, true).expect("dry");
    assert!(!dry.applied && dry.dry_run && !dry.noop);
    assert!(!dry.backup_written && !dry.new_written);
    let plan = dry.plan.as_ref().expect("plan");
    assert!(plan.warnings.iter().any(|w| w.contains("high")));
    assert!(!new_path.exists());
    assert!(!backup.exists());
    assert_eq!(fs::read(&old).expect("old unchanged"), old_bytes);

    // Target exists -> refuse, no backup created, target untouched.
    fs::write(new_path, "existing\n").expect("existing target");
    let err = migrate(&old, new_path, false).expect_err("target exists");
    assert!(matches!(err, MigrationError::TargetExists(_)), "{err}");
    assert!(err.to_string().contains("existing target"));
    assert!(!backup.exists());
    assert_eq!(
        fs::read_to_string(new_path).expect("target untouched"),
        "existing\n"
    );
    fs::remove_file(new_path).expect("remove target");

    // Invalid old -> plan errors fail closed, no backup/target.
    let bad = dir.join("bad.conf");
    fs::write(&bad, "[governor]\npl_per_tier = true\npl_watts = 12\n").expect("bad old");
    let err = migrate(&bad, new_path, false).expect_err("invalid plan");
    assert!(matches!(err, MigrationError::Plan(_)), "{err}");
    assert!(!backup.exists());
    assert!(!new_path.exists());

    // Backup exists with different bytes -> refuse, no target, backup preserved.
    fs::write(&backup, "older backup\n").expect("other backup");
    let err = migrate(&old, new_path, false).expect_err("backup conflict");
    assert!(matches!(err, MigrationError::BackupConflict(_)), "{err}");
    assert!(!new_path.exists());
    assert_eq!(
        fs::read_to_string(&backup).expect("backup"),
        "older backup\n"
    );
    fs::remove_file(&backup).expect("remove backup");

    // Successful apply: backup original bytes 0644, old file preserved, new TOML 0644 parseable.
    fs::set_permissions(&old, fs::Permissions::from_mode(0o600)).expect("chmod old");
    let out = migrate(&old, new_path, false).expect("apply");
    assert!(out.applied && !out.dry_run && !out.noop);
    assert!(out.backup_written && out.new_written);
    assert_eq!(fs::read(&old).expect("old preserved"), old_bytes);
    assert_eq!(fs::read(&backup).expect("backup bytes"), old_bytes);
    let old_mode = fs::metadata(&old).expect("old meta").permissions().mode() & 0o777;
    let backup_mode = fs::metadata(&backup)
        .expect("backup meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(backup_mode, old_mode, "backup preserves old permissions");
    assert_eq!(backup_mode, 0o600);
    let new_mode = fs::metadata(new_path)
        .expect("new meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(new_mode, 0o644);
    let parsed = Config::load(new_path).expect("load migrated");
    assert_eq!(parsed.fan, FanMode::Pi);
    assert_eq!(parsed.pl, PlMode::Auto);
    let _ = TierIntent::Auto;

    // Existing backup with SAME bytes is allowed, target still refused if present.
    let dir2 = dir.join("second");
    fs::create_dir_all(&dir2).expect("dir2");
    let old2 = write_old(&dir2, "[governor]\npl_watts = 12\n");
    let old2_bytes = fs::read(&old2).expect("old2");
    let backup2 = dir2.join("sv.conf.bak");
    fs::write(&backup2, &old2_bytes).expect("same backup");
    let new2 = dir2.join("config.toml");
    let out2 = migrate(&old2, &new2, false).expect("same backup allowed");
    assert!(out2.applied && !out2.backup_written && out2.new_written);
    assert!(
        fs::read_to_string(&new2)
            .expect("new2")
            .contains("watts = 12")
    );
    assert_eq!(fs::read(&backup2).expect("backup2 same"), old2_bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan_pl_per_tier_false_with_watts_reports_fixed_manual_mapping() {
    let p = plan_migration(
        "[governor]\npl_per_tier = false\npl_watts = 12\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.config.pl, PlMode::Manual(12));
    assert!(
        p.warnings
            .iter()
            .any(|w| w.contains("fixed pl_watts kept as manual PL")),
        "{:?}",
        p.warnings
    );
    assert!(
        !p.warnings
            .iter()
            .any(|w| w.contains("keeping default auto")),
        "{:?}",
        p.warnings
    );

    let off = plan_migration(
        "[governor]\npl_per_tier = false\n",
        Path::new("/etc/sv.conf"),
    );
    assert!(off.errors.is_empty());
    assert_eq!(off.config.pl, PlMode::Auto);
    assert!(
        off.warnings
            .iter()
            .any(|w| w.contains("keeping default auto")),
        "{:?}",
        off.warnings
    );
}
