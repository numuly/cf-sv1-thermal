mod common;
use common::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use sv::backend::Paths;
use sv::config::Config;
use sv::menu::{
    DEFAULT_COLS, IDLE_EXIT_NOTE, MENU_HEIGHT, MENU_IDLE_TICKS, MIN_COLS, REFRESH_S,
    RESTORE_CURSOR, RESTORE_CURSOR as RESTORE, RICH_PROMPT, SAVE_CURSOR, TRAY_UNAVAILABLE,
    display_width, physical_height, process_is_root, read_view, run_ui, spawn_stdin, wait_event,
};
use sv::service::ServiceRunner;

fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}

fn seed_proc(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.files.insert("/proc/uptime".into(), "123.9 0.0\n".into());
    s.files.insert(
        "/proc/sys/kernel/random/boot_id".into(),
        "boot-menu\n".into(),
    );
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

struct RecordingRunner {
    calls: Vec<Vec<String>>,
}
impl RecordingRunner {
    fn new() -> Self {
        Self { calls: Vec::new() }
    }
}
impl ServiceRunner for RecordingRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String> {
        self.calls
            .push(args.iter().map(|s| s.to_string()).collect());
        if args.first() == Some(&"is-enabled") {
            Ok("enabled".to_string())
        } else {
            Ok(String::new())
        }
    }
}

fn options(in_place: bool, is_root: bool, idle_ticks: u64) -> sv::menu::UiOptions {
    sv::menu::UiOptions {
        in_place,
        tick: Duration::from_secs(REFRESH_S),
        idle_ticks,
        is_root,
        color: false,
    }
}

