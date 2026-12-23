mod common;
use common::*;
use std::collections::HashMap;
use sv::cli::{execute, execute_with_runner};
use sv::json::Json;
use sv::service::ServiceRunner;

struct MockRunner {
    calls: Vec<Vec<String>>,
    responses: HashMap<String, String>,
    fail_contains: Option<String>,
}
impl MockRunner {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            responses: HashMap::new(),
            fail_contains: None,
        }
    }
}
impl ServiceRunner for MockRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String> {
        let call: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.calls.push(call);
        let key = args.join(" ");
        if let Some(needle) = &self.fail_contains {
            if key.contains(needle.as_str()) {
                return Err(format!("mock service failure: {key}"));
            }
        }
        Ok(self.responses.get(&key).cloned().unwrap_or_default())
    }
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn ok_json(r: &sv::cli::CliResult) -> Json {
    assert_eq!(
        r.exit_code, 0,
        "exit stderr={} stdout={}",
        r.stderr, r.stdout
    );
    Json::parse(&r.stdout).expect("json")
}

#[test]
fn off_on_autostart_mock_runner_steps_dry_run_and_failures() {
    let (dir, paths) = tmp_paths("p3-service");
    let (mut backend, _state) = mock_base();
    let mut reload = || Ok::<(), String>(());
    let mut runner = MockRunner::new();

    let r = execute_with_runner(
        &args(&["off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "off");
    let data = get(&out, "data");
    assert!(!as_bool(get(data, "dry_run")));
    let steps = match get(data, "steps") {
        Json::Arr(v) => v,
        other => panic!("steps: {other}"),
    };
    assert_eq!(steps.len(), 1);
    assert_eq!(as_str(&steps[0]), "systemctl stop sv.service");
    assert_eq!(
        runner.calls,
        vec![vec!["stop".to_string(), "sv.service".to_string()]]
    );

    runner.calls.clear();
    let r = execute_with_runner(
        &args(&["off", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    let steps = match get(data, "steps") {
        Json::Arr(v) => v,
        other => panic!("steps: {other}"),
    };
    assert_eq!(as_str(&steps[0]), "would run systemctl stop sv.service");
    assert!(runner.calls.is_empty(), "dry-run must not call runner");

    let r = execute_with_runner(
        &args(&["on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    let steps = match get(get(&out, "data"), "steps") {
        Json::Arr(v) => v,
        other => panic!("steps: {other}"),
    };
    assert_eq!(steps.len(), 2);
    assert_eq!(as_str(&steps[0]), "systemctl reset-failed sv.service");
    assert_eq!(as_str(&steps[1]), "systemctl start sv.service");
    assert_eq!(runner.calls.len(), 2);
    assert_eq!(runner.calls[0], vec!["reset-failed", "sv.service"]);
    assert_eq!(runner.calls[1], vec!["start", "sv.service"]);

    // Runner failure exits 3 with service_error.
    runner.calls.clear();
    runner.fail_contains = Some("start sv.service".to_string());
    let r = execute_with_runner(
        &args(&["on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    assert_eq!(r.exit_code, 3);
    let out = Json::parse(&r.stdout).expect("fail json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "service_error");
    assert_eq!(runner.calls.len(), 2, "failing step attempted after reset");
    runner.fail_contains = None;

    runner.calls.clear();
    runner
        .responses
        .insert("is-enabled sv.service".to_string(), "enabled".to_string());
    let r = execute_with_runner(
        &args(&["autostart", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "units"), "sv")), "enabled");
    assert_eq!(runner.calls, vec![vec!["is-enabled", "sv.service"]]);
    let r = execute_with_runner(
        &args(&["autostart", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    assert_eq!(
        as_str(get(get(get(&out, "data"), "units"), "sv")),
        "enabled"
    );
    let r = execute_with_runner(
        &args(&["autostart", "status"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("sv.service: enabled"));

    runner.calls.clear();
    let r = execute_with_runner(
        &args(&["autostart", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "units"), "sv")), "enabled");
    assert_eq!(runner.calls, vec![vec!["enable", "sv.service"]]);

    let r = execute_with_runner(
        &args(&["autostart", "off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "units"), "sv")), "disabled");
    assert_eq!(runner.calls.last().unwrap(), &vec!["disable", "sv.service"]);

    runner.calls.clear();
    let r = execute_with_runner(
        &args(&["autostart", "on", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    assert!(as_bool(get(get(&out, "data"), "dry_run")));
    assert!(runner.calls.is_empty());
    let r = execute_with_runner(
        &args(&["autostart", "status", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    let out = ok_json(&r);
    assert!(matches!(
        get(get(get(&out, "data"), "units"), "sv"),
        Json::Null
    ));
    assert!(runner.calls.is_empty());

    for bad in [
        args(&["autostart", "maybe"]),
        args(&["off", "extra"]),
        args(&["on", "extra"]),
    ] {
        let r = execute_with_runner(&bad, &mut backend, &paths, &mut reload, &mut runner);
        assert_eq!(r.exit_code, 2, "{bad:?}");
    }

    // kv output is flat and stable.
    runner.calls.clear();
    let r = execute_with_runner(
        &args(&["off", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("action=off"));
    assert!(r.stdout.contains("steps.0=systemctl stop sv.service"));

    // Plain execute refuses service actions without touching systemd.
    let r = execute(&args(&["off", "--json"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 3);
    let out = Json::parse(&r.stdout).expect("unavailable runner json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "service_error");
    let _ = std::fs::remove_dir_all(&dir);
}
