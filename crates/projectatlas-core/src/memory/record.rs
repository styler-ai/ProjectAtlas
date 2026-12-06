//! Authored shared context, assignment, checkpoint, and explicit handoff records.

use super::{
    MemoryAgentInstance, MemoryContractError, MemoryIdentity, MemoryIssue, MemoryKey, MemoryKind,
    MemoryLogicalRoute, MemoryReference, MemoryRevision, MemoryTaskNumber,
};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;

/// Compiled limit for a single authored prose field, in UTF-8 bytes.
const MAX_MEMORY_TEXT_BYTES: usize = 2_048;

/// Bounded caller-authored briefing prose with no embedded control characters.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryText(String);

impl MemoryText {
    /// Borrow the authored text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MemoryText {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || value.len() > MAX_MEMORY_TEXT_BYTES
            || value.trim() != value
            || value.chars().any(char::is_control)
        {
            return Err(MemoryContractError::InvalidText);
        }
        Ok(Self(value))
    }
}

impl From<MemoryText> for String {
    fn from(value: MemoryText) -> Self {
        value.0
    }
}

/// Review state of authored context. Review never elevates instruction priority.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryReview {
    /// Submitted for review and excluded from default current recovery.
    Unreviewed,
    /// Accepted as current project orientation by its owner.
    Reviewed,
}

/// Provenance supplied by the admitted route, independent of the content payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryAttribution {
    /// The existing trusted local operator boundary was used.
    LocalOperator,
    /// A supported host route independently bound its acting agent.
    VerifiedAgent {
        /// The independently resolved lifecycle that authored the record.
        actor: MemoryAgentInstance,
    },
}

/// Authored record lifetime.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryLifecycle {
    /// Durable current context. Only an explicit operation can retire it.
    Current,
    /// Temporary shared initiative context.
    Volatile {
        /// Expiry as seconds since the Unix epoch, evaluated against one request instant.
        expires_at: u64,
    },
}

impl MemoryLifecycle {
    /// Validate lifecycle and expiry for an authored write at the captured operation instant.
    ///
    /// # Errors
    ///
    /// Returns an error if durable context expires or a volatile checkpoint is already expired.
    pub fn validate(&self, kind: MemoryKind, now: u64) -> Result<(), MemoryContractError> {
        match self {
            Self::Current => Ok(()),
            Self::Volatile { expires_at }
                if kind == MemoryKind::Checkpoint && *expires_at > now =>
            {
                Ok(())
            }
            Self::Volatile { .. } => Err(MemoryContractError::InvalidLifecycle),
        }
    }

    /// Return whether the fact is current at the read's captured evaluation time.
    #[must_use]
    pub const fn is_current_at(&self, now: u64) -> bool {
        match self {
            Self::Current => true,
            Self::Volatile { expires_at } => now < *expires_at,
        }
    }
}

/// Authoritative issue or task associated with a worktree assignment.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryInitiative {
    /// A tracked issue.
    Issue {
        /// Exact issue identity, independent of its title or state.
        issue: MemoryIssue,
    },
    /// A concrete task in a project-owned specification.
    OpenSpecTask {
        /// Exact change identity.
        change: MemoryKey,
        /// Stable task in that change.
        task: MemoryTaskNumber,
    },
}

/// Applicability of a skill relative to the project's governing context or selected issue.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemorySkillScope {
    /// Governing scope preserved as agents change assignments.
    ProjectGoal,
    /// Applies to the admitted active issue or specification task.
    ActiveIssue {
        /// Exact initiative handled by the assignment.
        target: MemoryInitiative,
    },
}

/// Strength of an applicable skill route.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryRouteRequirement {
    /// Read when relevant and available.
    Recommended,
    /// Resolve and read the complete current instructions before implementation.
    Required,
}

/// Status of the registered instructions or capability.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryRouteResolution {
    /// The route still resolves to its recorded capability.
    Current,
    /// The registry entry or fingerprint changed since acceptance.
    Stale,
    /// The capability is unavailable in the selected host context.
    Unavailable,
}

/// Skill applicability and required-read metadata, with a portable registry selector.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemorySkillRoute {
    /// Governing or issue-specific applicability scope.
    pub scope: MemorySkillScope,
    /// Whether this route is required or recommended.
    pub requirement: MemoryRouteRequirement,
    /// Positive ordering position within the applicability scope.
    pub read_order: NonZeroU16,
    /// Applicability explanation only.
    pub rationale: MemoryText,
    /// Skill name to resolve through the trusted registry.
    pub selector: MemoryLogicalRoute,
    /// Last established resolution state.
    pub resolution: MemoryRouteResolution,
    /// Optional accepted capability identity or fingerprint.
    pub capability: Option<MemoryLogicalRoute>,
}