fn events_of(keys: &str) -> Vec<sv::menu::Event> {
    keys.lines()
        .map(|line| sv::menu::Event::Line(line.to_string()))
        .chain(std::iter::once(sv::menu::Event::Eof))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn run_ui_custom<F, R, C, N>(
    backend: &mut MockBackend,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    opts: &sv::menu::UiOptions,
    cols: C,
    next: N,
) -> String
where
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
    C: FnMut() -> usize,
    N: FnMut() -> sv::menu::Event,
{
    let mut out = Vec::new();
    run_ui(
        backend, paths, reload, runner, dry_run, &mut out, opts, cols, next,
    )
    .expect("ui");
    String::from_utf8(out).expect("utf8")
}

#[allow(clippy::too_many_arguments)]
fn run_ui_events<F, R>(
    backend: &mut MockBackend,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    opts: &sv::menu::UiOptions,
    widths: Vec<usize>,
    events: Vec<sv::menu::Event>,
) -> String
where
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
{
    let mut queue: VecDeque<usize> = widths.into_iter().collect();
    let mut last = DEFAULT_COLS;
    let cols = move || {
        if let Some(value) = queue.pop_front() {
            last = value;
        }
        last
    };
    let mut iter = events.into_iter();
    let next = move || iter.next().unwrap_or(sv::menu::Event::Eof);
    run_ui_custom(backend, paths, reload, runner, dry_run, opts, cols, next)
}

#[allow(clippy::type_complexity)]
fn setup(
    tag: &str,
) -> (
    PathBuf,
    Paths,
    MockBackend,
    Rc<RefCell<MockState>>,
    Rc<Cell<usize>>,
    Box<dyn FnMut() -> Result<(), String>>,
    RecordingRunner,
) {
    let (dir, paths) = tmp_paths(tag);
    let (backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (reloads, reload) = counting_reload(state.clone(), paths.clone());
    (
        dir,
        paths,
        backend,
        state,
        reloads,
        Box::new(reload),
        RecordingRunner::new(),
    )
}

#[test]
fn first_frame_uses_esc7_has_fixed_menu_height_and_trailing_newline() {
    let (dir, paths, mut backend, state, _reloads, mut reload, mut runner) = setup("rich-first");
    let _ = state;
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        vec![sv::menu::Event::Eof],
    );
    assert!(out.starts_with(SAVE_CURSOR), "{out:?}");
    assert_eq!(out.matches(SAVE_CURSOR).count(), 1, "{out:?}");
    assert_eq!(out.matches('\n').count(), MENU_HEIGHT + 1, "{out:?}");
    assert!(out.trim_end_matches('\n').ends_with(RICH_PROMPT), "{out:?}");
    assert!(!out.contains(RESTORE_CURSOR), "{out:?}");
    assert!(!out.contains("\x1b["), "only ESC7 on first frame: {out:?}");
    assert!(out.contains("[1] auto"), "{out:?}");
    assert!(out.contains("[d] details"), "{out:?}");
    assert!(out.ends_with('\n'), "{out:?}");
    cleanup(&dir);
}

#[test]
fn unchanged_timeout_writes_nothing_and_changed_timeout_rewrites_only_changed_row() {
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-diff");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80, 80],
        vec![sv::menu::Event::Timeout, sv::menu::Event::Eof],
    );
    assert_eq!(out.matches(SAVE_CURSOR).count(), 1, "{out:?}");
    assert!(
        !out.contains("\x1b[13F"),
        "unchanged refresh emits no bytes: {out:?}"
    );
    assert!(!out.contains("\x1b[2K"), "{out:?}");
    assert!(out.ends_with('\n'), "{out:?}");
    cleanup(&dir);

    let (dir, paths, mut backend, state, _reloads, mut reload, mut runner) = setup("rich-diff2");
    let mut tick = 0usize;
    let state_for_next = state.clone();
    let cols = || 80usize;
    let out = run_ui_custom(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        cols,
        move || {
            tick += 1;
            if tick == 1 {
                // Change only skin temp (temp2_input) before the first timeout.
                state_for_next
                    .borrow_mut()
                    .files
                    .insert(hw("temp2_input"), "46000\n".into());
                sv::menu::Event::Timeout
            } else {
                sv::menu::Event::Eof
            }
        },
    );
    assert_eq!(out.matches(SAVE_CURSOR).count(), 2, "{out:?}");
    assert!(out.contains("\x1b[13F"), "{out:?}");
    assert_eq!(out.matches("\x1b[2K").count(), 1, "{out:?}");
    let refreshed = out.split("\x1b[2K").nth(1).expect("changed row");
    assert!(refreshed.starts_with("  temps:"), "{refreshed:?}");
    assert!(refreshed.contains("46.0C"), "{refreshed:?}");
    assert_eq!(out.matches("\x1b[1B").count(), MENU_HEIGHT, "{out:?}");
    assert!(out.contains(RESTORE_CURSOR), "{out:?}");
    assert_eq!(
        out.matches("sv 2.1.4").count(),
        1,
        "title not redrawn: {out:?}"
    );
    cleanup(&dir);
}

#[test]
fn widths_heights_and_ansi_constants_match_contract() {
    assert_eq!(REFRESH_S, 5);
    assert_eq!(MENU_IDLE_TICKS, 60);
    assert_eq!(MIN_COLS, 64);
    assert_eq!(DEFAULT_COLS, 80);
    assert_eq!(MENU_HEIGHT, 13);
    assert_eq!(RICH_PROMPT, "> ");
    assert_eq!(SAVE_CURSOR, "\x1b7");
    assert_eq!(RESTORE, "\x1b8");
    let opts = sv::menu::UiOptions::new(true, true);
    assert_eq!(opts.tick.as_secs(), 5);
    assert_eq!(opts.idle_ticks, 60);
    assert_eq!(physical_height(&[String::new()], 80), 1);
    assert_eq!(physical_height(&["x".repeat(80)], 80), 1);
    assert_eq!(physical_height(&["x".repeat(81)], 80), 2);
    assert_eq!(display_width("abc"), 3);
}

