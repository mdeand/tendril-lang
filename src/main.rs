// Tendril CLI entry point.
//
// Parses command-line arguments, drives the compilation pipeline
// (lex -> parse -> check -> lower -> emit), and reports diagnostics.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "tendril",
    version = "0.1.0",
    about = "The Tendril language toolchain."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Compile the garden to HTML.
    Build {
        /// Path to the garden directory (defaults to current directory).
        path: Option<PathBuf>,
    },
    /// Start a dev server with file watching.
    Serve {
        /// Path to the garden directory (defaults to current directory).
        path: Option<PathBuf>,
        /// Override the port from Garden.toml.
        #[arg(long)]
        port: Option<u16>,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(Command::Build { path }) => cmd_build(path),
        Some(Command::Serve { path, port }) => cmd_serve(path, port),
        None => {
            println!("tendril 0.1.0");
            println!("usage: tendril <build|serve> [options]");
        }
    }
}

fn find_garden(path: Option<PathBuf>) -> (tendril::garden::Manifest, PathBuf) {
    let start = path.unwrap_or_else(|| std::env::current_dir().expect("cannot get cwd"));
    let manifest_path = tendril::garden::Manifest::discover(&start).unwrap_or_else(|| {
        eprintln!(
            "error: could not find Garden.toml in or above {}",
            start.display()
        );
        std::process::exit(1);
    });
    let garden_root = manifest_path
        .parent()
        .expect("Garden.toml has no parent dir")
        .to_path_buf();
    let manifest = tendril::garden::Manifest::from_path(&manifest_path).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(1);
    });
    (manifest, garden_root)
}

fn cmd_build(path: Option<PathBuf>) {
    let (manifest, garden_root) = find_garden(path);
    match tendril::serve::build_garden(&manifest, &garden_root) {
        Ok(n) => {
            let out = garden_root.join(&manifest.paths.output);
            println!("compiled {n} page(s) → {}", out.display());
        }
        Err(e) => {
            eprintln!("build failed: {e}");
            std::process::exit(1);
        }
    }
}

fn cmd_serve(path: Option<PathBuf>, port: Option<u16>) {
    let (mut manifest, garden_root) = find_garden(path);
    if let Some(p) = port {
        manifest.serve.port = p;
    }
    if let Err(e) = tendril::serve::serve(&manifest, &garden_root) {
        eprintln!("serve failed: {e}");
        std::process::exit(1);
    }
}
