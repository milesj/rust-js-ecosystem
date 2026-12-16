use super::range::*;
use super::workspace::*;
use regex::Regex;
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::LazyLock;
use thiserror::Error;
use version_spec::{Clause, Op, Range, Requirement, SpecError, Version};

static PROTOCOL: LazyLock<Regex> = LazyLock::new(|| Regex::new("^(?<protocol>[a-z+]+):").unwrap());

static GITHUB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^(?<owner>[A-Za-z0-9_.-]+)/(?<repo>[A-Za-z0-9_.-]+)(?:#(?<commit>.+))?$").unwrap()
});

// SCP-like git URLs without a protocol, like `git@github.com:npm/cli.git`
static GIT_SCP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Za-z0-9_.-]+@[A-Za-z0-9_.-]+:").unwrap());

// npm ignores a `v` prefix on a version or range, like `v1.2.3`, `v1.x`, or `v1 <3`,
// while anything else is a tag, like `v1-latest` or `vnext`
static PREFIXED_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^v[0-9]+(?:[.](?:[0-9]+|[xX*])(?:[.](?:[0-9]+(?:[-+][0-9A-Za-z.+-]+)?|[xX*]))?)?$")
        .unwrap()
});

// https://docs.npmjs.com/cli/v10/configuring-npm/package-json#local-paths
fn is_local_path(value: &str) -> bool {
    let bytes = value.as_bytes();

    value.starts_with(['.', '/', '\\'])
        || value.starts_with("~/")
        // Windows drives, like `C:\`
        || bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\')
}

// While npm treats `deps/foo.tgz` as a GitHub repository, other package managers don't
fn is_local_tarball(value: &str) -> bool {
    let value = value.to_ascii_lowercase();

    !value.contains([':', '#'])
        && (value.ends_with(".tgz") || value.ends_with(".tar.gz") || value.ends_with(".tar"))
}

fn parse_git(value: &str) -> VersionProtocol {
    let (url, reference) = match value.split_once('#') {
        Some((url, reference)) => (url, Some(reference.to_owned())),
        None => (value, None),
    };

    VersionProtocol::Git {
        reference,
        url: url.to_owned(),
    }
}

// A range with a single requirement is unwrapped, like `^1.2` or `>=1`,
// while anything else remains a range, like `>=1 <2` or `^1 || ^2`
fn from_range(mut range: Range) -> VersionProtocol {
    if range.clauses.is_empty() {
        return VersionProtocol::Requirement(Requirement {
            op: Op::Wildcard,
            ..Default::default()
        });
    }

    if range.clauses.len() == 1
        && let Clause::Only(req) = &mut range.clauses[0]
    {
        return VersionProtocol::Requirement(std::mem::take(req));
    }

    VersionProtocol::Range(range)
}

#[derive(Debug, Error)]
#[cfg_attr(feature = "miette", derive(miette::Diagnostic))]
pub enum VersionProtocolError {
    #[error(transparent)]
    #[cfg_attr(feature = "miette", diagnostic(code(package_json::version::invalid)))]
    Spec(#[from] SpecError),

    #[error(transparent)]
    #[cfg_attr(feature = "miette", diagnostic(transparent))]
    Workspace(#[from] WorkspaceProtocolError),
}

// https://docs.npmjs.com/cli/v10/configuring-npm/package-json#dependencies
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(into = "String"))]
pub enum VersionProtocol {
    Alias(String),
    Catalog(Option<String>),
    CustomProtocol(String, String),
    Exec(PathBuf),
    File(PathBuf),
    Git {
        reference: Option<String>,
        url: String,
    },
    GitHub {
        reference: Option<String>,
        owner: String,
        repo: String,
    },
    Link(PathBuf),
    Patch(String),
    Path(PathBuf),
    Portal(PathBuf),
    Range(Range),
    Requirement(Requirement),
    Tag(String),
    Url(String),
    Version(Version),
    Workspace(WorkspaceProtocol),

    // Fallback case instead of hard failing!
    Unknown(String),
}

impl VersionProtocol {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, VersionProtocolError> {
        Self::from_str(value.as_ref())
    }
}

impl FromStr for VersionProtocol {
    type Err = VersionProtocolError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();

        if matches!(value, "" | "*" | "x" | "X") {
            return Ok(VersionProtocol::Requirement(Requirement::parse("*")?));
        }

        // Before protocols, as a Windows drive looks like one, like `c:/`
        if is_local_path(value) {
            return Ok(VersionProtocol::Path(PathBuf::from(value)));
        }