#[test]
fn details_page_has_dynamic_tracked_height_and_d_returns_to_menu() {
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-details");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80, 80, 80],
        events_of("d\nd\nq\n"),
    );
    assert!(out.contains("\x1b[14F\x1b[J"), "menu erase height: {out:?}");
    assert!(out.contains("[D] back"), "{out:?}");
    assert!(out.contains("control:"), "{out:?}");
    let details_marker = "\x1b[14F\x1b[J";
    let after_first = out.split(details_marker).nth(1).expect("details page");
    let before_prompt = after_first.split(RICH_PROMPT).next().expect("prompt");
    let details_height = before_prompt.matches('\n').count();
    assert_eq!(
        details_height,
        4 + 10 + 3,
        "details dynamic height: {details_height}"
    );
    // Back to menu: second page change uses the details height + prompt line.
    assert!(
        out.contains(&format!("\x1b[{}F\x1b[J", details_height + 1)),
        "{out:?}"
    );
    assert!(out.matches("[1] auto").count() >= 2, "{out:?}");
    cleanup(&dir);

    // Adding a warning row changes the dynamic details height (tracked by the loop).
    let (dir, paths, mut backend, state, _reloads, mut reload, mut runner) = setup("rich-details2");
    install_config_text(&state, &paths, "not valid toml [[[\n");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80, 80],
        events_of("d\nq\n"),
    );
    let after_marker = out.split(details_marker).nth(1).expect("details page");
    let before_prompt = after_marker.split(RICH_PROMPT).next().expect("prompt");
    assert_eq!(
        before_prompt.matches('\n').count(),
        4 + 11 + 3,
        "warning row adds one dynamic row"
    );
    assert!(out.contains("warning: config invalid"), "{out:?}");
    cleanup(&dir);
}

#[test]
fn keys_1_to_4_f_r_d_t_q_and_details_actions() {
    let (dir, paths, mut backend, state, _reloads, mut reload, mut runner) = setup("rich-keys");
    let _out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of("1\n2\n3\n4\nq\n"),
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.tier_file)
            .cloned()
            .as_deref(),
        Some("performance\n")
    );
    assert_eq!(
        Config::load(&paths.config).expect("cfg").tier.as_str(),
        "performance"
    );
    assert!(runner.calls.is_empty());
    cleanup(&dir);

    let (dir, paths, mut backend, state, _reloads, mut reload, mut runner) = setup("rich-keys2");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of("f\nr\nd\n2\nq\n"),
    );
    let cfg = Config::load(&paths.config).expect("cfg");
    assert!(cfg.firmware_handback, "f toggled sv -> firmware on");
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
        Some("off\n"),
        "r toggles turbo off from auto/on"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.tier_file)
            .cloned()
            .as_deref(),
        Some("power-saver\n"),
        "details action 2 runs then returns to the menu"
    );
    assert!(out.contains("[D] back"), "{out:?}");
    assert!(
        out.matches("[1] auto").count() >= 2,
        "returned to menu: {out:?}"
    );
    assert!(runner.calls.is_empty());
    cleanup(&dir);

    // t is explained and never mapped to a write or the linear tier alias.
    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) = setup("rich-t");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of("t\nq\n"),
    );
    assert!(
        out.contains("t: tray autostart is not available"),
        "{out:?}"
    );
    assert!(TRAY_UNAVAILABLE.starts_with("t: tray autostart is not available"));
    assert_eq!(reloads.get(), 0);
    assert!(!state.borrow().files.contains_key(&paths.tier_file));
    assert!(runner.calls.is_empty());
    cleanup(&dir);

    // d conflict: rich d opens details (not doctor); doctor name runs doctor.
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-d");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of("d\nd\ndoctor\nq\n"),
    );
    assert!(
        out.contains("control:") && out.contains("[D] back"),
        "{out:?}"
    );
    assert!(
        out.contains("healthy:"),
        "doctor command still runs: {out:?}"
    );
    cleanup(&dir);
}

#[test]
fn linear_menu_keeps_d_as_doctor_and_has_no_ansi() {
    let (dir, paths) = tmp_paths("linear-d");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (_reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = RecordingRunner::new();
    let mut out = Vec::new();
    sv::menu::run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        "d\nq\n".as_bytes(),
        &mut out,
    )
    .expect("linear menu");
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.contains("sv> "), "{text}");
    assert!(text.contains("healthy:"), "linear d is doctor: {text}");
    assert!(!text.contains('\x1b'), "linear has no ANSI: {text:?}");
    cleanup(&dir);
}

