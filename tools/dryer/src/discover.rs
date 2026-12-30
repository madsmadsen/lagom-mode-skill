// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// Ports src/dryer/discover.py.

use crate::model::Language;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

// DR-5: extension to language, matched against Python's Path.suffix.
const EXTENSIONS: &[(&str, Language)] = &[
    (".clj", Language::Clojure),
    (".cljc", Language::Clojure),
    (".cljs", Language::Clojure),
    (".cljd", Language::Clojure),
    (".bb", Language::Clojure),
    (".java", Language::Java),
    (".go", Language::Go),
    (".ts", Language::TypeScript),
    (".tsx", Language::TypeScript),
    (".mts", Language::TypeScript),
    (".cts", Language::TypeScript),
    (".js", Language::TypeScript),
    (".jsx", Language::TypeScript),
    (".mjs", Language::TypeScript),
    (".cjs", Language::TypeScript),
    (".rs", Language::Rust),
    (".py", Language::Python),
    (".cs", Language::CSharp),
    (".blood", Language::Blood),
];

// DR-6: directories that the walk never enters.
pub const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".idea",
    ".venv",
    "venv",
    "node_modules",
    "vendor",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    ".metrics",
    "testdata",
    "__pycache__",
    ".clj-kondo",
];

pub const TEST_DIRS: &[&str] = &["test", "tests", "spec", "specs", "__tests__"];

// DR-6: file-name suffixes that mark a test file.
const TEST_SUFFIXES: &[&str] = &[
    "_test.go",
    "_test.clj",
    "_test.cljc",
    "_test.cljs",
    "_test.cljd",
    "_test.bb",
    ".test.ts",
    ".spec.ts",
    ".test.tsx",
    ".spec.tsx",
    ".test.mts",
    ".spec.mts",
    ".test.cts",
    ".spec.cts",
    ".test.js",
    ".spec.js",
    ".test.jsx",
    ".spec.jsx",
    ".test.mjs",
    ".spec.mjs",
    ".test.cjs",
    ".spec.cjs",
    "_test.py",
    "Tests.cs",
    "Test.cs",
];

// DR-5, DR-14: a `.d.ts` declaration is never analyzed, and the suffix is looked up
// with Python Path.suffix rules.
pub fn language_of(path: &Path) -> Option<Language> {
    let name = file_name_of(path);
    if name.ends_with(".d.ts") {
        return None;
    }
    let ext = suffix_of(&name);
    EXTENSIONS
        .iter()
        .find(|(known, _)| *known == ext)
        .map(|(_, language)| *language)
}

// DR-6: test detection uses the file name and every path component.
pub fn is_test_file(path: &Path) -> bool {
    is_test_name(&file_name_of(path))
        || path
            .components()
            .any(|part| is_test_dir_part(part.as_os_str()))
        || is_csharp_test_path(path)
        || is_blood_test_path(path)
}

/// DR-20 (D10): a `.cs` file is a test file when a path part ends in `.Tests` or `.Test`.
/// No other file kind reads this rule. The names `Tests.cs` and `Test.cs` are in
/// `TEST_SUFFIXES`, so only a `.cs` file can match them.
fn is_csharp_test_path(path: &Path) -> bool {
    if language_of(path) != Some(Language::CSharp) {
        return false;
    }
    path.components().any(|part| match part {
        Component::Normal(name) => name
            .to_str()
            .is_some_and(|text| text.ends_with(".Tests") || text.ends_with(".Test")),
        _ => false,
    })
}

/// DR-21: a `.blood` file is a test file when its name is `tests.blood` or ends in
/// `_tests.blood` or `_spec.blood`. No other file kind reads this rule.
fn is_blood_test_path(path: &Path) -> bool {
    if language_of(path) != Some(Language::Blood) {
        return false;
    }
    let name = file_name_of(path);
    name == "tests.blood" || name.ends_with("_tests.blood") || name.ends_with("_spec.blood")
}

