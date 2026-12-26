//! Read-only observation of the kernel `platform_profile` ABI (TASKS r246 S2/S3).
//!
//! The kernel driver (panasonic-laptop v5) exposes the legacy files
//! `/sys/firmware/acpi/platform_profile{,_choices}` and a class device under
//! `/sys/class/platform-profile/platform-profile-*`. Both are read here so `sv doctor`,
//! `sv status` and the soak sampler agree on ONE decoder.
//!
//! Nothing in this module writes a profile, the EC or PPD. A missing ABI is the normal
//! stock-driver state (`present() == false`), never an error; a present-but-unreadable file
//! is reported as `error` so a caller can warn without inventing a value.

use std::fs;
use std::path::{Path, PathBuf};

/// Legacy `/sys/firmware/acpi/platform_profile`.
pub const LEGACY_PROFILE: &str = "/sys/firmware/acpi/platform_profile";
/// Legacy `/sys/firmware/acpi/platform_profile_choices`.
pub const LEGACY_CHOICES: &str = "/sys/firmware/acpi/platform_profile_choices";
/// `/sys/class/platform-profile` (the class device is looked up below it).
pub const CLASS_DIR: &str = "/sys/class/platform-profile";

/// What one read of the kernel ABI produced.
///
/// Every field is optional so "not present", "present but unreadable" and "present with a
/// value" are distinguishable; none of them is ever filled with a guess.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformProfileRead {
    /// The legacy profile file exists (it may still be unreadable).
    pub legacy_present: bool,
    pub legacy_profile: Option<String>,
    pub legacy_choices: Option<String>,
    /// A class device directory was found.
    pub class_present: bool,
    pub class_name: Option<String>,
    pub class_profile: Option<String>,
    pub class_choices: Option<String>,
    /// Why a present attribute could not be read/parsed. Separate from "absent".
    pub error: Option<String>,
}

impl PlatformProfileRead {
    /// Read the real sysfs paths.
    #[must_use]
    pub fn read() -> Self {
        Self::read_from(
            Path::new(LEGACY_PROFILE),
            Path::new(LEGACY_CHOICES),
            Path::new(CLASS_DIR),
        )
    }

    /// Read from injected paths (tests and drills).
    ///
    /// A missing path is not an error. An existing path whose contents are empty or not
    /// UTF-8 sets `error` and leaves the corresponding value `None`; a caller must not turn
    /// that into "the ABI is absent" or into a made-up profile.
    #[must_use]
    pub fn read_from(legacy_profile: &Path, legacy_choices: &Path, class_dir: &Path) -> Self {
        let mut error = None;
        let legacy_present = legacy_profile.exists();
        let legacy_value = legacy_present
            .then(|| read_attr(legacy_profile, &mut error))
            .flatten();
        let legacy_choices_value = legacy_choices
            .exists()
            .then(|| read_attr(legacy_choices, &mut error))
            .flatten();
        let class = class_device(class_dir);
        let class_present = class.is_some();
        let class_name = class
            .as_ref()
            .and_then(|dir| read_attr(&dir.join("name"), &mut error));
        let class_profile = class
            .as_ref()
            .and_then(|dir| read_attr(&dir.join("profile"), &mut error));
        let class_choices = class
            .as_ref()
            .and_then(|dir| read_attr(&dir.join("choices"), &mut error));
        Self {
            legacy_present,
            legacy_profile: legacy_value,
            legacy_choices: legacy_choices_value,
            class_present,
            class_name,
            class_profile,
            class_choices,
            error,
        }
    }

    /// Whether any part of the ABI is present (legacy file or class device).
    #[must_use]
    pub fn present(&self) -> bool {
        self.legacy_present || self.class_present
    }

    /// The profile the kernel reports, preferring the class device.
    #[must_use]
    pub fn profile(&self) -> Option<&str> {
        self.class_profile
            .as_deref()
            .or(self.legacy_profile.as_deref())
    }