#[test]
fn idle_60_ticks_resets_on_any_line_and_q_or_eof_wins() {
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-idle");
    let opts = options(true, true, MENU_IDLE_TICKS);
    let mut short = vec![sv::menu::Event::Timeout; MENU_IDLE_TICKS as usize - 1];
    short.push(sv::menu::Event::Eof);
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &opts,
        vec![80],
        short,
    );
    assert!(!out.contains(IDLE_EXIT_NOTE), "{out:?}");

    let long = vec![sv::menu::Event::Timeout; MENU_IDLE_TICKS as usize];
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &opts,
        vec![80],
        long,
    );
    assert_eq!(out.matches(IDLE_EXIT_NOTE).count(), 1, "{out:?}");

    for key in ["x", ""] {
        let mut script = vec![sv::menu::Event::Timeout; MENU_IDLE_TICKS as usize - 1];
        script.push(sv::menu::Event::Line(key.to_string()));
        script.extend(vec![sv::menu::Event::Timeout; MENU_IDLE_TICKS as usize - 1]);
        script.push(sv::menu::Event::Eof);
        let out = run_ui_events(
            &mut backend,
            &paths,
            &mut reload,
            &mut runner,
            false,
            &opts,
            vec![80],
            script.clone(),
        );
        assert!(
            !out.contains(IDLE_EXIT_NOTE),
            "{key:?} resets idle: {out:?}"
        );
        *script.last_mut().unwrap() = sv::menu::Event::Timeout;
        let out = run_ui_events(
            &mut backend,
            &paths,
            &mut reload,
            &mut runner,
            false,
            &opts,
            vec![80],
            script,
        );
        assert!(
            out.contains(IDLE_EXIT_NOTE),
            "{key:?} next refresh exits: {out:?}"
        );
    }

    for end in [sv::menu::Event::Line("q".to_string()), sv::menu::Event::Eof] {
        let mut script = vec![sv::menu::Event::Timeout; MENU_IDLE_TICKS as usize - 1];
        script.push(end);
        script.extend(vec![sv::menu::Event::Timeout; MENU_IDLE_TICKS as usize + 2]);
        let out = run_ui_events(
            &mut backend,
            &paths,
            &mut reload,
            &mut runner,
            false,
            &opts,
            vec![80],
            script,
        );
        assert!(
            !out.contains(IDLE_EXIT_NOTE),
            "q/EOF win immediately: {out:?}"
        );
    }
    cleanup(&dir);
}

#[test]
fn dangerous_commands_need_confirm_and_dry_run_never_calls_runner() {
    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) = setup("rich-confirm");
    let script = "\
off
on
autostart on
autostart off
off confirm
on confirm
autostart on confirm
autostart off confirm
q
";
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of(script),
    );
    assert!(out.matches("confirmation required").count() >= 4, "{out:?}");
    assert_eq!(reloads.get(), 0);
    assert!(!state.borrow().files.keys().any(|k| k.ends_with("tier")));
    assert_eq!(
        runner.calls,
        vec![
            vec!["stop".to_string(), "sv.service".to_string()],
            vec!["reset-failed".to_string(), "sv.service".to_string()],
            vec!["start".to_string(), "sv.service".to_string()],
            vec!["enable".to_string(), "sv.service".to_string()],
            vec!["disable".to_string(), "sv.service".to_string()],
        ]
    );
    cleanup(&dir);

    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) =
        setup("rich-confirm-dry");
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let script = "\
off
off confirm
on confirm
autostart on
autostart on confirm
autostart off confirm
tier balanced
pl 7 11
fan-profile quiet
fan-speed 40
q
";
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        true,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of(script),
    );
    assert!(out.contains("dry-run"), "{out:?}");
    assert!(out.matches("confirmation required").count() >= 2, "{out:?}");
    assert!(runner.calls.is_empty(), "{:?}", runner.calls);
    assert_eq!(reloads.get(), 0);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert!(!state.borrow().files.contains_key(&paths.tier_file));
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    cleanup(&dir);
}

