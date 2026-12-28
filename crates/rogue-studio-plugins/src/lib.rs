//! Sandboxed plugins for Rogue Studio.
//!
//! Each plugin runs its JavaScript in its own QuickJS runtime and thread,
//! with no access to files, processes or the network except through the
//! permission-checked `rogue` API (see `prelude.js` and [`host::Host`]).

pub mod host;
pub mod package;
pub mod sandbox;

pub use package::Package;
pub use host::{Host, HttpDone, HttpRequest, HttpResponse, LogLevel, Op};
pub use sandbox::{Limits, PluginHandle, PluginSpec, Status, check_url, event_permission};
