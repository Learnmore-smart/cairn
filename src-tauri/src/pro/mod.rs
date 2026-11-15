//! Cairn Pro — paid-edition feature modules.
//!
//! This directory is compiled only under `--features pro` and is not
//! published to the open-source repository. Free builds contain no
//! watchdog or backup code at all.

pub mod backup;
pub mod commands;
pub mod license;
pub mod watchdog;