#[test]
fn root_only_commands_print_needs_root_without_writes_while_user_intents_work() {
    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) = setup("rich-root");
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let script = "\
pl 12 15
fan-profile quiet
fan percent 40
preset quiet
restore
off confirm
on confirm
autostart on confirm
config migrate --to /tmp/never
pl
fan-profile list
autostart status
q
";
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, false, MENU_IDLE_TICKS),
        vec![80],
        events_of(script),
    );
    for needle in [
        "needs root: sudo sv pl 12 15",
        "needs root: sudo sv fan-profile quiet",
        "needs root: sudo sv fan percent 40",
        "needs root: sudo sv preset quiet",
        "needs root: sudo sv restore",
        "needs root: sudo sv off",
        "needs root: sudo sv on",
        "needs root: sudo sv autostart on",
        "needs root: sudo sv config migrate --to /tmp/never",
    ] {
        assert!(out.contains(needle), "missing {needle:?} in {out:?}");
    }
    assert_eq!(reloads.get(), 0, "{out:?}");
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    let s = state.borrow();
    assert!(!s.files.contains_key(&paths.tier_file));
    assert!(!s.files.contains_key(&paths.mode_file));
    assert!(!s.files.contains_key(&paths.turbo_file));
    assert!(!s.files.contains_key(&paths.manual_fan_file));
    assert!(s.writes.is_empty(), "{:?}", s.writes);
    drop(s);
    assert_eq!(
        runner.calls,
        vec![vec!["is-enabled".to_string(), "sv.service".to_string()]],
        "only read-only autostart status reached runner"
    );
    cleanup(&dir);

    // Ordinary-user intent/fan-speed commands still run and write via the CLI as before.
    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) =
        setup("rich-nonroot-ok");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, false, MENU_IDLE_TICKS),
        vec![80],
        events_of("tier balanced\nfirmware on\nturbo off\nfan-speed 40\nq\n"),
    );
    assert!(!out.contains("needs root"), "{out:?}");
    assert_eq!(reloads.get(), 3, "{out:?}");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.tier_file)
            .cloned()
            .as_deref(),
        Some("balanced\n")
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
        Some("off\n")
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.manual_fan_file)
            .cloned()
            .as_deref(),
        Some("boottime=123\nboot_id=boot-menu\nspeed=40\n")
    );
    cleanup(&dir);
}

#[test]
fn read_only_commands_never_write_or_reload() {
    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) = setup("rich-readonly");
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let script = "\
overview
status
doctor
policy
sensors
config
pl
fan-profile
fan-profile list
autostart status
tier
turbo
firmware
q
";
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of(script),
    );
    assert_eq!(reloads.get(), 0, "{out:?}");
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    let s = state.borrow();
    assert!(s.writes.is_empty(), "{:?}", s.writes);
    assert!(s.removed.is_empty());
    drop(s);
    assert_eq!(
        runner.calls,
        vec![vec!["is-enabled".to_string(), "sv.service".to_string()]]
    );

    // read_view itself is side-effect free and safe on an empty backend.
    let (mut empty_backend, empty_state) = MockBackend::new();
    let (dir2, paths2) = tmp_paths("rich-empty-view");
    let view = read_view(&mut empty_backend, &paths2);
    assert!(!view.config_present);
    assert_eq!(view.control, "?");
    assert_eq!(view.tier, "?");
    assert_eq!(view.fan, "?");
    assert!(!view.hwmon_present);
    assert!(view.policy_errors.is_empty());
    assert!(empty_state.borrow().writes.is_empty());
    let mut reload = || Ok::<(), String>(());
    let mut runner = RecordingRunner::new();
    let out = run_ui_events(
        &mut empty_backend,
        &paths2,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        vec![sv::menu::Event::Eof],
    );
    assert!(out.contains('?'), "missing fields display safely: {out:?}");
    cleanup(&dir);
    cleanup(&dir2);
}

#[test]
fn help_unknown_and_case_insensitive_keys() {
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-help");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80],
        events_of("?\nhelp\nbogus input here\nF\nD\nD\nQ\n"),
    );
    assert!(out.contains("help: 1-4 tier"), "{out:?}");
    assert!(
        out.contains("unknown or invalid input: 'bogus input here'"),
        "{out:?}"
    );
    assert!(out.contains("[D] back"), "{out:?}");
    cleanup(&dir);
}

