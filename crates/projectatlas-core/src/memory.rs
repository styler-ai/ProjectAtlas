//! Shared identity and revision contracts for worktree-local Memory Atlas state.

use crate::graph::ProjectInstanceId;
use serde::{Deserialize, Serialize};
use std::fmt;

mod budget;
mod record;
mod reference;
mod request;
mod response;

pub use budget::{
    MIN_MEMORY_RECOVERY_BYTES, MemoryBudgetLimits, MemoryPressure, MemoryPressureBand, MemoryUsage,
};
pub use record::{
    MemoryAssignment, MemoryAssignmentStatus, MemoryAttribution, MemoryCheckpoint, MemoryFact,
    MemoryFactBody, MemoryHandoff, MemoryInitiative, MemoryLifecycle, MemoryReview,
    MemoryRouteRequirement, MemoryRouteResolution, MemorySkillRoute, MemorySkillScope, MemoryText,
    StoredMemoryFact,
};
pub use reference::{
    MemoryFolderPath, MemoryIssue, MemoryIssueRepository, MemoryLogicalRoute, MemoryReference,
    MemorySourcePath, MemoryTaskNumber, MemoryTrackerName, PublicDocumentationUrl,
};
pub use request::{
    MAX_MEMORY_CURSOR_BYTES, MAX_MEMORY_REQUEST_BYTES, MemoryAssignmentChange,
    MemoryCheckpointChange, MemoryCursor, MemoryRead, MemoryReadMode, MemoryReadScope,
    MemoryUpdate, decode_memory_request,
};
pub use response::{
    MemoryArchitecture, MemoryAssignmentProjection, MemoryAssignmentSnapshot,
    MemoryCheckpointSnapshot, MemoryDiscovery, MemoryEffectiveSkill, MemoryHandoffProjection,
    MemoryNavigation, MemoryNavigationState, MemoryReadOutcome, MemoryRecoveryPage,
    MemorySkillApplicability, MemoryUpdateOutcome, MemoryWarning,
};

/// Maximum byte length of a stable memory key.
pub const MAX_MEMORY_KEY_BYTES: usize = 96;

/// A validation failure at the Memory Atlas boundary.
/// The variants carry only static diagnostics so rejected content stays private.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum MemoryContractError {
    /// A named fact or lifecycle key does not use its canonical spelling.
    #[error(
        "memory key must use lowercase ASCII alphanumerics with single '.', '-' or '_' separators within its byte limit"
    )]
    InvalidKey,
    /// A change sequence or scope stamp is invalid or cannot be advanced.
    #[error(
        "memory revision must be a canonical decimal string in the nonnegative SQLite integer range"
    )]
    InvalidRevision,
    /// The latest revision reaches the end of the persistent sequence range.
    #[error("memory revision is exhausted")]
    RevisionExhausted,
    /// A source path is not a portable, canonical repository-relative selector.
    #[error("memory source path must be canonical, portable, and repository-relative")]
    InvalidSourcePath,
    /// A skill or plugin selector is not a logical identity.
    #[error("memory route requires a logical name or a namespace-qualified logical name")]
    InvalidLogicalRoute,
    /// A repository owner or name does not use a portable tracker identifier.
    #[error("memory issue repository requires bounded portable owner and name components")]
    InvalidTrackerName,
    /// The request could not be decoded without including private input in the error.
    #[error("invalid Memory Atlas request shape or field value")]
    InvalidRequest,
    /// A continuation does not use the bounded opaque wire form.
    #[error("invalid Memory Atlas continuation token")]
    InvalidCursor,
    /// Memory or structural context changed, or the cursor window elapsed.
    #[error("Memory Atlas continuation is stale or expired; recover the current context")]
    StaleCursor,
    /// The request addresses a different worktree or does not own the chosen scope.
    #[error("memory operation is not admitted for this worktree and actor scope")]
    ScopeNotAdmitted,
    /// A portable briefing field is blank, oversized, or contains controls.
    #[error(
        "memory briefing field requires bounded, unpadded UTF-8 prose without control characters"
    )]
    InvalidText,
    /// An expiry or lifecycle does not belong to this kind of fact.
    #[error("memory lifecycle is incompatible with the record kind or effective time")]
    InvalidLifecycle,
    /// A configured budget cannot be honored within the compiled ceilings.
    #[error("memory budgets must be positive, within compiled ceilings, and internally compatible")]
    InvalidBudgets,
    /// An agent recovery page must have room for its mandatory context and one pageable item.
    #[error("agent memory recovery requires a row limit of at least {minimum}")]
    ReadLimitTooSmall {
        /// Required rows for the selected agent and its associated context.
        minimum: u32,
    },
    /// The budget cannot represent the mandatory content of this selected view.
    #[error("memory recovery output budget is too small for the selected view")]
    ReadOutputTooSmall,
    /// A public documentation link is outside the supported URL shape.
    #[error(
        "memory public documentation requires a bounded HTTPS URL with a DNS host and no user credentials or query"
    )]
    InvalidDocumentationUrl,
    /// An `OpenSpec` task identifier is malformed.
    #[error("memory OpenSpec task requires a nonzero dotted decimal identifier")]
    InvalidTaskNumber,
}

