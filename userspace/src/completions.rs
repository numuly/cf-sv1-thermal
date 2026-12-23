//! Shell completion script generation; shell names live only in this module.
pub const SHELL_NAMES: [&str; 3] = ["bash", "zsh", "fish"];

pub fn completion_script(shell: &str, names: &[String]) -> Option<String> {
    if !SHELL_NAMES.contains(&shell) {
        return None;
    }
    let joined = names.join(" ");
    if shell == SHELL_NAMES[0] {
        Some(format!("complete -W \"{joined}\" sv"))
    } else if shell == SHELL_NAMES[1] {
        Some(format!("#compdef sv\n_arguments '1:command:({joined})'"))
    } else {
        Some(format!(
            "complete -c sv -f -a \"{joined}\"\ncomplete -c sv -n \"__fish_use_subcommand\" -l json\ncomplete -c sv -n \"__fish_use_subcommand\" -l kv\ncomplete -c sv -n \"__fish_use_subcommand\" -l dry-run"
        ))
    }
}
pub fn shell_names_text() -> String {
    SHELL_NAMES.join("|")
}
