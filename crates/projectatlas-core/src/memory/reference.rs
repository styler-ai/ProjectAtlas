//! Portable Memory Atlas selectors. Resolving a reference is a separate operation.

use super::{MemoryContractError, MemoryKey};
use crate::graph::{GraphIdentityText, RepositoryFilePath, RepositoryNodePath, SourceSpan};
use crate::symbols::SymbolKind;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;
use std::path::Path;

/// Maximum UTF-8 bytes for a relative source path.
const MAX_REFERENCE_PATH_BYTES: usize = 1_024;
/// Maximum UTF-8 bytes for a public documentation pointer.
const MAX_DOCUMENTATION_URL_BYTES: usize = 1_024;
/// Maximum bytes in an `OpenSpec` hierarchical task number.
const MAX_TASK_NUMBER_BYTES: usize = 32;
/// Maximum bytes in one logical registry or tracker name component.
const MAX_PORTABLE_NAME_BYTES: usize = 128;

/// Registry and tracker names retain case while excluding paths and command syntax.
fn portable_name(value: &str) -> bool {
    let bytes = value.as_bytes();
    value.len() <= MAX_PORTABLE_NAME_BYTES
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Normalized project-relative path used by Memory Atlas's file and symbol references.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemorySourcePath(RepositoryFilePath);

impl MemorySourcePath {
    /// Borrow the repository path for source navigation.
    #[must_use]
    pub fn path(&self) -> &RepositoryFilePath {
        &self.0
    }
}

impl TryFrom<String> for MemorySourcePath {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        validate_source_path(&value)?;
        RepositoryFilePath::new(Path::new(&value))
            .map(Self)
            .map_err(|_private_path_error| MemoryContractError::InvalidSourcePath)
    }
}

impl From<MemorySourcePath> for String {
    fn from(value: MemorySourcePath) -> Self {
        value.0.into()
    }
}

/// Portable folder path. The exact selected project root is represented by `.`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryFolderPath(RepositoryNodePath);

impl MemoryFolderPath {
    /// Borrow the repository path for folder purpose and graph navigation.
    #[must_use]
    pub fn path(&self) -> &RepositoryNodePath {
        &self.0
    }
}

impl TryFrom<String> for MemoryFolderPath {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value != "." {
            validate_source_path(&value)?;
        }
        RepositoryNodePath::new(Path::new(&value))
            .map(Self)
            .map_err(|_private_path_error| MemoryContractError::InvalidSourcePath)
    }
}

impl From<MemoryFolderPath> for String {
    fn from(value: MemoryFolderPath) -> Self {
        value.0.into()
    }
}

/// Require the same portable spelling on every host and keep rejected values out of errors.
fn validate_source_path(value: &str) -> Result<(), MemoryContractError> {
    if value.len() > MAX_REFERENCE_PATH_BYTES
        || value.starts_with('~')
        || value.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
        || value.chars().any(char::is_control)
        || value.split('/').any(|component| {
            component.is_empty()
                || component.trim() != component
                || crate::windows_verbatim_only_component(component)
        })
    {
        return Err(MemoryContractError::InvalidSourcePath);
    }
    Ok(())
}

/// A trusted registry lookup name. An optional namespace is separated by `:`.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryLogicalRoute(String);

impl MemoryLogicalRoute {
    /// Borrow the logical name for an explicit registry lookup.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MemoryLogicalRoute {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let valid = value.split_once(':').map_or_else(
            || portable_name(&value),
            |(namespace, name)| portable_name(namespace) && portable_name(name),
        );
        if !valid {
            return Err(MemoryContractError::InvalidLogicalRoute);
        }
        Ok(Self(value))
    }
}

impl From<MemoryLogicalRoute> for String {
    fn from(value: MemoryLogicalRoute) -> Self {
        value.0
    }
}

/// An `OpenSpec` checklist identifier such as `2.5`, independent of checklist text.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryTaskNumber(String);

impl MemoryTaskNumber {
    /// Borrow the canonical task identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MemoryTaskNumber {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() > MAX_TASK_NUMBER_BYTES
            || !value.contains('.')
            || value.split('.').any(|component| {
                component.is_empty()
                    || component.starts_with('0')
                    || !component.bytes().all(|byte| byte.is_ascii_digit())
            })
        {
            return Err(MemoryContractError::InvalidTaskNumber);
        }
        Ok(Self(value))
    }
}

impl From<MemoryTaskNumber> for String {
    fn from(value: MemoryTaskNumber) -> Self {
        value.0
    }
}

