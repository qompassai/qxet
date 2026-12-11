//! qxet-serve's own configuration: the A2A bind, the default
//! store, and the system-dirs opt-in. This is the serve face's
//! app state, so it resolves by the fleet XDG standard — per-user
//! XDG config by default, rootless; the system-wide XDG surface
//! is read only under an explicit opt-in.
//!
//! Precedence, lowest to highest:
//!
//! 1. built-in defaults (bind = the A2A default, no default
//!    store, system dirs off);
//! 2. system config files (`$XDG_CONFIG_DIRS/qxet/serve.toml`) —
//!    ONLY when system dirs were opted into via the environment
//!    or a command-line flag, or enabled by the user config file
//!    (in which case they fill only fields the user file left
//!    unset, i.e. they still rank below it);
//! 3. the user config file (`$XDG_CONFIG_HOME/qxet/serve.toml`,
//!    fallback `~/.config/qxet/serve.toml`);
//! 4. environment (`QXET_BIND`, `QXET_STORE`, `QXET_SYSTEM_DIRS`);
//! 5. command-line overrides (`--bind`, `--store`, `--system-dirs`).
//!
//! A config file that exists but does not parse is a hard error
//! naming the file — silently ignoring a broken config would
//! serve on the wrong bind or against the wrong store. A missing
//! file is not an error: every field has a default or an
//! argument-level source.
//!
//! The store named here is a DEFAULT for store resolution (see
//! src/dispatch.rs), one input to the CLI's own rule — it does
//! not move or create any store by itself.

use std::path::PathBuf;

use serde::Deserialize;

use crate::a2a;
use crate::xdg;

/// Command-line / caller overrides, highest precedence.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    /// `--bind` for the A2A face.
    pub bind: Option<String>,
    /// `--store` default store path.
    pub store: Option<PathBuf>,
    /// `--system-dirs`: engage the rootfull XDG surface.
    pub system_dirs: Option<bool>,
}

/// The fully resolved serve configuration.
#[derive(Clone, Debug)]
pub struct Resolved {
    /// A2A bind address.
    pub bind: String,
    /// Default store for store resolution, if any.
    pub store: Option<PathBuf>,
    /// Whether the system-wide XDG surface was engaged.
    pub system_dirs: bool,
    /// Config files actually read, in read order (for the record
    /// and for `qxet-serve` diagnostics).
    pub files_read: Vec<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    bind: Option<String>,
    store: Option<PathBuf>,
    system_dirs: Option<bool>,
}

impl FileConfig {
    /// Fill `self`'s unset fields from `lower` (a lower-precedence
    /// file's values).
    fn fill_under(&mut self, lower: FileConfig) {
        if self.bind.is_none() {
            self.bind = lower.bind;
        }
        if self.store.is_none() {
            self.store = lower.store;
        }
        if self.system_dirs.is_none() {
            self.system_dirs = lower.system_dirs;
        }
    }

    /// Override `self`'s fields with `higher`'s set fields.
    fn apply_over(&mut self, higher: FileConfig) {
        if higher.bind.is_some() {
            self.bind = higher.bind;
        }
        if higher.store.is_some() {
            self.store = higher.store;
        }
        if higher.system_dirs.is_some() {
            self.system_dirs = higher.system_dirs;
        }
    }
}

fn read_file_config(path: &PathBuf) -> Result<Option<FileConfig>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("read config {}: {e}", path.display())),
    };
    let parsed: FileConfig =
        toml::from_str(&text).map_err(|e| format!("parse config {}: {e}", path.display()))?;
    Ok(Some(parsed))
}

fn truthy(value: Option<String>) -> Option<bool> {
    match value.as_deref() {
        Some("1") | Some("true") | Some("TRUE") | Some("yes") => Some(true),
        Some("0") | Some("false") | Some("FALSE") | Some("no") => Some(false),
        _ => None,
    }
}