/// Canonical scope-local identity that does not change when the fact is edited.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryKey(String);

impl MemoryKey {
    /// Borrow the canonical storage key.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MemoryKey {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !valid_memory_key(&value) {
            return Err(MemoryContractError::InvalidKey);
        }
        Ok(Self(value))
    }
}

/// Check canonical key syntax at both the storage and logical-route boundaries.
fn valid_memory_key(value: &str) -> bool {
    value.len() <= MAX_MEMORY_KEY_BYTES
        && value.split(['.', '-', '_']).all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

impl From<MemoryKey> for String {
    fn from(value: MemoryKey) -> Self {
        value.0
    }
}

/// Worktree-local sequence or the stamp of one changed mutation scope.
/// Serialized as a decimal string so every supported client can round-trip it.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryRevision(i64);

impl MemoryRevision {
    /// Revision of a store or scope with no prior updates.
    pub const INITIAL: Self = Self(0);

    /// Return the nonnegative integer stored by `SQLite`.
    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self.0
    }

    /// Advance the database sequence once for a committed change.
    ///
    /// # Errors
    ///
    /// Returns an error when the `SQLite` integer range is exhausted.
    pub fn next(self) -> Result<Self, MemoryContractError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(MemoryContractError::RevisionExhausted)
    }
}

impl TryFrom<i64> for MemoryRevision {
    type Error = MemoryContractError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        if value < 0 {
            return Err(MemoryContractError::InvalidRevision);
        }
        Ok(Self(value))
    }
}

impl TryFrom<String> for MemoryRevision {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || (value.len() > 1 && value.starts_with('0'))
            || !value.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(MemoryContractError::InvalidRevision);
        }
        value
            .parse::<i64>()
            .map(Self)
            .map_err(|_parse_error| MemoryContractError::InvalidRevision)
    }
}

impl From<MemoryRevision> for String {
    fn from(value: MemoryRevision) -> Self {
        value.to_string()
    }
}

impl fmt::Display for MemoryRevision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Exact agent admission in one worktree, independent of the agent's current task.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryAgentInstance {
    /// Unique database identity of the admitted worktree.
    pub project_instance: ProjectInstanceId,
    /// Opaque admitted instance key; display names can be reused.
    pub agent_instance: MemoryKey,
}

/// The exact lifecycle selected for an assignment in an admitted worktree.
/// The service compares the project identity against the verified selected root.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryAssignmentSelector {
    /// Identity of the selected worktree's atlas; aliases can be reused.
    pub project_instance: ProjectInstanceId,
    /// Opaque admitted instance key; display names can be reused.
    pub agent_instance: MemoryKey,
    /// Exact lifecycle key. Admission uses the next worktree sequence, a hyphen, and a label.
    pub assignment: MemoryKey,
}

/// The scopes that can be changed independently in one exact worktree.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryWriteScope {
    /// Shared project context within the selected atlas.
    SharedContext,
    /// Parent- or operator-owned assignment.
    Assignment {
        /// Exact agent and assignment lifecycle.
        target: MemoryAssignmentSelector,
    },
    /// Agent-owned checkpoint governed by the selected active assignment.
    Checkpoint {
        /// Exact agent and assignment lifecycle.
        target: MemoryAssignmentSelector,
    },
}

/// Stable fact kinds that may appear in the worktree's Memory Atlas.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// Durable overarching product outcome.
    ProjectGoal,
    /// Product boundaries and intended users.
    ProjectScope,
    /// Component or system responsibilities.
    Architecture,
    /// Accepted system pattern or critical path.
    SystemPattern,
    /// Stack, supported environment, dependencies and technical constraints.
    TechnicalContext,
    /// Accepted project decision.
    Decision,
    /// Operating or release workflow.
    Workflow,
    /// Reference to applicable host-resolved skill instructions.
    SkillRoute,
    /// Reference to an applicable plugin capability.
    PluginRoute,
    /// Current project initiative or agent progress checkpoint.
    Checkpoint,
}

impl MemoryKind {
    /// Return the stable serialized name used by durable lookup indexes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProjectGoal => "project_goal",
            Self::ProjectScope => "project_scope",
            Self::Architecture => "architecture",
            Self::SystemPattern => "system_pattern",
            Self::TechnicalContext => "technical_context",
            Self::Decision => "decision",
            Self::Workflow => "workflow",
            Self::SkillRoute => "skill_route",
            Self::PluginRoute => "plugin_route",
            Self::Checkpoint => "checkpoint",
        }
    }
}

/// Replacement key of one fact within its mutation scope.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryIdentity {
    /// Owning responsibility of the fact.
    pub kind: MemoryKind,
    /// Canonical stable key within the kind.
    pub key: MemoryKey,
}

#[cfg(test)]
mod tests;