pub fn is_skip_dir_name(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

// DR-6: `dryer` skips both skip-dirs and test-dirs during the walk.
fn skipped_dir(name: &str) -> bool {
    is_skip_dir_name(name) || TEST_DIRS.contains(&name)
}

fn is_test_name(name: &str) -> bool {
    name == "conftest.py"
        || (name.starts_with("test_") && name.ends_with(".py"))
        || TEST_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
}

fn is_test_dir_part(part: &OsStr) -> bool {
    part.to_str().is_some_and(|text| TEST_DIRS.contains(&text))
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

// Python Path.suffix: the text from the last dot, unless the dot is the first
// byte of the name. A trailing dot gives ".", which matches no extension.
fn suffix_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(index) if index > 0 => &name[index..],
        _ => "",
    }
}

// DR-6: os.walk semantics. Symlinked directories are listed but never entered.
fn walk(root: &Path) -> Vec<PathBuf> {
    match fs::metadata(root) {
        Ok(meta) if meta.is_file() => vec![root.to_path_buf()],
        Ok(meta) if meta.is_dir() => {
            let mut found = Vec::new();
            walk_dir(root, &mut found, Below::default());
            found
        }
        _ => Vec::new(),
    }
}

/// DR-21: `.blood` and `.blood-cov` hold generated Blood sources.
pub fn is_blood_output_dir(name: &str) -> bool {
    name == ".blood" || name == ".blood-cov"
}

/// Directories on the current path that hide generated sources of one language.
#[derive(Clone, Copy, Default)]
struct Below {
    obj: bool,
    blood: bool,
}

impl Below {
    fn enter(self, name: &str) -> Self {
        Self {
            obj: self.obj || name == "obj",
            blood: self.blood || is_blood_output_dir(name),
        }
    }

    fn hides(self, path: &Path) -> bool {
        match language_of(path) {
            Some(Language::CSharp) => self.obj,
            Some(Language::Blood) => self.blood,
            _ => false,
        }
    }
}

fn walk_dir(dir: &Path, found: &mut Vec<PathBuf>, below: Below) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() && fs::metadata(&path).is_ok_and(|meta| meta.is_dir()) {
            continue;
        }
        if kind.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !skipped_dir(&name) {
                walk_dir(&path, found, below.enter(&name));
            }
        } else {
            keep_file(path, found, below);
        }
    }
}

fn keep_file(path: PathBuf, found: &mut Vec<PathBuf>, below: Below) {
    if below.hides(&path) {
        return;
    }
    if language_of(&path).is_some() && !is_test_file(&path) {
        found.push(path);
    }
}

// DR-6: every root is walked, each file is resolved, then the list is
// deduplicated and sorted by its posix string.
pub fn iter_source_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = roots
        .iter()
        .flat_map(|root| walk(root))
        .map(|path| resolve(&path))
        .collect();
    files.sort_by_cached_key(|path| posix(path));
    files.dedup_by_key(|path| posix(path.as_path()));
    files
}

// Python Path.resolve() (non-strict). Each prefix is canonicalized while it
// exists; `..` pops the already-resolved prefix.
pub fn resolve(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut resolved = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            other => resolved.push(other.as_os_str()),
        }
        if let Ok(real) = fs::canonicalize(&resolved) {
            resolved = real;
        }
    }
    resolved
}

