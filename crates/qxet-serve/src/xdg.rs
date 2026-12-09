//! XDG Base Directory resolution for qxet-serve's own surface,
//! per the fleet XDG standard (AGENTS.md, 2026-12-08):
//!
//! - Per-user locations BY DEFAULT: `$XDG_CONFIG_HOME`,
//!   `$XDG_DATA_HOME`, `$XDG_CACHE_HOME`, `$XDG_STATE_HOME`,
//!   `$XDG_RUNTIME_DIR`, each honoured when set to an absolute
//!   path, with the spec's per-user fallbacks (`~/.config`,
//!   `~/.local/share`, `~/.cache`, `~/.local/state`) when not.
//!   `$XDG_RUNTIME_DIR` has no fallback in the spec; unset means
//!   "no runtime dir", reported as `None`, never invented.
//! - ROOTLESS BY DEFAULT: the system-wide surface
//!   (`$XDG_CONFIG_DIRS`, `$XDG_DATA_DIRS`, `/etc/xdg`, `/usr/share`
//!   class locations) is never consulted by these functions'
//!   per-user paths. [`config_dirs`] exists only so the opt-in
//!   system-config read in src/config.rs can name what it reads;
//!   nothing calls it on a default path.
//! - A relative value in any XDG variable is invalid per the spec
//!   and is ignored (treated as unset), never resolved against the
//!   working directory.

use std::ffi::OsString;
use std::path::PathBuf;

/// Application directory name under each XDG base.
pub const APP_DIR: &str = "qxet";
/// Serve config file name inside [`APP_DIR`].
pub const CONFIG_FILE: &str = "serve.toml";

type Getter<'a> = dyn Fn(&str) -> Option<OsString> + 'a;

fn env_get(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// An XDG value is usable only as a non-empty absolute path.
fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    let path = PathBuf::from(value?);
    if path.as_os_str().is_empty() || !path.is_absolute() {
        return None;
    }
    Some(path)
}

fn home(get: &Getter<'_>) -> Option<PathBuf> {
    absolute(get("HOME"))
}

fn home_based(get: &Getter<'_>, var: &str, fallback_suffix: &str) -> Option<PathBuf> {
    match absolute(get(var)) {
        Some(p) => Some(p),
        None => home(get).map(|h| h.join(fallback_suffix)),
    }
}

fn config_home_from(get: &Getter<'_>) -> Option<PathBuf> {
    home_based(get, "XDG_CONFIG_HOME", ".config")
}

fn data_home_from(get: &Getter<'_>) -> Option<PathBuf> {
    home_based(get, "XDG_DATA_HOME", ".local/share")
}

fn cache_home_from(get: &Getter<'_>) -> Option<PathBuf> {
    home_based(get, "XDG_CACHE_HOME", ".cache")
}

fn state_home_from(get: &Getter<'_>) -> Option<PathBuf> {
    home_based(get, "XDG_STATE_HOME", ".local/state")
}

fn runtime_dir_from(get: &Getter<'_>) -> Option<PathBuf> {
    // The spec gives $XDG_RUNTIME_DIR no fallback.
    absolute(get("XDG_RUNTIME_DIR"))
}

fn config_dirs_from(get: &Getter<'_>) -> Vec<PathBuf> {
    match get("XDG_CONFIG_DIRS") {
        Some(raw) => {
            let text = raw.to_string_lossy();
            let dirs: Vec<PathBuf> = text
                .split(':')
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .collect();
            if dirs.is_empty() {
                vec![PathBuf::from("/etc/xdg")]
            } else {
                dirs
            }
        }
        None => vec![PathBuf::from("/etc/xdg")],
    }
}

/// `$XDG_CONFIG_HOME` or `~/.config`.
pub fn config_home() -> Option<PathBuf> {
    config_home_from(&env_get)
}

/// `$XDG_DATA_HOME` or `~/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    data_home_from(&env_get)
}

/// `$XDG_CACHE_HOME` or `~/.cache`.
pub fn cache_home() -> Option<PathBuf> {
    cache_home_from(&env_get)
}

/// `$XDG_STATE_HOME` or `~/.local/state`.
pub fn state_home() -> Option<PathBuf> {
    state_home_from(&env_get)
}