    /// The choices string, preferring the class device.
    #[must_use]
    pub fn choices(&self) -> Option<&str> {
        self.class_choices
            .as_deref()
            .or(self.legacy_choices.as_deref())
    }

    /// The class device's driver name (`panasonic-platform-profile` in v5).
    #[must_use]
    pub fn driver(&self) -> Option<&str> {
        self.class_name.as_deref()
    }

    /// A one-line description for `sv doctor`/`sv status`; never writes.
    #[must_use]
    pub fn describe(&self) -> String {
        if !self.present() {
            return "no ABI (stock driver)".to_owned();
        }
        let mut parts = Vec::new();
        parts.push(format!(
            "profile={}",
            self.profile().unwrap_or("unreadable")
        ));
        parts.push(format!(
            "choices={}",
            self.choices().unwrap_or("unreadable")
        ));
        if let Some(driver) = self.driver() {
            parts.push(format!("driver={driver}"));
        }
        let mut text = parts.join(", ");
        if let Some(error) = &self.error {
            text.push_str(&format!("; {error}"));
        }
        text
    }
}

/// Read one sysfs attribute, recording an empty/unreadable value in `error`.
fn read_attr(path: &Path, error: &mut Option<String>) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let value = text.trim();
            if value.is_empty() {
                *error = Some(format!("{} is empty", path.display()));
                None
            } else {
                Some(value.to_owned())
            }
        }
        Err(err) => {
            *error = Some(format!("{}: {err}", path.display()));
            None
        }
    }
}

/// The first `platform-profile-*` directory under the class root, if any.
fn class_device(class_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(class_dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("platform-profile-"))
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sv-platform-profile-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn a_stock_machine_has_no_abi_and_is_not_an_error() {
        let dir = temp_dir();
        let read = PlatformProfileRead::read_from(
            &dir.join("platform_profile"),
            &dir.join("platform_profile_choices"),
            &dir.join("class"),
        );
        assert!(!read.present());
        assert!(read.profile().is_none());
        assert!(read.choices().is_none());
        assert!(read.error.is_none());
        assert_eq!(read.describe(), "no ABI (stock driver)");
        fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn legacy_and_class_values_are_read_with_class_preferred() {
        let dir = temp_dir();
        let class = dir.join("class").join("platform-profile-0");
        fs::create_dir_all(&class).expect("class dir");
        fs::write(dir.join("platform_profile"), "quiet\n").expect("legacy profile");
        fs::write(
            dir.join("platform_profile_choices"),
            "cool quiet performance\n",
        )
        .expect("legacy choices");
        fs::write(class.join("name"), "panasonic-platform-profile\n").expect("name");
        fs::write(class.join("profile"), "cool\n").expect("class profile");
        fs::write(class.join("choices"), "cool quiet performance\n").expect("class choices");
        let read = PlatformProfileRead::read_from(
            &dir.join("platform_profile"),
            &dir.join("platform_profile_choices"),
            &dir.join("class"),
        );
        assert!(read.present());
        assert_eq!(read.profile(), Some("cool"));
        assert_eq!(read.choices(), Some("cool quiet performance"));
        assert_eq!(read.driver(), Some("panasonic-platform-profile"));
        assert!(
            read.describe()
                .contains("driver=panasonic-platform-profile")
        );
        fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn an_empty_present_attribute_is_an_error_not_a_value() {
        let dir = temp_dir();
        fs::write(dir.join("platform_profile"), "\n").expect("empty profile");
        let read = PlatformProfileRead::read_from(
            &dir.join("platform_profile"),
            &dir.join("platform_profile_choices"),
            &dir.join("class"),
        );
        assert!(read.present());
        assert!(read.profile().is_none());
        assert!(read.error.is_some());
        assert!(read.describe().contains("unreadable"));
        fs::remove_dir_all(dir).expect("cleanup");
    }
}