pub fn posix(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, "x = 1\n").expect("write");
    }

    fn project() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let proj = tmp.path().join("proj");
        fs::create_dir(&proj).expect("proj");
        (tmp, proj)
    }

    // DR-5
    #[test]
    fn dr5_language_of_maps_every_known_extension() {
        for (ext, language) in EXTENSIONS {
            let name = format!("src/file{ext}");
            assert_eq!(language_of(Path::new(&name)), Some(*language), "{name}");
        }
    }

    // DR-5
    #[test]
    fn dr5_language_of_matches_python_language_detection() {
        assert_eq!(
            language_of(Path::new("src/app/core.clj")),
            Some(Language::Clojure)
        );
        assert_eq!(
            language_of(Path::new("src/app/core.cljd")),
            Some(Language::Clojure)
        );
        assert_eq!(language_of(Path::new("Widget.java")), Some(Language::Java));
        assert_eq!(language_of(Path::new("board.go")), Some(Language::Go));
        assert_eq!(
            language_of(Path::new("ui/view.tsx")),
            Some(Language::TypeScript)
        );
        assert_eq!(language_of(Path::new("src/lib.rs")), Some(Language::Rust));
        assert_eq!(
            language_of(Path::new("src/dryer/cli.py")),
            Some(Language::Python)
        );
        assert_eq!(language_of(Path::new("types.d.ts")), None);
        assert_eq!(language_of(Path::new("notes.md")), None);
    }

    // DR-5: Python Path.suffix has no suffix for a bare dot-name, and is case-sensitive.
    #[test]
    fn dr5_language_of_follows_python_suffix_rules() {
        assert_eq!(language_of(Path::new(".py")), None);
        assert_eq!(language_of(Path::new(".bashrc")), None);
        assert_eq!(language_of(Path::new("a.b.py")), Some(Language::Python));
        assert_eq!(language_of(Path::new("App.PY")), None);
    }

    // DR-6
    #[test]
    fn dr6_is_test_file_recognizes_test_names() {
        let names = [
            "pkg/foo_test.go",
            "src/app_test.clj",
            "src/app_test.cljc",
            "src/app_test.cljs",
            "src/app_test.cljd",
            "src/app_test.bb",
            "ui/a.test.ts",
            "ui/a.spec.ts",
            "ui/a.test.tsx",
            "ui/a.spec.tsx",
            "ui/a.test.mts",
            "ui/a.spec.mts",
            "ui/a.test.cts",
            "ui/a.spec.cts",
            "tests/conftest.py",
            "pkg/foo_test.py",
            "pkg/test_foo.py",
            "tests/app.py",
        ];
        for name in names {
            assert!(is_test_file(Path::new(name)), "{name}");
        }
        assert!(!is_test_file(Path::new("src/app.py")));
    }

    // DR-6: every path component counts, including the file's own directories.
    #[test]
    fn dr6_is_test_file_checks_every_path_component() {
        assert!(is_test_file(Path::new("spec/s.py")));
        assert!(is_test_file(Path::new("__tests__/a.ts")));
        assert!(is_test_file(Path::new("/x/tests/app.py")));
        assert!(!is_test_file(Path::new("testdata/x.go")));
    }

    // DR-6
    #[test]
    fn dr6_skip_dir_names_match_the_python_set() {
        assert!(is_skip_dir_name("node_modules"));
        assert!(is_skip_dir_name("testdata"));
        assert!(!is_skip_dir_name("src"));
        assert!(!is_skip_dir_name("tests"));
    }

    // DR-6: skipped and test-directory files never reach the result.
    #[test]
    fn dr6_iter_source_files_skips_skipped_dirs_and_test_files() {
        let (_tmp, proj) = project();
        for rel in [
            "src/app.py",
            "src/foo_test.py",
            "target/app.py",
            "tests/app.py",
            "src/app.test.cts",
            "src/app.spec.cts",
            "src/widget.cts",
            "node_modules/pkg/index.ts",
            "vendor/v.go",
            "testdata/t.go",
            "__pycache__/p.py",
            "pkg/bar_test.go",
            "web/app.spec.ts",
            "src/test_x.py",
            "conftest.py",
            "spec/s.py",
            "test/t.py",
            "notes.md",
        ] {
            write(&proj, rel);
        }
        let found = iter_source_files(std::slice::from_ref(&proj));
        assert_eq!(
            found,
            vec![
                resolve(&proj.join("src/app.py")),
                resolve(&proj.join("src/widget.cts"))
            ]
        );
    }

    // DR-14
    #[test]
    fn dr14_language_of_reads_javascript_as_typescript() {
        for name in ["a/b.js", "b.jsx", "b.mjs", "b.cjs"] {
            assert_eq!(
                language_of(Path::new(name)),
                Some(Language::TypeScript),
                "{name}"
            );
        }
        assert_eq!(language_of(Path::new("types.d.ts")), None);
        assert_eq!(language_of(Path::new("x.json")), None);
        assert_eq!(language_of(Path::new("x.JS")), None);
    }

    // DR-14
    #[test]
    fn dr14_is_test_file_recognizes_javascript_test_names() {
        for name in [
            "ui/a.test.js",
            "ui/a.spec.js",
            "ui/a.test.jsx",
            "ui/a.spec.jsx",
            "ui/a.test.mjs",
            "ui/a.spec.mjs",
            "ui/a.test.cjs",
            "ui/a.spec.cjs",
        ] {
            assert!(is_test_file(Path::new(name)), "{name}");
        }
        for name in ["src/app.js", "src/app.jsx"] {
            assert!(!is_test_file(Path::new(name)), "{name}");
        }
    }

    // DR-14
    #[test]
    fn dr14_iter_source_files_keeps_javascript_and_skips_its_tests() {
        let (_tmp, proj) = project();
        for rel in [
            "src/a.jsx",
            "src/b.js",
            "src/c.mjs",
            "src/d.cjs",
            "src/a.test.jsx",
            "src/b.spec.js",
            "src/types.d.ts",
        ] {
            write(&proj, rel);
        }
        let found = iter_source_files(std::slice::from_ref(&proj));
        assert_eq!(
            found,
            vec![
                resolve(&proj.join("src/a.jsx")),
                resolve(&proj.join("src/b.js")),
                resolve(&proj.join("src/c.mjs")),
                resolve(&proj.join("src/d.cjs"))
            ]
        );
    }

    // DR-20, R35 (D14): a `.cs` file below a folder named `obj` is left out.
    #[test]
    fn dr20_csharp_obj_is_skipped() {
        let (_tmp, proj) = project();
        for rel in [
            "src/Demo/Board.cs",
            "src/Demo/obj/Demo.AssemblyInfo.cs",
            "src/Demo/obj/nested/More.cs",
        ] {
            write(&proj, rel);
        }
        let found = iter_source_files(std::slice::from_ref(&proj));
        assert_eq!(found, vec![resolve(&proj.join("src/Demo/Board.cs"))]);
    }

    // DR-20, R35 (D14): the `obj` rule applies to C# files only.
    #[test]
    fn dr20_csharp_obj_rule_leaves_other_languages_alone() {
        let (_tmp, proj) = project();
        for rel in [
            "src/Demo/obj/helper.py",
            "src/Demo/obj/helper.go",
            "src/Demo/obj/Board.cs",
        ] {
            write(&proj, rel);
        }
        let mut expected = vec![
            resolve(&proj.join("src/Demo/obj/helper.go")),
            resolve(&proj.join("src/Demo/obj/helper.py")),
        ];
        expected.sort_by_key(|path| posix(path));
        assert_eq!(iter_source_files(std::slice::from_ref(&proj)), expected);
    }

    // DR-21: `.blood` files are Blood and the Blood test names are test files.
    #[test]
    fn dr21_blood_extension_and_test_names() {
        assert_eq!(
            language_of(Path::new("src/line.blood")),
            Some(Language::Blood)
        );
        for name in ["tests.blood", "src/line_tests.blood", "src/line_spec.blood"] {
            assert!(is_test_file(Path::new(name)), "{name}");
        }
        for name in [
            "src/line.blood",
            "src/xtests.blood",
            "src/line_tests.rs",
            "tests.rs",
        ] {
            assert!(!is_test_file(Path::new(name)), "{name}");
        }
    }

    // DR-21: `.blood` and `.blood-cov` hide Blood sources only, and a file named x.blood
    // in another folder is not affected by the rule.
    #[test]
    fn dr21_blood_output_dirs_leave_out_blood_sources_only() {
        let (_tmp, proj) = project();
        for rel in [
            "src/a.blood",
            "x.blood",
            ".blood/hidden.blood",
            ".blood/helper.py",
            ".blood-cov/work/copy.blood",
            ".blood-cov/work/helper.py",
        ] {
            write(&proj, rel);
        }
        let mut expected = vec![
            resolve(&proj.join(".blood-cov/work/helper.py")),
            resolve(&proj.join(".blood/helper.py")),
            resolve(&proj.join("src/a.blood")),
            resolve(&proj.join("x.blood")),
        ];
        expected.sort_by_key(|path| posix(path));
        assert_eq!(iter_source_files(std::slice::from_ref(&proj)), expected);
    }

    // DR-20, R36 (D10): a `.cs` file is a test file by its name or by a path part that ends
    // in `.Tests` or `.Test`. No other language reads these rules.
    #[test]
    fn dr20_csharp_files_and_test_files() {
        for name in [
            "src/Demo/BoardTests.cs",
            "src/Demo/BoardTest.cs",
            "tests/Board.cs",
            "tests/Demo.Tests/Board.cs",
            "src/Demo.Tests/Board.cs",
            "src/Demo.Test/Board.cs",
        ] {
            assert!(is_test_file(Path::new(name)), "{name}");
        }
        for name in [
            "src/Demo/Board.cs",
            "src/Demo/Testing.cs",
            "src/Demo/Contest.cs",
        ] {
            assert!(!is_test_file(Path::new(name)), "{name}");
        }
        for name in [
            "src/FooTests.py",
            "src/Demo.Tests/board.py",
            "src/Demo.Test/board.go",
            "src/BoardTest.java",
        ] {
            assert!(!is_test_file(Path::new(name)), "{name}");
        }
        assert_eq!(
            language_of(Path::new("src/Demo/Board.cs")),
            Some(Language::CSharp)
        );
    }

    // DR-6: a symlinked directory is listed by os.walk but never entered.
    #[cfg(unix)]
    #[test]
    fn dr6_iter_source_files_does_not_follow_symlinked_directories() {
        let (_tmp, proj) = project();
        write(&proj, "real/inner.py");
        std::os::unix::fs::symlink(proj.join("real"), proj.join("linked")).expect("symlink");
        let found = iter_source_files(std::slice::from_ref(&proj));
        assert_eq!(found, vec![resolve(&proj.join("real/inner.py"))]);
    }

    // DR-6: two paths that resolve to one file produce one entry.
    #[cfg(unix)]
    #[test]
    fn dr6_iter_source_files_keeps_one_entry_per_resolved_file() {
        let (_tmp, proj) = project();
        write(&proj, "real/inner.py");
        std::os::unix::fs::symlink(proj.join("real/inner.py"), proj.join("alias.py"))
            .expect("symlink");
        let found = iter_source_files(std::slice::from_ref(&proj));
        assert_eq!(found, vec![resolve(&proj.join("real/inner.py"))]);
    }

    // DR-6: a missing root contributes nothing.
    #[test]
    fn dr6_iter_source_files_returns_empty_for_missing_root() {
        let (_tmp, proj) = project();
        assert!(iter_source_files(&[proj.join("missing")]).is_empty());
    }

    // DR-6: a file root is returned without the language or test filter.
    #[test]
    fn dr6_iter_source_files_returns_a_file_root_without_filtering() {
        let (_tmp, proj) = project();
        write(&proj, "notes.md");
        assert_eq!(
            iter_source_files(&[proj.join("notes.md")]),
            vec![resolve(&proj.join("notes.md"))]
        );
    }

    // DR-6: resolve keeps a nonexistent child under the real parent.
    #[test]
    fn dr6_resolve_appends_a_nonexistent_child_to_the_real_parent() {
        let (_tmp, proj) = project();
        let real = fs::canonicalize(&proj).expect("canonical");
        assert_eq!(resolve(&proj.join("nope.py")), real.join("nope.py"));
    }

    // DR-6: resolve collapses `..` after the prefix has been resolved.
    #[test]
    fn dr6_resolve_collapses_parent_segments() {
        let (_tmp, proj) = project();
        fs::create_dir(proj.join("a")).expect("a");
        let real = fs::canonicalize(&proj).expect("canonical");
        assert_eq!(resolve(&proj.join("a/../b")), real.join("b"));
    }

    // DR-6
    #[test]
    fn dr6_posix_renders_forward_slashes() {
        assert_eq!(posix(Path::new("a/b.py")), "a/b.py");
    }
}