/// `$XDG_RUNTIME_DIR`; `None` when unset (the spec has no fallback).
pub fn runtime_dir() -> Option<PathBuf> {
    runtime_dir_from(&env_get)
}

/// The system-wide config search path. OPT-IN SURFACE ONLY: the
/// serve config loader reads these files solely when the user has
/// explicitly enabled system dirs; the default path never calls
/// this.
pub fn config_dirs() -> Vec<PathBuf> {
    config_dirs_from(&env_get)
}

/// qxet-serve's own config file in the per-user config home:
/// `<config_home>/qxet/serve.toml`.
pub fn user_config_file() -> Option<PathBuf> {
    config_home().map(|h| h.join(APP_DIR).join(CONFIG_FILE))
}

/// Candidate system config files, in spec precedence order
/// (earliest `$XDG_CONFIG_DIRS` entry wins among system files).
pub fn system_config_files() -> Vec<PathBuf> {
    config_dirs()
        .iter()
        .map(|d| d.join(APP_DIR).join(CONFIG_FILE))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn getter<'a>(map: HashMap<&'a str, &'a str>) -> impl Fn(&str) -> Option<OsString> + use<'a> {
        move |name| map.get(name).map(OsString::from)
    }

    #[test]
    fn set_absolute_vars_win() {
        let get = getter(HashMap::from([
            ("HOME", "/home/u"),
            ("XDG_CONFIG_HOME", "/cfg"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_CACHE_HOME", "/cache"),
            ("XDG_STATE_HOME", "/state"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ]));
        assert_eq!(config_home_from(&get), Some(PathBuf::from("/cfg")));
        assert_eq!(data_home_from(&get), Some(PathBuf::from("/data")));
        assert_eq!(cache_home_from(&get), Some(PathBuf::from("/cache")));
        assert_eq!(state_home_from(&get), Some(PathBuf::from("/state")));
        assert_eq!(
            runtime_dir_from(&get),
            Some(PathBuf::from("/run/user/1000"))
        );
    }

    #[test]
    fn unset_vars_fall_back_to_per_user_spec_paths() {
        let get = getter(HashMap::from([("HOME", "/home/u")]));
        assert_eq!(
            config_home_from(&get),
            Some(PathBuf::from("/home/u/.config"))
        );
        assert_eq!(
            data_home_from(&get),
            Some(PathBuf::from("/home/u/.local/share"))
        );
        assert_eq!(cache_home_from(&get), Some(PathBuf::from("/home/u/.cache")));
        assert_eq!(
            state_home_from(&get),
            Some(PathBuf::from("/home/u/.local/state"))
        );
        // No fallback exists for the runtime dir.
        assert_eq!(runtime_dir_from(&get), None);
    }

    #[test]
    fn relative_and_empty_values_are_ignored() {
        let get = getter(HashMap::from([
            ("HOME", "/home/u"),
            ("XDG_CONFIG_HOME", "relative/cfg"),
            ("XDG_DATA_HOME", ""),
            ("XDG_RUNTIME_DIR", "run"),
        ]));
        assert_eq!(
            config_home_from(&get),
            Some(PathBuf::from("/home/u/.config"))
        );
        assert_eq!(
            data_home_from(&get),
            Some(PathBuf::from("/home/u/.local/share"))
        );
        assert_eq!(runtime_dir_from(&get), None);
    }

    #[test]
    fn no_home_no_paths() {
        let get = getter(HashMap::new());
        assert_eq!(config_home_from(&get), None);
        assert_eq!(data_home_from(&get), None);
        assert_eq!(runtime_dir_from(&get), None);
    }

    #[test]
    fn config_dirs_default_and_parsing() {
        let get = getter(HashMap::new());
        assert_eq!(config_dirs_from(&get), vec![PathBuf::from("/etc/xdg")]);
        let get = getter(HashMap::from([(
            "XDG_CONFIG_DIRS",
            "/etc/xdg:/usr/share/xdg:relative",
        )]));
        assert_eq!(
            config_dirs_from(&get),
            vec![PathBuf::from("/etc/xdg"), PathBuf::from("/usr/share/xdg")]
        );
    }
}