#[test]
fn narrow_terminal_falls_back_to_readonly_overview_without_escape() {
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-narrow");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![50],
        vec![sv::menu::Event::Eof],
    );
    assert!(!out.contains('\x1b'), "narrow fallback is plain: {out:?}");
    assert!(
        out.contains("too narrow: 64 columns needed (now 50)"),
        "{out:?}"
    );
    assert!(out.contains("read-only overview"), "{out:?}");
    assert!(
        out.contains("control=sv"),
        "overview output present: {out:?}"
    );
    cleanup(&dir);

    // Becoming narrow mid-session also falls back (no panic or escape redraw loop).
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-narrow2");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80, 50],
        vec![sv::menu::Event::Timeout, sv::menu::Event::Eof],
    );
    assert!(
        out.contains("too narrow: 64 columns needed (now 50)"),
        "{out:?}"
    );
    assert!(out.contains("read-only overview"), "{out:?}");
    cleanup(&dir);
}

#[test]
fn width_change_repaints_full_page_and_plain_non_tty_has_no_escapes() {
    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-width");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(true, true, MENU_IDLE_TICKS),
        vec![80, 72],
        vec![sv::menu::Event::Timeout, sv::menu::Event::Eof],
    );
    assert!(
        out.contains("\x1b[13F\x1b[J"),
        "full repaint on width change: {out:?}"
    );
    assert!(
        !out.contains("\x1b[2K"),
        "width change repaints body, no diff: {out:?}"
    );
    assert_eq!(out.matches("sv 2.1.4").count(), 2, "{out:?}");
    cleanup(&dir);

    let (dir, paths, mut backend, _state, _reloads, mut reload, mut runner) = setup("rich-plain");
    let out = run_ui_events(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        &options(false, true, MENU_IDLE_TICKS),
        vec![80],
        events_of("d\nd\nx\nq\n"),
    );
    assert!(
        !out.contains('\x1b'),
        "plain non-TTY rich loop has no escapes: {out:?}"
    );
    assert!(out.ends_with('\n'), "{out:?}");
    assert!(out.contains("sv 2.1.4"), "{out:?}");
    assert!(out.contains("[D] back"), "{out:?}");
    cleanup(&dir);
}

#[test]
fn linear_menu_injected_nonroot_root_gate_no_writes() {
    let (dir, paths, mut backend, state, reloads, mut reload, mut runner) = setup("linear-nonroot");
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let mut out = Vec::new();
    sv::menu::run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        false,
        "fan-profile quiet\npl 12 15\npreset quiet\nrestore\noff confirm\nq\n".as_bytes(),
        &mut out,
    )
    .expect("linear menu nonroot");
    let text = String::from_utf8(out).expect("utf8");
    for needle in [
        "needs root: sudo sv fan-profile quiet",
        "needs root: sudo sv pl 12 15",
        "needs root: sudo sv preset quiet",
        "needs root: sudo sv restore",
        "needs root: sudo sv off",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in {text}");
    }
    assert_eq!(reloads.get(), 0, "{text}");
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert!(state.borrow().writes.is_empty());
    assert!(runner.calls.is_empty(), "{:?}", runner.calls);
    cleanup(&dir);
}

#[test]
fn wait_event_line_timeout_and_eof_are_mapped() {
    let _spawn: fn() -> std::sync::mpsc::Receiver<String> = spawn_stdin;
    let (sender, receiver) = std::sync::mpsc::channel();
    sender.send("hello".to_string()).expect("send");
    assert_eq!(
        wait_event(&receiver, Duration::from_millis(50)),
        sv::menu::Event::Line("hello".to_string())
    );
    assert_eq!(
        wait_event(&receiver, Duration::from_millis(5)),
        sv::menu::Event::Timeout
    );
    drop(sender);
    assert_eq!(
        wait_event(&receiver, Duration::from_millis(5)),
        sv::menu::Event::Eof
    );

    // In production defaults, the timeout period is the 5 s refresh constant.
    assert_eq!(Duration::from_secs(REFRESH_S), Duration::from_secs(5));
    let _ = process_is_root();
}
