//! The Laravel Rust integration, behind the `laravel` feature.
//!
//! Everything that touches the framework's API lives in this module so beta changes stay local. The core
//! ([`crate::FastExcel`], [`crate::Exporter`]) never depends on it.

mod config;
mod download;
mod provider;

pub use config::FastExcelConfig;
pub use provider::{FastExcelFactory, FastExcelServiceProvider};
