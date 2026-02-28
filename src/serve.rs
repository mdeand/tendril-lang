// Dev server — serves compiled output and watches source files for changes.
//
// Uses `tiny_http` for a lightweight HTTP server and `notify` for
// cross-platform file-system watching.  When a watched file changes the
// garden is rebuilt automatically.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::garden::Manifest;

/// Compile every `.tnd` file under `source` into `output` using the full
/// Tendril pipeline (lex → parse → lower → check → eval → emit).
pub fn build_garden(manifest: &Manifest, garden_root: &Path) -> Result<usize, String> {
    let source_dir = garden_root.join(&manifest.paths.source);
    let output_dir = garden_root.join(&manifest.paths.output);

    std::fs::create_dir_all(&output_dir).map_err(|e| format!("cannot create output dir: {e}"))?;

    // Copy assets if configured.
    if let Some(assets) = &manifest.paths.assets {
        let assets_src = garden_root.join(assets);
        let assets_dst = output_dir.join(assets);
        if assets_src.is_dir() {
            copy_dir_recursive(&assets_src, &assets_dst)
                .map_err(|e| format!("failed to copy assets: {e}"))?;
        }
    }

    let extensions: HashSet<&str> = manifest
        .build
        .extensions
        .iter()
        .map(|s| s.as_str())
        .collect();

    let mut compiled = 0usize;
    let mut errors = Vec::new();

    visit_sources(&source_dir, &mut |path: &Path| {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let dotted = format!(".{ext}");
        if !extensions.contains(dotted.as_str()) {
            return;
        }

        // .tns files are definition-only — skip emission.
        if ext == "tns" {
            return;
        }

        match compile_file(path, garden_root) {
            Ok(Some(html)) => {
                let relative = path.strip_prefix(&source_dir).unwrap_or(path);
                let out_path = output_dir.join(relative).with_extension("html");
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(&out_path, &html) {
                    errors.push(format!("{}: {e}", path.display()));
                } else {
                    compiled += 1;
                }
            }
            Ok(None) => { /* definition-only, no output */ }
            Err(e) => {
                errors.push(format!("{}: {e}", path.display()));
            }
        }
    });

    if !errors.is_empty() {
        for e in &errors {
            eprintln!("  error: {e}");
        }
    }
    Ok(compiled)
}

/// Compile a single `.tnd` file through the full pipeline.
fn compile_file(path: &Path, _garden_root: &Path) -> Result<Option<String>, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("read: {e}"))?;
    let origin = path.display().to_string();

    let kind = crate::dom::FileKind::from_extension(
        path.extension().and_then(|e| e.to_str()).unwrap_or("tnd"),
    );

    let lexer = match kind {
        crate::dom::FileKind::Definitions => crate::lex::Lexer::new_definitions(&source),
        crate::dom::FileKind::Page => crate::lex::Lexer::new(&source),
    };
    let (tokens, lex_errors, rodeo) = lexer.tokenise();

    let (cst, parse_errors) = crate::parse::parse(tokens);
    let (ast, lower_errors) = crate::lower::lower(&cst, &rodeo);

    // Type check.
    let ctx = crate::check::Ctx::with_builtins();
    let (_ctx, type_errors) = crate::check::check_document(&ast, &rodeo, ctx);

    // Evaluate.
    let base_path = path.parent().map(|p| p.to_path_buf());
    let (dom, eval_errors) = match base_path {
        Some(base) => crate::eval::eval_document_with_base(&ast, &rodeo, base),
        None => crate::eval::eval_document(&ast, &rodeo),
    };

    // Collect and render diagnostics.
    let diags = crate::diagnostic::collect_diagnostics(
        &lex_errors,
        &parse_errors,
        &lower_errors,
        &type_errors,
        &eval_errors,
    );

    if !diags.is_empty() {
        let rendered = crate::diagnostic::render_diagnostics(&diags, &source, &origin);
        eprintln!("{rendered}");
    }

    let errors = crate::diagnostic::error_count(&diags);
    if errors > 0 {
        return Err(format!("{errors} error(s)"));
    }

    Ok(crate::emit::html::render(&dom))
}

/// Recursively walk a directory and call `cb` for each file.
fn visit_sources(dir: &Path, cb: &mut dyn FnMut(&Path)) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_sources(&path, cb);
        } else {
            cb(&path);
        }
    }
}

/// Recursively copy a directory.
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

