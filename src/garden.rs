// Garden manifest — `Garden.toml` loading and typed configuration.

use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub garden: GardenMeta,
    #[serde(default)]
    pub paths: Paths,
    #[serde(default)]
    pub build: Build,
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default)]
    pub taxonomy: Taxonomy,
    #[serde(default)]
    pub collections: HashMap<String, Collection>,
    #[serde(default)]
    pub links: Links,
    #[serde(default)]
    pub feed: Feed,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
    #[serde(default)]
    pub serve: Serve,
}

#[derive(Debug, Deserialize)]
pub struct GardenMeta {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Paths {
    #[serde(default = "default_source")]
    pub source: PathBuf,
    #[serde(default = "default_output")]
    pub output: PathBuf,
    #[serde(default)]
    pub assets: Option<PathBuf>,
    #[serde(default)]
    pub include: Option<PathBuf>,
}

fn default_source() -> PathBuf {
    PathBuf::from(".")
}
fn default_output() -> PathBuf {
    PathBuf::from("_site")
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            source: default_source(),
            output: default_output(),
            assets: None,
            include: None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Build {
    #[serde(default = "default_backend")]
    pub backend: String,
    #[serde(default = "default_true")]
    pub type_check: bool,
    #[serde(default)]
    pub source_maps: bool,
    #[serde(default)]
    pub strict: bool,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default = "default_extensions")]
    pub extensions: Vec<String>,
}

fn default_backend() -> String {
    "html".into()
}
fn default_true() -> bool {
    true
}
fn default_extensions() -> Vec<String> {
    vec![".tnd".into(), ".tns".into()]
}

impl Default for Build {
    fn default() -> Self {
        Self {
            backend: default_backend(),
            type_check: true,
            source_maps: false,
            strict: false,
            exclude: Vec::new(),
            extensions: default_extensions(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct Metadata {
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    /// Arbitrary extra key-value pairs forwarded to templates.
    #[serde(default)]
    pub extra: HashMap<String, toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Taxonomy {
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub strict: bool,
}

#[derive(Debug, Deserialize)]
pub struct Collection {
    pub pattern: String,
    #[serde(default)]
    pub sort_by: Option<String>,
    #[serde(default = "default_order")]
    pub order: String,
}

fn default_order() -> String {
    "asc".into()
}

#[derive(Debug, Deserialize)]
pub struct Links {
    #[serde(default = "default_true")]
    pub check_internal: bool,
    #[serde(default)]
    pub check_external: bool,
    #[serde(default = "default_true")]
    pub backlinks: bool,
}

impl Default for Links {
    fn default() -> Self {
        Self {
            check_internal: true,
            check_external: false,
            backlinks: true,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Feed {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_feed_format")]
    pub format: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_feed_limit")]
    pub limit: usize,
}

fn default_feed_format() -> String {
    "atom".into()
}
fn default_feed_limit() -> usize {
    20
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            enabled: false,
            format: default_feed_format(),
            title: None,
            limit: default_feed_limit(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Plugin {
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct Serve {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub open: bool,
    #[serde(default = "default_true")]
    pub watch: bool,
}

fn default_port() -> u16 {
    3000
}

impl Default for Serve {
    fn default() -> Self {
        Self {
            port: default_port(),
            open: false,
            watch: true,
        }
    }
}

impl std::str::FromStr for Manifest {
    type Err = ManifestError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        toml::from_str(s).map_err(ManifestError::Parse)
    }
}

impl Manifest {
    pub fn from_path(path: &Path) -> Result<Self, ManifestError> {
        let contents = std::fs::read_to_string(path).map_err(|err| ManifestError::Io {
            path: path.to_path_buf(),
            source: err,
        })?;
        contents.parse()
    }

    pub fn discover(start: &Path) -> Option<PathBuf> {
        let mut dir = if start.is_file() {
            start.parent()?.to_path_buf()
        } else {
            start.to_path_buf()
        };
        loop {
            let candidate = dir.join("Garden.toml");
            if candidate.is_file() {
                return Some(candidate);
            }
            if !dir.pop() {
                return None;
            }
        }
    }
}

#[derive(Debug)]
pub enum ManifestError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse(toml::de::Error),
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManifestError::Io { path, source } => {
                write!(f, "failed to read {}: {source}", path.display())
            }
            ManifestError::Parse(err) => write!(f, "invalid Garden.toml: {err}"),
        }
    }
}

impl std::error::Error for ManifestError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_manifest() {
        let m: Manifest = r#"
            [garden]
            name = "tiny"
            "#
        .parse()
        .unwrap();
        assert_eq!(m.garden.name, "tiny");
        assert_eq!(m.paths.output, PathBuf::from("_site"));
        assert_eq!(m.build.backend, "html");
        assert!(m.build.type_check);
    }

    #[test]
    fn full_manifest_round_trip() {
        let toml_str = include_str!("../tests/gardens/Garden.toml");
        let m: Manifest = toml_str.parse().unwrap();
        assert_eq!(m.garden.name, "my-garden");
        assert_eq!(m.paths.source, PathBuf::from("."));
        assert_eq!(m.paths.output, PathBuf::from("_site"));
        assert_eq!(m.build.backend, "html");
        assert_eq!(m.build.exclude.len(), 2);
        assert_eq!(m.taxonomy.tags.len(), 5);
        assert_eq!(m.collections.len(), 2);
        assert!(m.collections.contains_key("posts"));
        assert!(m.collections.contains_key("notes"));
        assert!(m.links.check_internal);
        assert!(m.feed.enabled);
        assert_eq!(m.plugins.len(), 2);
        assert_eq!(m.serve.port, 3000);
        assert_eq!(
            m.metadata.extra.get("theme").and_then(|v| v.as_str()),
            Some("evergreen")
        );
    }

    #[test]
    fn missing_garden_section_errors() {
        let err: Result<Manifest, _> = "[build]\nbackend = \"html\"\n".parse();
        assert!(err.is_err());
    }

    #[test]
    fn discover_finds_manifest() {
        // The test garden has a Garden.toml.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gardens");
        let found = Manifest::discover(&dir);
        assert!(found.is_some());
        assert!(found.unwrap().ends_with("Garden.toml"));
    }
}