/// Resolve the serve configuration. See the module docs for the
/// precedence order and the opt-in rule.
///
/// # Errors
/// A config file that exists but cannot be read or parsed.
pub fn load(overrides: &Overrides) -> Result<Resolved, String> {
    let mut files_read: Vec<PathBuf> = Vec::new();
    let mut merged = FileConfig::default();

    // The opt-in may come from the environment or the command
    // line before any file is read.
    let env_system = truthy(std::env::var("QXET_SYSTEM_DIRS").ok());
    let early_opt_in = overrides.system_dirs.or(env_system).unwrap_or(false);

    let read_system = |merged: &mut FileConfig,
                       files_read: &mut Vec<PathBuf>,
                       under: bool|
     -> Result<(), String> {
        // Spec precedence: the earliest $XDG_CONFIG_DIRS entry
        // outranks later ones. Over-applying therefore runs in
        // reverse (highest precedence applied last, so it wins);
        // under-filling runs forward (highest precedence fills
        // the gaps first, later files cannot displace it).
        let files = xdg::system_config_files();
        let ordered: Vec<&PathBuf> = if under {
            files.iter().collect()
        } else {
            files.iter().rev().collect()
        };
        for path in ordered {
            if let Some(fc) = read_file_config(path)? {
                files_read.push(path.clone());
                if under {
                    merged.fill_under(fc);
                } else {
                    merged.apply_over(fc);
                }
            }
        }
        Ok(())
    };

    let mut system_read = false;
    if early_opt_in {
        read_system(&mut merged, &mut files_read, false)?;
        system_read = true;
    }

    if let Some(user_file) = xdg::user_config_file() {
        if let Some(fc) = read_file_config(&user_file)? {
            files_read.push(user_file);
            merged.apply_over(fc);
        }
    }

    // The user file itself may carry the opt-in; the system files
    // then rank below everything already merged.
    if !system_read && merged.system_dirs == Some(true) {
        read_system(&mut merged, &mut files_read, true)?;
    }

    let mut resolved = Resolved {
        bind: merged.bind.unwrap_or_else(|| a2a::DEFAULT_BIND.to_string()),
        store: merged.store,
        system_dirs: merged.system_dirs.unwrap_or(false),
        files_read,
    };

    if let Ok(bind) = std::env::var("QXET_BIND") {
        if !bind.is_empty() {
            resolved.bind = bind;
        }
    }
    if let Ok(store) = std::env::var("QXET_STORE") {
        if !store.is_empty() {
            resolved.store = Some(PathBuf::from(store));
        }
    }
    if let Some(sys) = env_system {
        resolved.system_dirs = sys;
    }

    if let Some(bind) = &overrides.bind {
        resolved.bind = bind.clone();
    }
    if let Some(store) = &overrides.store {
        resolved.store = Some(store.clone());
    }
    if let Some(sys) = overrides.system_dirs {
        resolved.system_dirs = sys;
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_config_precedence_shapes() {
        let mut base = FileConfig {
            bind: Some("sys:1".to_string()),
            store: None,
            system_dirs: Some(true),
        };
        let user = FileConfig {
            bind: None,
            store: Some(PathBuf::from("/stores/main")),
            system_dirs: None,
        };
        base.apply_over(user);
        assert_eq!(base.bind.as_deref(), Some("sys:1"));
        assert_eq!(base.store, Some(PathBuf::from("/stores/main")));
        assert_eq!(base.system_dirs, Some(true));

        let mut top = FileConfig {
            bind: Some("user:2".to_string()),
            store: None,
            system_dirs: None,
        };
        top.fill_under(FileConfig {
            bind: Some("sys:9".to_string()),
            store: Some(PathBuf::from("/stores/sys")),
            system_dirs: Some(false),
        });
        assert_eq!(top.bind.as_deref(), Some("user:2"));
        assert_eq!(top.store, Some(PathBuf::from("/stores/sys")));
        assert_eq!(top.system_dirs, Some(false));
    }

    #[test]
    fn truthy_parsing_is_explicit() {
        assert_eq!(truthy(Some("1".to_string())), Some(true));
        assert_eq!(truthy(Some("true".to_string())), Some(true));
        assert_eq!(truthy(Some("0".to_string())), Some(false));
        assert_eq!(truthy(Some("false".to_string())), Some(false));
        assert_eq!(truthy(Some("maybe".to_string())), None);
        assert_eq!(truthy(None), None);
    }

    #[test]
    fn broken_config_file_is_a_named_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("serve.toml");
        std::fs::write(&path, "bind = [not, toml").unwrap();
        let err = read_file_config(&path).unwrap_err();
        assert!(err.contains("serve.toml"), "error names the file: {err}");
        let missing = dir.path().join("absent.toml");
        assert!(read_file_config(&missing).unwrap().is_none());
    }
}
