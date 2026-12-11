//! qxet-serve: the MCP and A2A faces of the qxet content-addressed
//! store, plus the serve binary's CLI verbs.
//!
//! One library, three faces over one [`dispatch`]: the MCP server
//! (src/mcp.rs, rmcp, modern era 2026-07-28 only, behind the era
//! guard in src/guard.rs), the A2A server (src/a2a.rs, std::net
//! HTTP), and the CLI verbs in the `qxet-serve` binary. Every face
//! runs the same dispatch over qxet-core; no face forks an
//! operation. `qxet-cli` is untouched and remains the v0.1 CLI.
//!
//! The serve face's own configuration (src/config.rs) resolves by
//! the fleet XDG standard: per-user XDG locations by default,
//! rootless; the system-wide XDG surface is opt-in only. Qxet
//! *stores* are user data addressed by the store-resolution rules
//! in [`dispatch`], never app state, and are never relocated.

pub mod a2a;
pub mod app;
pub mod card;
pub mod config;
pub mod dispatch;
pub mod guard;
pub mod mcp;
pub mod xdg;

pub use dispatch::{dispatch, ServeDefaults, ToolError};
