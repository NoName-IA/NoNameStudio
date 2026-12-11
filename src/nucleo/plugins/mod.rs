//! Plugins de terceros (solo Windows): CLAP y VST3.

#[cfg(windows)]
pub mod plugin_host;
#[cfg(windows)]
pub mod vst3_host;
