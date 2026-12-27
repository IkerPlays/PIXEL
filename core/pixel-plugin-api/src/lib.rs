//! Plugin system. Plugins are WebAssembly modules run by an interpreter with no access
//! to files, network or processes. See `docs/plugins/`.

mod host;
mod manifest;
mod registry;

pub use host::{Limits, Plugin};
pub use manifest::{Manifest, Permission, API_VERSION};
pub use registry::{Discovered, Registry};