/// A passive pointer to public documentation with no request credentials or query.
/// The Memory Atlas runtime never opens the URL or resolves its host.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct PublicDocumentationUrl(String);

impl PublicDocumentationUrl {
    /// Borrow the link for explicit display or navigation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PublicDocumentationUrl {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let Some(reference) = value.strip_prefix("https://") else {
            return Err(MemoryContractError::InvalidDocumentationUrl);
        };
        if value.len() > MAX_DOCUMENTATION_URL_BYTES
            || value.contains(['\\', '?', '"', '<', '>'])
            || value
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
            || !documentation_host(reference.split(['/', '#']).next().unwrap_or_default())
        {
            return Err(MemoryContractError::InvalidDocumentationUrl);
        }
        Ok(Self(value))
    }
}

impl From<PublicDocumentationUrl> for String {
    fn from(value: PublicDocumentationUrl) -> Self {
        value.0
    }
}

/// Admit an uncredentialed DNS authority and exclude reserved local destinations.
fn documentation_host(host: &str) -> bool {
    let Some((_, top_level)) = host.rsplit_once('.') else {
        return false;
    };
    host.len() <= 253
        && top_level.len() >= 2
        && top_level.bytes().all(|byte| byte.is_ascii_alphabetic())
        && ![
            "example",
            "internal",
            "invalid",
            "local",
            "localhost",
            "onion",
            "test",
        ]
        .iter()
        .any(|reserved| top_level.eq_ignore_ascii_case(reserved))
        && !host.eq_ignore_ascii_case("home.arpa")
        && !host.to_ascii_lowercase().ends_with(".home.arpa")
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// A numbered issue in the project tracker. An external repository may be named explicitly.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryIssue {
    /// Cross-repository owner and project name, supplied together when present.
    pub repository: Option<MemoryIssueRepository>,
    /// Positive issue identifier assigned by the tracker.
    pub number: NonZeroU32,
}

/// Exact portable spelling of a repository owner or name.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryTrackerName(String);

impl MemoryTrackerName {
    /// Borrow the actual tracker name for link generation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MemoryTrackerName {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !portable_name(&value) {
            return Err(MemoryContractError::InvalidTrackerName);
        }
        Ok(Self(value))
    }
}

impl From<MemoryTrackerName> for String {
    fn from(value: MemoryTrackerName) -> Self {
        value.0
    }
}

/// Optional repository qualification for an issue link.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryIssueRepository {
    /// Original repository owner spelling.
    pub owner: MemoryTrackerName,
    /// Original repository name spelling.
    pub name: MemoryTrackerName,
}

/// Closed pointers used to rejoin exact source or an authoritative artifact.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryReference {
    /// Folder responsibility and graph role.
    Folder {
        /// Portable exact folder.
        path: MemoryFolderPath,
    },
    /// Current source file, with an optional exact range.
    File {
        /// Portable exact file.
        path: MemorySourcePath,
        /// Optional line and column range to verify against current source.
        span: Option<SourceSpan>,
    },
    /// Known symbol identity with an optional prior source anchor.
    Symbol {
        /// Portable file owning the symbol.
        path: MemorySourcePath,
        /// Indexed declaration name.
        name: GraphIdentityText,
        /// Existing graph symbol kind.
        symbol_kind: SymbolKind,
        /// Indexed containing symbol or namespace.
        parent: Option<GraphIdentityText>,
        /// Normalized graph signature that distinguishes overloads.
        signature: GraphIdentityText,
        /// Optional previous line and column range to revalidate.
        span: Option<SourceSpan>,
    },
    /// Authority for issue status and scope.
    Issue {
        /// Issue selector.
        issue: MemoryIssue,
    },
    /// Versioned project specification.
    OpenSpec {
        /// Stable `OpenSpec` change identifier.
        change: MemoryKey,
        /// Optional task in the change checklist.
        task: Option<MemoryTaskNumber>,
    },
    /// Public linked documentation.
    PublicDocumentation {
        /// Bounded HTTPS location to display to the operator.
        url: PublicDocumentationUrl,
    },
    /// Current instructions resolved by the host's trusted skill registry.
    Skill {
        /// Logical skill name.
        selector: MemoryLogicalRoute,
    },
    /// Installed capability resolved by the host's trusted plugin registry.
    Plugin {
        /// Logical plugin or plugin capability name.
        selector: MemoryLogicalRoute,
    },
}
