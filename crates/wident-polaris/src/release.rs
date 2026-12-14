//! Polaris's releases on GitHub, as `update` reads them: which one is newest, what it says about
//! itself, and the build of it for this server.

use std::cmp::Ordering;
use std::fmt;

use laravel::time::ToSpan;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Where Polaris is released.
pub const REPOSITORY: &str = "widentonline/wident-polaris-rs";

/// The version this binary is.
pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate's own version is MAJOR.MINOR.PATCH")
}

/// A release's version: `MAJOR.MINOR.PATCH`, from a tag such as `v0.1.1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Read `v1.2.3` or `1.2.3`. A pre-release such as `1.2.3-rc.1` is not a version `update` installs.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().trim_start_matches('v').split('.');
        let version = Self {
            major: parts.next()?.parse().ok()?,
            minor: parts.next()?.parse().ok()?,
            patch: parts.next()?.parse().ok()?,
        };
        parts.next().is_none().then_some(version)
    }

    /// Whether going from `self` to `other` may need more than the binary: before 1.0 a minor
    /// release may change `polaris.toml` or the connector protocol, and after it a major one may.
    pub fn is_breaking_to(&self, other: &Self) -> bool {
        if self.major == 0 && other.major == 0 {
            self.minor != other.minor
        } else {
            self.major != other.major
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// One release, as GitHub's API describes it.
#[derive(Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    /// The release notes: the release's section of CHANGELOG.md.
    #[serde(default)]
    pub body: Option<String>,
    /// The release's page, to read before updating.
    pub html_url: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// A file attached to a release.
#[derive(Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
}

impl Release {
    /// The newest release, or the one with this tag.
    pub async fn fetch(tag: Option<&str>) -> laravel::Result<Self> {
        let url = match tag {
            Some(tag) => format!(
                "https://api.github.com/repos/{REPOSITORY}/releases/tags/v{}",
                tag.trim_start_matches('v')
            ),
            None => format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"),
        };

        let response = laravel::http::client::get(url)
            .accept("application/vnd.github+json")
            .user_agent(format!("wident-polaris/{}", current()))
            .await?;
        if !response.successful() {
            return Err(laravel::Error::msg(match tag {
                Some(tag) => format!("GitHub has no release {tag} of {REPOSITORY}."),
                None => format!(
                    "GitHub did not say which release of {REPOSITORY} is newest (HTTP {}).",
                    response.status()
                ),
            }));
        }

        Ok(response.json()?)
    }

    pub fn version(&self) -> Option<Version> {
        Version::parse(&self.tag_name)
    }

    /// The release's build for this server, as `wident-polaris-v0.1.1-linux-arm64.tar.gz`.
    pub fn archive(&self) -> Option<&Asset> {
        let name = archive_name(&self.tag_name, std::env::consts::OS, std::env::consts::ARCH)?;
        self.assets.iter().find(|asset| asset.name == name)
    }

    /// The release's list of checksums.
    pub fn checksums(&self) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == "SHA256SUMS")
    }

    /// The day it was published, as `2026-12-15`.
    pub fn published_on(&self) -> Option<&str> {
        self.published_at.as_deref().and_then(|at| at.get(..10))
    }
}

/// The name a release gives its build for an operating system and architecture, or `None` when
/// releases carry no build for them.
pub fn archive_name(tag: &str, os: &str, arch: &str) -> Option<String> {
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => return None,
    };
    (os == "linux").then(|| format!("wident-polaris-{tag}-{os}-{arch}.tar.gz"))
}

/// Download a release file.
pub async fn download(asset: &Asset) -> laravel::Result<Vec<u8>> {
    let response = laravel::http::client::get(&asset.browser_download_url)
        .user_agent(format!("wident-polaris/{}", current()))
        .timeout(10.minutes())
        .await?;
    if !response.successful() {
        return Err(laravel::Error::msg(format!(
            "Downloading {} failed (HTTP {}).",
            asset.name,
            response.status()
        )));
    }
    Ok(response.bytes().to_vec())
}

/// Whether `bytes` are the file `name` that `checksums` (a `SHA256SUMS` file) lists.
pub fn verify(checksums: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    let expected = checksums
        .lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(_, file)| file.trim().trim_start_matches('*') == name)
        .map(|(hash, _)| hash.trim().to_lowercase())
        .ok_or_else(|| format!("SHA256SUMS does not list {name}."))?;

    let actual = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();

    match actual.cmp(&expected) {
        Ordering::Equal => Ok(()),
        _ => Err(format!(
            "{name} is not the file the release lists: its SHA-256 is {actual}, the release says {expected}."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_reads_from_a_tag() {
        assert_eq!(
            Version::parse("v0.1.1"),
            Some(Version {
                major: 0,
                minor: 1,
                patch: 1
            })
        );
        assert_eq!(Version::parse("1.2.3").map(|v| v.to_string()), Some("1.2.3".into()));
        assert_eq!(Version::parse("v1.2"), None);
        assert_eq!(Version::parse("v1.2.3-rc.1"), None);
        assert_eq!(Version::parse("v1.2.3.4"), None);
    }

    #[test]
    fn versions_order_by_number_not_text() {
        assert!(Version::parse("0.10.0") > Version::parse("0.9.9"));
        assert!(Version::parse("0.1.1") > Version::parse("0.1.0"));
    }

    #[test]
    fn before_one_a_minor_release_is_breaking_and_a_patch_is_not() {
        let from = Version::parse("0.1.0").unwrap();
        assert!(!from.is_breaking_to(&Version::parse("0.1.7").unwrap()));
        assert!(from.is_breaking_to(&Version::parse("0.2.0").unwrap()));

        let from = Version::parse("1.4.0").unwrap();
        assert!(!from.is_breaking_to(&Version::parse("1.9.0").unwrap()));
        assert!(from.is_breaking_to(&Version::parse("2.0.0").unwrap()));
    }

    #[test]
    fn the_archive_is_named_for_the_server() {
        assert_eq!(
            archive_name("v0.1.1", "linux", "aarch64").as_deref(),
            Some("wident-polaris-v0.1.1-linux-arm64.tar.gz")
        );
        assert_eq!(
            archive_name("v0.1.1", "linux", "x86_64").as_deref(),
            Some("wident-polaris-v0.1.1-linux-x86_64.tar.gz")
        );
        assert_eq!(archive_name("v0.1.1", "macos", "aarch64"), None);
        assert_eq!(archive_name("v0.1.1", "linux", "riscv64"), None);
    }

    #[test]
    fn a_file_is_checked_against_sha256sums() {
        let hash = Sha256::digest(b"polaris")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let sums = format!("{}  other.tar.gz\n{hash}  polaris.tar.gz\n", "0".repeat(64));

        assert!(verify(&sums, "polaris.tar.gz", b"polaris").is_ok());
        assert!(verify(&sums, "polaris.tar.gz", b"tampered").is_err());
        assert!(verify(&sums, "missing.tar.gz", b"polaris").is_err());
    }
}