        if let Some(caps) = PROTOCOL.captures(value) {
            let protocol = caps.name("protocol").unwrap().as_str();
            let index = protocol.len();

            match protocol {
                "catalog" => {
                    return Ok(VersionProtocol::Catalog(if index == value.len() - 1 {
                        None
                    } else {
                        Some(String::from(&value[index + 1..]))
                    }));
                }
                "http" | "https" => {
                    return Ok(VersionProtocol::Url(value.to_owned()));
                }
                "git" | "git+ssh" | "git+http" | "git+https" | "git+file"
                // Hosted git shorthands
                | "bitbucket" | "gist" | "github" | "gitlab" => {
                    return Ok(parse_git(value));
                }
                "exec" => {
                    return Ok(VersionProtocol::Exec(PathBuf::from(&value[index + 1..])));
                }
                "file" => {
                    return Ok(VersionProtocol::File(PathBuf::from(&value[index + 1..])));
                }
                "link" => {
                    return Ok(VersionProtocol::Link(PathBuf::from(&value[index + 1..])));
                }
                "patch" => {
                    return Ok(VersionProtocol::Patch(String::from(&value[index + 1..])));
                }
                "portal" => {
                    return Ok(VersionProtocol::Portal(PathBuf::from(&value[index + 1..])));
                }
                "workspace" => {
                    return Ok(VersionProtocol::Workspace(WorkspaceProtocol::parse(
                        &value[index + 1..],
                    )?));
                }
                "jsr" | "npm" => {
                    return Ok(VersionProtocol::Alias(value.to_owned()));
                }
                custom => {
                    if !value.contains("//") {
                        return Ok(VersionProtocol::CustomProtocol(
                            custom.to_owned(),
                            value[index + 1..].to_owned(),
                        ));
                    }
                }
            }
        }

        if GIT_SCP.is_match(value) {
            return Ok(parse_git(value));
        }

        // Before GitHub and tags, as a file name looks like one, like `foo.tgz`
        if is_local_tarball(value) {
            return Ok(VersionProtocol::Path(PathBuf::from(value)));
        }

        if let Some(caps) = GITHUB.captures(value) {
            return Ok(VersionProtocol::GitHub {
                owner: caps.name("owner").unwrap().as_str().to_owned(),
                repo: caps.name("repo").unwrap().as_str().to_owned(),
                reference: caps.name("commit").map(|c| c.as_str().to_owned()),
            });
        }

        if value.contains(" - ") || value.contains("||") {
            return Ok(from_range(parse_range(value)?));
        }

        // Better way to capture tags?
        if value.chars().next().is_some_and(|ch| ch.is_alphabetic())
            && !value
                .split_whitespace()
                .next()
                .is_some_and(|version| PREFIXED_VERSION.is_match(version))
        {
            return Ok(VersionProtocol::Tag(value.to_owned()));
        }

        if let Ok(version) = Version::parse(value) {
            return Ok(VersionProtocol::Version(version));
        }

        match parse_range(value) {
            Ok(range) => Ok(from_range(range)),
            Err(error) => {
                if value.contains(['^', '~', '>', '<', '=']) {
                    Err(error.into())
                } else {
                    Ok(VersionProtocol::Unknown(value.to_owned()))
                }
            }
        }
    }
}

// Deserializing never fails, so that one dependency we can't parse doesn't
// fail the whole `package.json`, including values that aren't a string.
// Use `parse` or `from_str` for the error.
impl<'de> Deserialize<'de> for VersionProtocol {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match serde_json::Value::deserialize(deserializer)? {
            serde_json::Value::String(value) => {
                Self::from_str(&value).unwrap_or(Self::Unknown(value))
            }
            value => Self::Unknown(value.to_string()),
        })
    }
}

impl TryFrom<String> for VersionProtocol {
    type Error = VersionProtocolError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Ok(Self::from_str(&value).unwrap_or(VersionProtocol::Unknown(value)))
    }
}

impl From<VersionProtocol> for String {
    fn from(value: VersionProtocol) -> String {
        value.to_string()
    }
}

impl fmt::Display for VersionProtocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                VersionProtocol::Alias(value) => value.to_owned(),
                VersionProtocol::Catalog(value) =>
                    format!("catalog:{}", value.as_deref().unwrap_or_default()),
                VersionProtocol::CustomProtocol(protocol, value) => format!("{protocol}:{value}"),
                VersionProtocol::Exec(path) => format!("exec:{}", path.display()),
                VersionProtocol::File(path) => format!("file:{}", path.display()),
                VersionProtocol::Git { reference, url } => reference
                    .as_ref()
                    .map(|c| format!("{url}#{c}"))
                    .unwrap_or_else(|| url.to_owned()),
                VersionProtocol::GitHub {
                    reference,
                    owner,
                    repo,
                } => {
                    let github = format!("{owner}/{repo}");

                    reference
                        .as_ref()
                        .map(|c| format!("{github}#{c}"))
                        .unwrap_or_else(|| github)
                }
                VersionProtocol::Link(path) => format!("link:{}", path.display()),
                VersionProtocol::Patch(patch) => format!("patch:{patch}"),
                VersionProtocol::Path(path) => path.display().to_string(),
                VersionProtocol::Portal(path) => format!("portal:{}", path.display()),
                VersionProtocol::Range(range) => format_range(range),
                VersionProtocol::Requirement(req) => req.to_string(),
                VersionProtocol::Tag(tag) => tag.to_owned(),
                VersionProtocol::Url(url) => url.to_owned(),
                VersionProtocol::Version(ver) => ver.to_string(),
                VersionProtocol::Workspace(ws) => format!("workspace:{ws}"),
                VersionProtocol::Unknown(value) => value.to_owned(),
            }
        )
    }
}