/// Start the dev server: serve `output_dir` over HTTP and watch source files.
pub fn serve(manifest: &Manifest, garden_root: &Path) -> Result<(), String> {
    let port = manifest.serve.port;
    let output_dir = garden_root.join(&manifest.paths.output);
    let do_watch = manifest.serve.watch;

    // Initial build.
    eprintln!("building garden...");
    let count = build_garden(manifest, garden_root)?;
    eprintln!("  compiled {count} page(s) → {}", output_dir.display());

    // Flag to signal a rebuild is needed.
    let dirty = Arc::new(AtomicBool::new(false));

    // Set up file watcher.
    let _watcher = if do_watch {
        Some(setup_watcher(manifest, garden_root, Arc::clone(&dirty))?)
    } else {
        None
    };

    // Start HTTP server.
    let addr = format!("0.0.0.0:{port}");
    let server =
        tiny_http::Server::http(&addr).map_err(|e| format!("cannot bind to {addr}: {e}"))?;
    eprintln!("serving on http://localhost:{port}  (ctrl-c to stop)");

    loop {
        // Check if a rebuild is needed before handling the next request.
        if dirty.swap(false, Ordering::SeqCst) {
            eprintln!("change detected, rebuilding...");
            match build_garden(manifest, garden_root) {
                Ok(n) => eprintln!("  rebuilt {n} page(s)"),
                Err(e) => eprintln!("  rebuild error: {e}"),
            }
        }

        // Accept next request (with timeout so we can check `dirty`).
        let request = match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(req)) => req,
            Ok(None) => continue,
            Err(e) => {
                eprintln!("server error: {e}");
                continue;
            }
        };

        let url_path = request.url().to_string();
        let file_path = resolve_request_path(&output_dir, &url_path);

        if file_path.is_file() {
            let content_type = guess_content_type(&file_path);
            match std::fs::read(&file_path) {
                Ok(data) => {
                    let header =
                        tiny_http::Header::from_bytes("Content-Type", content_type).unwrap();
                    let response = tiny_http::Response::from_data(data).with_header(header);
                    let _ = request.respond(response);
                }
                Err(_) => {
                    let response = tiny_http::Response::from_string("500 Internal Server Error")
                        .with_status_code(500);
                    let _ = request.respond(response);
                }
            }
        } else {
            let response = tiny_http::Response::from_string("404 Not Found").with_status_code(404);
            let _ = request.respond(response);
        }
    }
}

/// Map a URL path to a filesystem path, defaulting to `index.html`.
fn resolve_request_path(output_dir: &Path, url: &str) -> PathBuf {
    let cleaned = url.trim_start_matches('/');
    let candidate = if cleaned.is_empty() {
        output_dir.join("index.html")
    } else {
        output_dir.join(cleaned)
    };

    if candidate.is_dir() {
        candidate.join("index.html")
    } else if !candidate.exists() && candidate.extension().is_none() {
        // Try appending .html for clean URLs.
        let with_html = candidate.with_extension("html");
        if with_html.is_file() {
            return with_html;
        }
        candidate
    } else {
        candidate
    }
}

/// Guess a MIME type from a file extension.
fn guess_content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "application/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("xml") => "application/xml; charset=utf-8",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Set up a file-system watcher that marks `dirty` when relevant files change.
fn setup_watcher(
    manifest: &Manifest,
    garden_root: &Path,
    dirty: Arc<AtomicBool>,
) -> Result<RecommendedWatcher, String> {
    let extensions: Vec<String> = manifest
        .build
        .extensions
        .iter()
        .map(|s| s.trim_start_matches('.').to_string())
        .collect();

    let output_dir = garden_root.join(&manifest.paths.output);

    let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
        if let Ok(event) = res {
            let dominated = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            );
            if !dominated {
                return;
            }
            let dominated_path = event.paths.iter().any(|p| {
                // Ignore changes inside the output directory.
                if p.starts_with(&output_dir) {
                    return false;
                }
                // Accept Garden.toml changes.
                if p.file_name().is_some_and(|n| n == "Garden.toml") {
                    return true;
                }
                // Accept source extensions.
                if let Some(ext) = p.extension().and_then(|e| e.to_str())
                    && extensions.iter().any(|e| e == ext)
                {
                    return true;
                }
                // Accept asset files (any extension).
                true
            });
            if dominated_path {
                dirty.store(true, Ordering::SeqCst);
            }
        }
    })
    .map_err(|e| format!("watcher init failed: {e}"))?;

    // Watch the source directory.
    let source_dir = garden_root.join(&manifest.paths.source);
    watcher
        .watch(&source_dir, RecursiveMode::Recursive)
        .map_err(|e| format!("watch source dir: {e}"))?;

    // Watch the assets directory if configured.
    if let Some(assets) = &manifest.paths.assets {
        let assets_dir = garden_root.join(assets);
        if assets_dir.is_dir() {
            let _ = watcher.watch(&assets_dir, RecursiveMode::Recursive);
        }
    }

    // Watch the include directory if configured.
    if let Some(include) = &manifest.paths.include {
        let include_dir = garden_root.join(include);
        if include_dir.is_dir() {
            let _ = watcher.watch(&include_dir, RecursiveMode::Recursive);
        }
    }

    // Watch Garden.toml itself.
    let manifest_path = garden_root.join("Garden.toml");
    if manifest_path.is_file() {
        let _ = watcher.watch(&manifest_path, RecursiveMode::NonRecursive);
    }

    Ok(watcher)
}
