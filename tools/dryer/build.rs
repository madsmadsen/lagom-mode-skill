// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Compiles the vendored Blood tree-sitter grammar.

fn main() {
    let src = "vendor/tree-sitter-blood/src";
    for path in [
        format!("{src}/parser.c"),
        format!("{src}/scanner.c"),
        format!("{src}/tree_sitter"),
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    cc::Build::new()
        .file(format!("{src}/parser.c"))
        .file(format!("{src}/scanner.c"))
        .include(src)
        .warnings(false)
        .compile("tree-sitter-blood");
}
