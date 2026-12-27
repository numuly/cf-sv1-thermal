mod common;
use common::*;
use std::fs;
use sv::cli::{COMMANDS, execute, overview_follow_with};
use sv::config::Config;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn overview_follow_injected_clock_output_and_frames() {
    let (dir, paths) = tmp_paths("p3-follow");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let mut sleeps: Vec<u64> = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    {
        let mut sleep = |secs: u64| sleeps.push(secs);
        let mut emit = |block: &str| blocks.push(block.to_string());
        overview_follow_with(&mut backend, &paths, 5, 3, &mut sleep, &mut emit)
            .expect("follow frames");
    }
    assert_eq!(blocks.len(), 3);
    assert_eq!(sleeps, vec![5, 5]);
    for block in &blocks {
        assert!(block.contains("details:"), "{block}");
        assert!(!block.contains('\r'), "no carriage returns: {block:?}");
        assert!(!block.contains('\u{1b}'), "no escape sequences: {block:?}");
        assert!(block.ends_with('\n'));
    }
    let mut noop_sleep = |_: u64| {};
    let mut noop_emit = |_: &str| {};
    assert!(
        overview_follow_with(&mut backend, &paths, 0, 1, &mut noop_sleep, &mut noop_emit).is_err()
    );
    assert!(
        overview_follow_with(
            &mut backend,
            &paths,
            3601,
            1,
            &mut noop_sleep,
            &mut noop_emit
        )
        .is_err()
    );
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["overview", "--follow", "--interval", "0"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("interval"));
    let r = execute(
        &args(&["overview", "--follow", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let _ = fs::remove_dir_all(&dir);
}

fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).expect("read dir") {
        let entry = entry.expect("entry");
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn static_single_systemctl_command_and_default_config() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect_rs(&root.join("src"), &mut files);
    collect_rs(&root.join("tests"), &mut files);
    let needle = concat!("Command", "::new");
    let mut command_hits = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("read rs");
        for (i, line) in text.lines().enumerate() {
            if line.contains(needle) {
                command_hits.push(format!("{}:{}:{}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert_eq!(command_hits.len(), 1, "{command_hits:?}");
    assert!(
        command_hits[0].contains("src/service.rs:"),
        "{command_hits:?}"
    );
    assert!(command_hits[0].contains(concat!("Command", "::new(\"systemctl\")")));
    let manifest = fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    assert!(!manifest.contains("[dependencies]"));
    let config_toml = fs::read_to_string(
        root.parent()
            .expect("repo root")
            .join("systemd/config.toml"),
    )
    .expect("systemd config");
    assert_eq!(Config::default().to_toml(), config_toml);
    assert!(COMMANDS.iter().any(|c| c.name == "overview"));
}
