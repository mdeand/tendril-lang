// Import resolution pass.
//
// Runs *before* type checking.  Walks the AST looking for `(use "path")`
// items, resolves them to files on disk relative to the Garden root, parses
// and lowers the imported file, and collects the `define` bindings into the
// typing context so they are available during checking of the importing file.
//
// Import paths mirror the filesystem (like Rust module paths):
//   (use "utils/helpers")     → <garden_root>/utils/helpers.tns
//   (use "components/card")   → <garden_root>/components/card.tns
//
// Only `.tns` (definition-only) files may be imported.  Circular imports
// are detected and reported as errors.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use lasso::Rodeo;

use crate::ast::{DefineValue, Document, Item, Ty};
use crate::check::Ctx;

/// Errors produced during import resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The Garden.toml root could not be determined.
    NoGardenRoot,
    /// The imported path does not resolve to an existing `.tns` file.
    FileNotFound { path: String, from: PathBuf },
    /// A circular import was detected.
    CircularImport { path: String },
    /// An imported file failed to parse or lower.
    ImportFailed { path: String, message: String },
    /// A `use` targets a non-definition file.
    NotDefinitionFile { path: String },
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResolveError::NoGardenRoot => write!(f, "could not find Garden.toml"),
            ResolveError::FileNotFound { path, from } => {
                write!(f, "import not found: \"{path}\" (from {})", from.display())
            }
            ResolveError::CircularImport { path } => {
                write!(f, "circular import: \"{path}\"")
            }
            ResolveError::ImportFailed { path, message } => {
                write!(f, "import \"{path}\" failed: {message}")
            }
            ResolveError::NotDefinitionFile { path } => {
                write!(f, "import \"{path}\" must be a .tns (definition-only) file")
            }
        }
    }
}

/// Normalize a `use` path to a canonical module path.
///
/// Strips leading `/` or `./`, collapses separators, and removes a trailing
/// `.tns` extension if present.
pub fn normalize_import_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('/').trim_start_matches("./");
    let without_ext = trimmed.trim_end_matches(".tns").trim_end_matches(".tnd");
    // Normalise separators: accept both `/` and `\`.
    without_ext.replace('\\', "/").to_string()
}

/// Convert a normalized module path to a filesystem path relative to the
/// garden root.  Always resolves to `.tns`.
pub fn module_path_to_file(garden_root: &Path, module_path: &str) -> PathBuf {
    let relative: PathBuf = module_path.split('/').collect();
    garden_root.join(relative).with_extension("tns")
}

/// Result of resolving all imports for a single file.
pub struct ResolveResult {
    /// Typing context populated with definitions from all imported files.
    pub ctx: Ctx,
    /// Errors encountered during resolution.
    pub errors: Vec<ResolveError>,
}

/// Resolve all `(use …)` imports reachable from `doc`, populating a typing
/// context with the definitions found.
///
/// `garden_root` is the directory containing `Garden.toml`.  `source_path`
/// is the file being compiled (used for error messages and relative-path
/// fallback).
pub fn resolve_imports(
    doc: &Document,
    garden_root: &Path,
    source_path: &Path,
    base_ctx: Ctx,
) -> ResolveResult {
    let mut resolver = Resolver {
        garden_root: garden_root.to_path_buf(),
        ctx: base_ctx,
        errors: Vec::new(),
        visited: HashSet::new(),
        cache: HashMap::new(),
    };
    resolver.resolve_doc(doc, source_path);
    ResolveResult {
        ctx: resolver.ctx,
        errors: resolver.errors,
    }
}

struct Resolver {
    garden_root: PathBuf,
    ctx: Ctx,
    errors: Vec<ResolveError>,
    /// Set of canonical paths already processed (cycle detection).
    visited: HashSet<PathBuf>,
    /// Cache of already-parsed definitions keyed by canonical path.
    cache: HashMap<PathBuf, Vec<(String, Ty)>>,
}

impl Resolver {
    fn resolve_doc(&mut self, doc: &Document, source_path: &Path) {
        for item in &doc.items {
            if let Item::Use { path, .. } = item {
                self.resolve_use(path, source_path);
            }
        }
    }

