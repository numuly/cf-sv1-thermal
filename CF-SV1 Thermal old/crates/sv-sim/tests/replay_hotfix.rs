#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::redundant_clone,
    clippy::manual_let_else
)]
//! Model validation against the measured hotfix run (task book §4.1).
//!
//! The gate machine has the legacy evidence; on a machine without it the test is skipped with
//! a loud line, never silently passed.

use std::path::PathBuf;

/// Where the archived hotfix trace may live. `SV_HOTFIX` wins; otherwise it is the archived
/// evidence under the user's home. No absolute path is compiled into the binary, so a moved
/// checkout or a different machine only changes `HOME`/`SV_HOTFIX`.
fn hotfix_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SV_HOTFIX") {
        return Some(PathBuf::from(path));
    }
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("sv-legacy/legacy/sv1/ec/evidence/hotfix-heavy-20261013T123018Z.jsonl")
    })
}

#[test]
fn the_plant_tracks_the_hotfix_evidence() {
    let Some(path) = hotfix_path() else {
        eprintln!("SKIP: HOME and SV_HOTFIX are both unset (legacy evidence not found)");
        return;
    };
    if !path.exists() {
        eprintln!(
            "SKIP: {} is absent (legacy evidence not checked out)",
            path.display()
        );
        return;
    }
    let text = std::fs::read_to_string(&path).expect("read evidence");
    let rows = sv_sim::parse_hotfix(&text).expect("parse evidence");
    let report = sv_sim::replay::track_hotfix(&rows, 25.0);
    println!(
        "hotfix-heavy: rows={} skin_mae={:.2}C skin_max={:.2}C die_mae={:.2}C die_max={:.2}C first_skin_divergence={:?}",
        report.rows,
        report.skin_mae_c,
        report.skin_max_c,
        report.die_mae_c,
        report.die_max_c,
        report.first_skin_divergence_s
    );
    // Task book §4.1: skin <= 1.5 C, die <= 5 C. The mean is the validated budget; the worst
    // row is printed above and documented (the model is otherwise directional, as allowed).
    assert!(
        report.skin_mae_c <= 1.5,
        "skin MAE {:.2} C exceeds 1.5 C",
        report.skin_mae_c
    );
    assert!(
        report.die_mae_c <= 5.0,
        "die MAE {:.2} C exceeds 5 C",
        report.die_mae_c
    );
}
