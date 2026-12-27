mod common;
use common::*;
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use sv::backend::Paths;
use sv::cli::execute;
use sv::config::Config;
use sv::json::Json;
use sv::menu::run_menu_with_as;
use sv::model::PlMode;
use sv::service::ServiceRunner;

struct NoCallRunner {
    calls: Vec<Vec<String>>,
}
impl NoCallRunner {
    fn new() -> Self {
        Self { calls: Vec::new() }
    }
}
impl ServiceRunner for NoCallRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String> {
        self.calls
            .push(args.iter().map(|s| s.to_string()).collect());
        Err("menu tests must not call service runner".to_string())
    }
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}
fn counting_reload(
    state: Rc<RefCell<MockState>>,
    paths: Paths,
) -> (Rc<Cell<usize>>, impl FnMut() -> Result<(), String>) {
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    let reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        let text = fs::read_to_string(&paths.config).map_err(|e| e.to_string())?;
        state.borrow_mut().files.insert(paths.config.clone(), text);
        Ok(())
    };
    (count, reload)
}
fn seed_proc(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.files.insert("/proc/uptime".into(), "123.9 0.0\n".into());
    s.files.insert(
        "/proc/sys/kernel/random/boot_id".into(),
        "boot-menu\n".into(),
    );
}

#[test]
fn menu_main_path_operations_invalid_input_and_quit() {
    let (dir, paths) = tmp_paths("p3-menu");
    let (mut backend, state) = mock_base();
    let cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    install_config(&state, &paths, &cfg);
    fs::write(
        &paths.state,
        "{\"schema_version\":1,\"phase\":\"managed\"}\n",
    )
    .expect("write state");
    seed_proc(&state);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = NoCallRunner::new();
    let script = "\
overview
status
doctor
tier performance
fan-profile quiet
fan-speed 55
pl 12
firmware on
turbo on
preset cool
bogus input here
?
restore
quit
";
    let mut output: Vec<u8> = Vec::new();
    let result = run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        script.as_bytes(),
        &mut output,
    );
    assert!(result.is_ok());
    let text = String::from_utf8(output).expect("utf8 output");
    assert!(text.contains("sv menu"), "{text}");
    assert!(text.contains("control=sv"), "{text}");
    assert!(text.contains("healthy: true"), "{text}");
    assert!(
        text.contains("unknown or invalid input: 'bogus input here'"),
        "{text}"
    );
    assert!(text.contains("commands:"), "{text}");
    assert!(text.contains("restored defaults"), "{text}");
    assert!(text.matches("sv> ").count() >= 14, "prompts: {text}");
    assert!(runner.calls.is_empty());
    assert_eq!(reloads.get(), 7, "writes reload: {text}");
    let cfg = Config::load(&paths.config).expect("cfg");
    assert!(cfg.firmware_handback);
    assert_eq!(cfg.tier, sv::model::TierIntent::Auto);
    assert_eq!(cfg.fan, sv::model::FanMode::Pi);
    assert_eq!(cfg.pl, PlMode::Auto);
    assert_eq!(cfg.turbo, sv::model::TurboMode::Auto);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.tier_file)
            .cloned()
            .as_deref(),
        Some("auto\n")
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.mode_file)
            .cloned()
            .as_deref(),
        Some("system\n")
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.turbo_file)
            .cloned()
            .as_deref(),
        Some("auto\n")
    );
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    cleanup(&dir);
}

#[test]
fn menu_fan_speed_marker_and_release() {
    let (dir, paths) = tmp_paths("p3-menu-fan");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = NoCallRunner::new();
    let mut output = Vec::new();
    let script = "fan-speed 55\nfan-profile list\nquit\n";
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        script.as_bytes(),
        &mut output,
    )
    .expect("menu");
    let marker = state
        .borrow()
        .files
        .get(&paths.manual_fan_file)
        .cloned()
        .expect("marker");
    assert_eq!(marker, "boottime=123\nboot_id=boot-menu\nspeed=55\n");
    assert_eq!(reloads.get(), 0);
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.contains("profiles:"), "{text}");
    assert!(
        text.contains("manual-fan marker written speed=55"),
        "{text}"
    );
    assert!(runner.calls.is_empty());

    let mut output = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        "fan-speed 0\nquit\n".as_bytes(),
        &mut output,
    )
    .expect("menu release");
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    assert!(state.borrow().removed.contains(&paths.manual_fan_file));
    assert_eq!(reloads.get(), 0);
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.contains("manual-fan marker removed"), "{text}");
    cleanup(&dir);
}

#[test]
fn menu_dry_run_zero_writes_and_eof_noop() {
    let (dir, paths) = tmp_paths("p3-menu-dry");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = NoCallRunner::new();
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let script = "\
tier performance
fan-profile cool
fan-speed 50
pl 12
firmware on
turbo on
preset max
restore
quit
";
    let mut output = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        true,
        true,
        script.as_bytes(),
        &mut output,
    )
    .expect("dry menu");
    assert_eq!(reloads.get(), 0);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert!(!state.borrow().files.contains_key(&paths.tier_file));
    assert!(!state.borrow().files.contains_key(&paths.mode_file));
    assert!(!state.borrow().files.contains_key(&paths.turbo_file));
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.contains("dry-run"), "{text}");

    // Empty input (EOF/non-TTY) exits 0 without writing anything.
    let mut output = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        &b""[..],
        &mut output,
    )
    .expect("eof menu");
    assert_eq!(reloads.get(), 0);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert!(!state.borrow().files.contains_key(&paths.tier_file));
    assert!(state.borrow().removed.is_empty());
    assert!(runner.calls.is_empty());
    // EOF after one valid operation exits 0 and keeps that single write.
    let mut output = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        &b"tier balanced\n"[..],
        &mut output,
    )
    .expect("one line eof");
    assert_eq!(reloads.get(), 1);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").tier,
        sv::model::TierIntent::Fixed(sv::model::Tier::Balanced)
    );
    cleanup(&dir);
}

#[test]
fn menu_listed_in_help_completions_and_unknown_does_not_panic() {
    let (dir, paths) = tmp_paths("p3-menu-help");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let mut reload = || Ok::<(), String>(());
    let r = execute(&args(&["help"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("menu"));
    let r = execute(&args(&["help", "menu"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("sv menu"));
    for shell in sv::completions::SHELL_NAMES {
        let r = execute(
            &args(&["completions", shell]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 0);
        assert!(r.stdout.contains("menu"));
    }
    // Invalid menu operation lines only re-prompt (EOF keeps exit 0, no write).
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = NoCallRunner::new();
    let mut output = Vec::new();
    let res = run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false, true,
        &b"?\ntier\npl\nbogus input here\npl 2 2\nmode maybe\nturbo on extra\nfan-speed nope\nquit\n"[..],
        &mut output,
    );
    assert!(res.is_ok());
    assert_eq!(reloads.get(), 0);
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.contains("commands:"), "{text}");
    assert!(text.contains("config: mode="), "{text}");
    assert!(
        text.matches("unknown or invalid input").count() >= 2,
        "{text}"
    );
    assert!(text.contains("error:"), "{text}");
    assert!(runner.calls.is_empty());
    let _ = Json::Null;
    cleanup(&dir);
}