/// Responsibility-owned contents of one shared-context fact.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryFactBody {
    /// Overarching product outcome.
    ProjectGoal,
    /// Product boundaries and non-goals.
    ProjectScope,
    /// Architecture shape and ownership.
    Architecture,
    /// Accepted recurring pattern or critical path.
    SystemPattern,
    /// Stack, supported environment, dependencies and technical constraints.
    TechnicalContext,
    /// Accepted decision with optional explicit supersession.
    Decision {
        /// Prior decision key retired by this replacement.
        supersedes: Option<MemoryKey>,
    },
    /// Operating or release workflow.
    Workflow,
    /// Applicability of a host-resolved skill.
    SkillRoute {
        /// Skill route metadata.
        route: MemorySkillRoute,
    },
    /// Applicability of an installed plugin capability.
    PluginRoute {
        /// Logical plugin or plugin capability name.
        selector: MemoryLogicalRoute,
        /// Last established resolution state.
        resolution: MemoryRouteResolution,
    },
    /// Shared initiative orientation, distinct from a private agent checkpoint.
    Checkpoint {
        /// Associated issue when there is one.
        issue: Option<MemoryIssue>,
        /// Current next action.
        next_action: MemoryText,
    },
}

impl MemoryFactBody {
    /// Return the responsibility used in the stable storage key.
    #[must_use]
    pub const fn kind(&self) -> MemoryKind {
        match self {
            Self::ProjectGoal => MemoryKind::ProjectGoal,
            Self::ProjectScope => MemoryKind::ProjectScope,
            Self::Architecture => MemoryKind::Architecture,
            Self::SystemPattern => MemoryKind::SystemPattern,
            Self::TechnicalContext => MemoryKind::TechnicalContext,
            Self::Decision { .. } => MemoryKind::Decision,
            Self::Workflow => MemoryKind::Workflow,
            Self::SkillRoute { .. } => MemoryKind::SkillRoute,
            Self::PluginRoute { .. } => MemoryKind::PluginRoute,
            Self::Checkpoint { .. } => MemoryKind::Checkpoint,
        }
    }
}

/// Complete proposed shared fact replacement. The store supplies write stamps and attribution.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryFact {
    /// Stable key independent of the fact's text.
    pub key: MemoryKey,
    /// Concise orientation summary.
    pub summary: MemoryText,
    /// Optional additional context.
    pub detail: Option<MemoryText>,
    /// Review state of the replacement.
    pub review: MemoryReview,
    /// Current or volatile lifecycle.
    pub lifecycle: MemoryLifecycle,
    /// Closed facts and responsibility-specific data.
    pub body: MemoryFactBody,
    /// Portable evidence and authoritative artifacts.
    #[serde(default)]
    pub references: Vec<MemoryReference>,
}

impl MemoryFact {
    /// Return the stable identity derived from the typed payload.
    #[must_use]
    pub fn identity(&self) -> MemoryIdentity {
        MemoryIdentity {
            key: self.key.clone(),
            kind: self.body.kind(),
        }
    }
}

/// Assignment terms supplied by its parent or an explicit trusted operator.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryAssignment {
    /// Parent lifecycle if the initiating route can verify one.
    pub parent: Option<MemoryAgentInstance>,
    /// User-facing intended outcome.
    pub outcome: MemoryText,
    /// Issue-specific skill scope and authoritative task when assigned.
    pub initiative: Option<MemoryInitiative>,
    /// Shareable work boundary, expressed as portable references.
    #[serde(default)]
    pub scope: Vec<MemoryReference>,
    /// Private implementation constraints supplied by the parent.
    pub constraints: Option<MemoryText>,
    /// Acceptance criteria the parent uses to decide completion.
    pub completion: MemoryText,
}

/// Assignment lifecycle used to admit or revoke checkpoint writes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryAssignmentStatus {
    /// May receive current checkpoints and shared handoffs.
    Active,
    /// Parent accepted the outcome and the lifecycle is terminal.
    Completed,
    /// Parent stopped or replaced this assignment and the lifecycle is terminal.
    Cancelled,
}

/// Agent-owned progress under one active assignment revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryCheckpoint {
    /// Progress made toward the assigned outcome.
    pub progress: MemoryText,
    /// Current blocker, if present.
    pub blocker: Option<MemoryText>,
    /// Next action proposed by the admitted agent.
    pub next_action: MemoryText,
    /// Proposed scope change for the parent to review.
    pub scope_change: Option<MemoryText>,
    /// Verified evidence the parent may choose to accept separately.
    #[serde(default)]
    pub evidence: Vec<MemoryReference>,
}

/// Carefully selected checkpoint data explicitly published for another consumer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryHandoff {
    /// Public-facing summary chosen explicitly by the authorized agent.
    pub summary: MemoryText,
    /// Portable evidence chosen explicitly for this handoff.
    #[serde(default)]
    pub references: Vec<MemoryReference>,
}

/// A stored shared fact with verified store provenance and sequence.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StoredMemoryFact {
    /// Last accepted sequence for this record.
    pub revision: MemoryRevision,
    /// Wall time of the last accepted change in seconds since the Unix epoch.
    pub updated_at: u64,
    /// Origin reported by the admitted write route.
    pub attribution: MemoryAttribution,
    /// Authored fact content.
    pub fact: MemoryFact,
}
