// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/languages/__init__.py

pub mod blood;
pub mod clojure;
pub mod csharp;
pub mod golang;
pub mod java;
pub mod python;
pub mod rust;
pub mod ts;
pub mod typescript;

use crate::model::Function;

/// Functions of one source file, read with the reader for `language`. Unknown languages have none.
pub fn functions_in_file(
    language: &str,
    source: &str,
    path: &str,
    project_root: &str,
) -> Vec<Function> {
    match language {
        "blood" => blood::functions_in_source(source, path, project_root),
        "clojure" => clojure::functions_in_source(source, path, project_root),
        "csharp" => csharp::functions_in_source(source, path, project_root),
        "java" => java::functions_in_source(source, path, project_root),
        "go" => golang::functions_in_source(source, path, project_root),
        "typescript" => typescript::functions_in_source(source, path, project_root),
        "python" => python::functions_in_source(source, path, project_root),
        "rust" => rust::functions_in_source(source, path, project_root),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::functions_in_file;

    // CR-8
    #[test]
    fn cr_8_java_source_is_read_by_the_java_reader_and_an_unknown_language_has_no_functions() {
        let source = "class Board { void place() { if (true) return; } }\n";
        let found = functions_in_file("java", source, "Board.java", "/proj");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "place");
        assert_eq!(found[0].language, "java");
        assert!(functions_in_file("ruby", "def x\nend\n", "a.rb", "/proj").is_empty());
    }

    // CR-40, CR-9
    #[test]
    fn cr_40_csharp_dispatch_reads_every_language() {
        let cases = [
            ("clojure", "(defn f [x] (if x 1 0))\n", "a.clj"),
            ("java", "class A { void f() { if (true) { } } }\n", "A.java"),
            ("go", "package a\nfunc F() { if true { } }\n", "a.go"),
            ("typescript", "function f() { if (true) { } }\n", "a.ts"),
            (
                "python",
                "def f():\n    if True:\n        return 1\n",
                "a.py",
            ),
            ("rust", "fn f() { if true { } }\n", "a.rs"),
            ("csharp", "class A { void F() { if (true) { } } }\n", "A.cs"),
        ];
        for (language, source, path) in cases {
            let found = functions_in_file(language, source, path, "/proj");
            assert!(!found.is_empty(), "{language} has no function");
            assert_eq!(found[0].language, language);
        }
    }
}