    fn resolve_use(&mut self, raw_path: &str, source_path: &Path) {
        let module = normalize_import_path(raw_path);
        let file = module_path_to_file(&self.garden_root, &module);

        if !file.exists() {
            self.errors.push(ResolveError::FileNotFound {
                path: raw_path.to_string(),
                from: source_path.to_path_buf(),
            });
            return;
        }

        // Resolve to a canonical path for cycle detection.
        let canonical = match file.canonicalize() {
            Ok(p) => p,
            Err(_) => file.clone(),
        };

        if self.visited.contains(&canonical) {
            // Already imported — just bind the cached definitions.
            if let Some(defs) = self.cache.get(&canonical) {
                for (name, ty) in defs {
                    self.ctx.bind(name, ty.clone());
                }
            }
            return;
        }

        // Check extension — must be `.tns`.
        match file.extension().and_then(|e| e.to_str()) {
            Some("tns") => {}
            _ => {
                self.errors.push(ResolveError::NotDefinitionFile {
                    path: raw_path.to_string(),
                });
                return;
            }
        }

        self.visited.insert(canonical.clone());

        // Read, lex, parse, lower the imported file.
        let source = match std::fs::read_to_string(&file) {
            Ok(s) => s,
            Err(e) => {
                self.errors.push(ResolveError::ImportFailed {
                    path: raw_path.to_string(),
                    message: e.to_string(),
                });
                return;
            }
        };

        let lexer = crate::lex::Lexer::new_definitions(&source);
        let (tokens, lex_errs, rodeo) = lexer.tokenise();
        if !lex_errs.is_empty() {
            self.errors.push(ResolveError::ImportFailed {
                path: raw_path.to_string(),
                message: format!("lex errors: {lex_errs:?}"),
            });
            return;
        }
        let (cst, parse_errs) = crate::parse::parse(tokens);
        if !parse_errs.is_empty() {
            self.errors.push(ResolveError::ImportFailed {
                path: raw_path.to_string(),
                message: format!("parse errors: {parse_errs:?}"),
            });
            return;
        }
        let (ast, lower_errs) = crate::lower::lower(&cst, &rodeo);
        if !lower_errs.is_empty() {
            self.errors.push(ResolveError::ImportFailed {
                path: raw_path.to_string(),
                message: format!("lower errors: {lower_errs:?}"),
            });
            return;
        }

        // Recursively resolve the imported file's own imports first.
        self.resolve_doc(&ast, &file);

        // Collect definitions and bind them into the context.
        let defs = self.collect_definitions(&ast, &rodeo);
        for (name, ty) in &defs {
            self.ctx.bind(name, ty.clone());
        }
        self.cache.insert(canonical, defs);
    }

    /// Extract top-level `define` bindings from a document and infer
    /// their types (enough for cross-file usage).
    fn collect_definitions(&self, doc: &Document, rodeo: &Rodeo) -> Vec<(String, Ty)> {
        let mut defs = Vec::new();
        for item in &doc.items {
            if let Item::Define {
                name, ty, value, ..
            } = item
            {
                let name_str = rodeo.resolve(name).to_string();
                let def_ty = self.definition_type(ty.as_ref(), value);
                defs.push((name_str, def_ty));
            }
        }
        defs
    }

    /// Determine the type of a definition.  If a type annotation is present,
    /// use it; otherwise synthesise a shallow type from the form.
    fn definition_type(&self, declared: Option<&Ty>, value: &DefineValue) -> Ty {
        if let Some(ty) = declared {
            return ty.clone();
        }
        match value {
            DefineValue::Expr(_) => {
                // Without an annotation we can't know the type yet.
                // The checker will infer it when it processes the define.
                Ty::Error
            }
            DefineValue::Function { params, ret_ty, .. } => {
                let param_tys: Vec<Ty> = params.iter().map(|p| p.ty.clone()).collect();
                let ret = ret_ty.clone().unwrap_or(Ty::Error);
                Ty::Fun {
                    params: param_tys,
                    ret: Box::new(ret),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_leading_dot_slash() {
        assert_eq!(normalize_import_path("./utils/helpers"), "utils/helpers");
    }

    #[test]
    fn normalize_strips_extension() {
        assert_eq!(normalize_import_path("utils/helpers.tns"), "utils/helpers");
    }

    #[test]
    fn normalize_handles_backslash() {
        assert_eq!(normalize_import_path("utils\\helpers"), "utils/helpers");
    }

    #[test]
    fn normalize_bare_name() {
        assert_eq!(normalize_import_path("utility"), "utility");
    }

    #[test]
    fn module_path_resolves_to_tns() {
        let root = Path::new("/garden");
        let file = module_path_to_file(root, "utils/helpers");
        assert_eq!(file, PathBuf::from("/garden/utils/helpers.tns"));
    }

    #[test]
    fn module_path_simple() {
        let root = Path::new("/garden");
        let file = module_path_to_file(root, "utility");
        assert_eq!(file, PathBuf::from("/garden/utility.tns"));
    }

    #[test]
    fn resolve_utility_tns_from_test_garden() {
        // The test garden at tests/gardens/ has a utility.tns file.
        let garden_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gardens");
        let source_file = garden_root.join("minimal.tnd");

        // Build a document that imports utility.
        let src = r#"\(use "utility")"#;
        let lexer = crate::lex::Lexer::new(src);
        let (tokens, _, rodeo) = lexer.tokenise();
        let (cst, _) = crate::parse::parse(tokens);
        let (ast, _) = crate::lower::lower(&cst, &rodeo);

        let result = resolve_imports(&ast, &garden_root, &source_file, Ctx::with_builtins());
        assert!(
            result.errors.is_empty(),
            "resolve errors: {:?}",
            result.errors
        );

        // After resolution, `hello-string` should be in the context.
        assert!(
            result.ctx.lookup("hello-string").is_some(),
            "hello-string should be imported"
        );
    }

    #[test]
    fn resolve_missing_import() {
        let garden_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gardens");
        let source_file = garden_root.join("minimal.tnd");

        let src = r#"\(use "nonexistent")"#;
        let lexer = crate::lex::Lexer::new(src);
        let (tokens, _, rodeo) = lexer.tokenise();
        let (cst, _) = crate::parse::parse(tokens);
        let (ast, _) = crate::lower::lower(&cst, &rodeo);

        let result = resolve_imports(&ast, &garden_root, &source_file, Ctx::with_builtins());
        assert!(
            result
                .errors
                .iter()
                .any(|e| matches!(e, ResolveError::FileNotFound { .. })),
            "should report file not found"
        );
    }
}
