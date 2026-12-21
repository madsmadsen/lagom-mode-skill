// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/model.py

/// One scored unit: a function or method.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: String,
    pub namespace: String,
    pub complexity: u32,
    pub start_line: u32,
    pub end_line: u32,
    pub path: String,
    pub language: String,
    pub jacoco_class: Option<String>,
}

/// CR-50: the rule behind a row's coverage number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Line,
    Branch,
    Statement,
    Instruction,
    Form,
    None,
}

impl Basis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Branch => "branch",
            Self::Statement => "statement",
            Self::Instruction => "instruction",
            Self::Form => "form",
            Self::None => "none",
        }
    }
}

/// CR-48: the `--coverage-basis` setting for LCOV-based rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverageBasis {
    #[default]
    Auto,
    Line,
    Branch,
}

/// One row of the CRAP report and of `.metrics/crap.edn`.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub namespace: String,
    pub complexity: u32,
    pub coverage: Option<f64>,
    pub crap: Option<f64>,
    pub path: String,
    pub language: String,
    pub basis: Basis,
}
