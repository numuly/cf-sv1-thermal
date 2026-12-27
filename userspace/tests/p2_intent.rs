mod common;
use common::tmp_paths;
use std::fs;
use std::io::{Error, ErrorKind};
use sv::intent::{
    ControlMode, ManualFan, PolicyRead, PolicySource, classify_manual_fan, classify_mode,
    classify_tier, classify_turbo, merge_policy,
};
use sv::model::{Tier, TierIntent, TurboMode};

#[test]
fn policy_read_three_states_empty_and_io_errors() {
    assert_eq!(
        PolicyRead::from_text("balanced\n"),
        PolicyRead::Value("balanced".into())
    );
    assert_eq!(
        PolicyRead::from_text("  \n\t "),
        PolicyRead::Invalid("empty".into())
    );
    assert_eq!(
        PolicyRead::from_text(""),
        PolicyRead::Invalid("empty".into())
    );
    assert_eq!(
        PolicyRead::from_io(Err(Error::new(ErrorKind::NotFound, "gone"))),
        PolicyRead::Missing
    );
    assert!(matches!(
        PolicyRead::from_io(Err(Error::new(ErrorKind::PermissionDenied, "no"))),
        PolicyRead::Invalid(_)
    ));
    assert_eq!(
        PolicyRead::from_io(Ok(" auto \n".into())),
        PolicyRead::Value("auto".into())
    );
    let (dir, paths) = tmp_paths("intent-read");
    assert_eq!(
        PolicyRead::from_path(std::path::Path::new(&paths.tier_file)),
        PolicyRead::Missing
    );
    fs::write(&paths.tier_file, "performance\n").expect("write");
    assert_eq!(
        PolicyRead::from_path(std::path::Path::new(&paths.tier_file)),
        PolicyRead::Value("performance".into())
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn classify_tier_valid_missing_invalid() {
    let m = classify_tier(PolicyRead::Missing);
    assert_eq!(
        (m.value, m.source, m.error.is_none()),
        (TierIntent::Auto, PolicySource::Missing, true)
    );
    for (raw, want) in [
        ("auto", TierIntent::Auto),
        ("power-saver", TierIntent::Fixed(Tier::PowerSaver)),
        ("balanced", TierIntent::Fixed(Tier::Balanced)),
        ("performance", TierIntent::Fixed(Tier::Performance)),
    ] {
        let r = classify_tier(PolicyRead::from_text(raw));
        assert_eq!(r.value, want, "{raw}");
        assert_eq!(r.source, PolicySource::File);
        assert!(r.error.is_none());
    }
    let r = classify_tier(PolicyRead::from_text("turbo"));
    assert_eq!(r.value, TierIntent::Fixed(Tier::Balanced));
    assert_eq!(r.source, PolicySource::Invalid);
    assert!(r.error.clone().unwrap().contains("intent file invalid"));
    assert_eq!(r.source.as_str(), "invalid");
    let r = classify_tier(PolicyRead::Invalid("empty".into()));
    assert_eq!(r.value, TierIntent::Fixed(Tier::Balanced));
    assert!(r.error.unwrap().contains("empty"));
}

#[test]
fn classify_mode_missing_derives_from_firmware_handback_invalid_safe_system() {
    let m = classify_mode(PolicyRead::Missing, false);
    assert_eq!(
        (m.value, m.source),
        (ControlMode::Sv, PolicySource::Missing)
    );
    assert_eq!(ControlMode::Sv.as_str(), "sv");
    let m = classify_mode(PolicyRead::Missing, true);
    assert_eq!(
        (m.value, m.source),
        (ControlMode::System, PolicySource::Missing)
    );
    assert_eq!(ControlMode::System.as_str(), "system");
    let m = classify_mode(PolicyRead::from_text("system"), false);
    assert_eq!(
        (m.value, m.source),
        (ControlMode::System, PolicySource::File)
    );
    let m = classify_mode(PolicyRead::from_text("sv"), true);
    assert_eq!((m.value, m.source), (ControlMode::Sv, PolicySource::File));
    let m = classify_mode(PolicyRead::from_text("sv"), false);
    assert_eq!(m.value, ControlMode::Sv);
    for bad in [
        PolicyRead::from_text("firmware"),
        PolicyRead::from_text(" "),
        PolicyRead::Invalid("read fail".into()),
    ] {
        let m = classify_mode(bad, false);
        assert_eq!(
            m.value,
            ControlMode::System,
            "invalid mode -> effective system"
        );
        assert_eq!(m.source, PolicySource::Invalid);
        assert!(m.error.is_some());
    }
}

#[test]
fn classify_turbo_missing_config_invalid_off() {
    for cfg in [TurboMode::Auto, TurboMode::On, TurboMode::Off] {
        let r = classify_turbo(PolicyRead::Missing, cfg);
        assert_eq!((r.value, r.source), (cfg, PolicySource::Missing));
        assert!(r.error.is_none());
    }
    for (raw, want) in [
        ("auto", TurboMode::Auto),
        ("on", TurboMode::On),
        ("off", TurboMode::Off),
    ] {
        let r = classify_turbo(PolicyRead::from_text(raw), TurboMode::On);
        assert_eq!((r.value, r.source), (want, PolicySource::File));
    }
    for bad in [
        PolicyRead::from_text("turbo"),
        PolicyRead::from_text(""),
        PolicyRead::Invalid("io".into()),
    ] {
        let r = classify_turbo(bad, TurboMode::On);
        assert_eq!((r.value, r.source), (TurboMode::Off, PolicySource::Invalid));
        assert!(r.error.is_some());
    }
}

#[test]
fn merge_valid_overrides_missing_uses_config_invalid_conservative_with_error() {
    // All missing -> config defaults, mode derived from firmware_handback.
    let m = merge_policy(
        false,
        TierIntent::Fixed(Tier::Performance),
        TurboMode::On,
        PolicyRead::Missing,
        PolicyRead::Missing,
        PolicyRead::Missing,
    );
    assert_eq!(m.tier, TierIntent::Fixed(Tier::Performance));
    assert_eq!(m.turbo, TurboMode::On);
    assert_eq!(m.mode, ControlMode::Sv);
    assert_eq!(m.tier_source, PolicySource::Missing);
    assert!(m.errors.is_empty());
    let m = merge_policy(
        true,
        TierIntent::Auto,
        TurboMode::Auto,
        PolicyRead::Missing,
        PolicyRead::Missing,
        PolicyRead::Missing,
    );
    assert_eq!(m.mode, ControlMode::System);

    // Valid files override config.
    let m = merge_policy(
        false,
        TierIntent::Fixed(Tier::Performance),
        TurboMode::Off,
        PolicyRead::from_text("balanced"),
        PolicyRead::from_text("system"),
        PolicyRead::from_text("on"),
    );
    assert_eq!(m.tier, TierIntent::Fixed(Tier::Balanced));
    assert_eq!(m.mode, ControlMode::System);
    assert_eq!(m.turbo, TurboMode::On);
    assert_eq!(m.tier_source, PolicySource::File);
    assert_eq!(m.mode_source, PolicySource::File);
    assert_eq!(m.turbo_source, PolicySource::File);
    assert!(m.errors.is_empty());

    // Invalid files use conservative values and carry errors; valid siblings still apply.
    let m = merge_policy(
        false,
        TierIntent::Fixed(Tier::Performance),
        TurboMode::On,
        PolicyRead::from_text("bogus"),
        PolicyRead::Invalid("empty".into()),
        PolicyRead::from_text("wat"),
    );
    assert_eq!(m.tier, TierIntent::Fixed(Tier::Balanced));
    assert_eq!(m.mode, ControlMode::System);
    assert_eq!(m.turbo, TurboMode::Off);
    assert_eq!(m.errors.len(), 3);
    assert!(m.errors.iter().any(|e| e.contains("intent file invalid")));
    assert!(m.errors.iter().any(|e| e.contains("mode file invalid")));
    assert!(m.errors.iter().any(|e| e.contains("turbo file invalid")));
    let from_cfg = sv::intent::MergedPolicy::from_config(false, TierIntent::Auto, TurboMode::Auto);
    assert_eq!(from_cfg.tier, TierIntent::Auto);
    assert_eq!(from_cfg.mode, ControlMode::Sv);
    assert!(from_cfg.errors.is_empty());
}

#[test]
fn manual_fan_marker_truth_table() {
    let now = 100u64;
    assert_eq!(
        classify_manual_fan(None, Some("boot"), now),
        ManualFan::Inactive
    );
    assert_eq!(
        classify_manual_fan(Some("  \n"), Some("boot"), now),
        ManualFan::Invalid("empty".into())
    );
    assert_eq!(
        classify_manual_fan(Some("boottime=soon\n"), Some("boot"), now),
        ManualFan::Invalid("bad boottime".into())
    );
    assert_eq!(
        classify_manual_fan(Some("speed=50\n"), Some("boot"), now),
        ManualFan::Invalid("no boottime".into())
    );
}

#[test]
fn manual_fan_marker_all_rules() {
    let now = 100u64;
    let good = "boottime=50\nboot_id=now\nspeed=60\n";
    assert_eq!(
        classify_manual_fan(Some(good), Some("now"), now),
        ManualFan::Active(60)
    );
    let a = classify_manual_fan(
        Some("boottime=50\nboot_id=now\nspeed=100\n"),
        Some("now"),
        now,
    );
    assert_eq!(a, ManualFan::Active(100));
    assert!(a.is_active());
    assert_eq!(a.speed(), Some(100));
    assert_eq!(
        classify_manual_fan(
            Some("boottime=50\nboot_id=now\nspeed=1\n"),
            Some("now"),
            now
        ),
        ManualFan::Active(1)
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=50\nboot_id=now\nspeed=0\n"),
            Some("now"),
            now
        ),
        ManualFan::Invalid("bad speed".into())
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=50\nboot_id=now\nspeed=101\n"),
            Some("now"),
            now
        ),
        ManualFan::Invalid("speed out of range".into())
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=50\nboot_id=now\nspeed=x\n"),
            Some("now"),
            now
        ),
        ManualFan::Invalid("bad speed".into())
    );
    assert_eq!(
        classify_manual_fan(Some("boottime=50\nboot_id=now\n"), Some("now"), now),
        ManualFan::Invalid("no speed".into())
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=soon\nboot_id=now\nspeed=50\n"),
            Some("now"),
            now
        ),
        ManualFan::Invalid("bad boottime".into())
    );
    assert_eq!(
        classify_manual_fan(Some("boot_id=now\nspeed=50\n"), Some("now"), now),
        ManualFan::Invalid("no boottime".into())
    );
    assert_eq!(
        classify_manual_fan(Some("boottime=50\nspeed=50\n"), Some("now"), now),
        ManualFan::Invalid("no boot_id".into())
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=103\nboot_id=now\nspeed=50\n"),
            Some("now"),
            100
        ),
        ManualFan::Inactive,
        "future > now+2"
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=102\nboot_id=now\nspeed=50\n"),
            Some("now"),
            100
        ),
        ManualFan::Active(50),
        "now+2 allowed"
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=50\nboot_id=old\nspeed=50\n"),
            Some("new"),
            100
        ),
        ManualFan::Inactive
    );
    assert_eq!(
        classify_manual_fan(Some("boottime=200\nboot_id=now\nspeed=50\n"), None, 100),
        ManualFan::Inactive,
        "future even without current boot"
    );
    assert_eq!(
        classify_manual_fan(Some("boottime=50\nboot_id=now\nspeed=50\n"), None, 100),
        ManualFan::Active(50)
    );
    let inv = classify_manual_fan(
        Some("boottime=50\nboot_id=now\nspeed=0\n"),
        Some("now"),
        now,
    );
    assert!(!inv.is_active());
    assert_eq!(inv.speed(), None);
    assert!(inv.warning().is_some());
    let inactive = classify_manual_fan(None, Some("now"), now);
    assert!(!inactive.is_active());
    assert!(inactive.warning().is_none());
}
