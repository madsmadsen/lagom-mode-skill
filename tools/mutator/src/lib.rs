// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! mutator: mutation testing for Clojure, Java, Go, TypeScript, Rust, Python, C#, and Blood.
//!
//! Based on mutator by Robert C. Martin (https://github.com/unclebob/mutator).

pub mod bind;
pub mod cli;
pub mod clojure_reader;
pub mod clojure_sites;
pub mod cover_run;
pub mod coverage;
pub mod discover;
pub mod edn;
pub mod engine;
pub mod fs_util;
pub mod functions;
pub mod memory;
pub mod metrics;
pub mod model;
pub mod narrow;
pub mod report;
pub mod runner;
pub mod sites;
pub mod ts;
pub mod workers;
