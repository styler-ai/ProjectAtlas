//! Evidence and authored judgments for a single checkout. A proposal is never a decision.

use crate::memory::{
    MemoryAssignmentSelector, MemoryKey, MemoryRevision, MemorySourcePath, MemoryText,
};
use serde::{Deserialize, Serialize};

/// Stable identity and revision of the agent allowed to answer a review.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reviewer {
    /// Exact checkout, agent and assignment lifecycle.
    pub target: MemoryAssignmentSelector,
    /// Revision at admission, invalidated on reassignment.
    pub assignment_revision: MemoryRevision,
}

/// Why an agent selected this file. Roles describe claims, not parser findings.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceRole {
    /// Code implementing the responsibility.
    Implementation,
    /// Consumer of a contract.
    Caller,
    /// Provider of a contract.
    Handler,
    /// Declared interface, route or message schema.
    Contract,
    /// Test that exercises the responsibility.
    Test,
    /// Documented intent, including specifications.
    Decision,
}

/// A claim grounded at an exact checkout-relative file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// Saved source, contract, test or document.
    pub path: MemorySourcePath,
    /// Agent-supplied relationship to the question.
    pub role: EvidenceRole,
}

/// The scope of one architectural question. Direction and containment have different meanings.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Boundary {
    /// A responsibility at any depth.
    Component {
        /// Enclosing responsibility, absent only at a root.
        parent: Option<MemoryKey>,
    },
    /// A directed dependency, including those with no code import.
    Relationship {
        /// Component using the interface.
        from: MemoryKey,
        /// Component offering the interface.
        to: MemoryKey,
    },
}

/// Proposed scope for one stable subject. The origin of its meaning is explicit.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewScope {
    /// Human-readable responsibility or relationship.
    pub title: MemoryText,
    /// Position in the proposed model.
    pub boundary: Boundary,
    /// Evidence selected by the proposer.
    pub evidence: Vec<Evidence>,
}

/// The implications of one assessed concern, reported by the reviewer.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingImpact {
    /// Local maintenance cost.
    Low,
    /// Affects several callers or a shared workflow.
    Medium,
    /// Material impact to behavior or users.
    High,
}

/// How strongly the inspected evidence supports the assessment.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingConfidence {
    /// Evidence remains incomplete.
    Limited,
    /// Supported by inspected evidence.
    Supported,
    /// Reproduced by the reviewer.
    Reproduced,
}

/// The reviewer's explicit classification. Never infer a problem from tags or prose.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AssessmentOutcome {
    /// Evidence of an appropriate design or an intentional distinction.
    Observation,
    /// One actionable concern across the subject's evidence.
    Finding {
        /// Consequence if the problem is left in place.
        impact: FindingImpact,
        /// Evidence strength, independent of severity.
        confidence: FindingConfidence,
    },
}

/// An agent's interpretation of one evidence revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    /// Older reports remain unclassified until explicitly reassessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<AssessmentOutcome>,
    /// What the selected evidence supports and what remains uncertain.
    pub finding: MemoryText,
    /// Proposed action or reason to keep the current design.
    pub recommendation: MemoryText,
    /// Trade-offs including simpler alternatives.
    pub alternatives: MemoryText,
    /// Overlapping topics on a single subject.
    pub tags: Vec<MemoryKey>,
}

/// Explicit operator judgment. No variant by itself resolves a finding.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    /// Accept the specific assessment for verification.
    Accept,
    /// Permit a documented departure from a rule.
    Exception,
    /// Return the question with new guidance.
    Redirect,
    /// Set aside the concern for later review.
    Defer,
    /// Reject the proposal with a reason.
    Dismiss,
}

/// Authored changes. Live delivery, private drafts and source text stay outside this history.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReviewAction {
    /// Open or explicitly revise an evidence scope.
    Propose {
        /// The proposed components, relationship and evidence.
        scope: ReviewScope,
    },
    /// Remove one leaf or relationship from the live model, preserving its history.
    Retire {
        /// Operator explanation for removing this identity.
        reason: MemoryText,
    },
    /// Reserve pending work for one active assignment.
    Claim,
    /// Answer a current claim.
    Assess {
        /// Agent judgment, never elevated to accepted intent automatically.
        assessment: Assessment,
    },
    /// Record explicit operator intent.
    Decide {
        /// What the operator chose.
        disposition: Disposition,
        /// Why, including any exception or requested correction.
        reason: MemoryText,
    },
    /// Publish the observed outcome of the scoped checks.
    Verify {
        /// Test references that ran for this evidence revision.
        tests: Vec<MemorySourcePath>,
        /// All reported checks passed.
        passed: bool,
        /// Concise outcome, excluding test output and secrets.
        summary: MemoryText,
    },
}

/// Revision-bound review input. The transport establishes authority independently.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewRequest {
    /// Exact checkout confirmed by a prior read.
    pub project_instance: crate::graph::ProjectInstanceId,
    /// Stable finding or component identity, independent of title.
    pub subject: MemoryKey,
    /// Idempotency key scoped to this checkout.
    pub request_id: MemoryKey,
    /// Last change observed for the subject, zero on creation.
    pub expected_revision: MemoryRevision,
    /// Digest of the scope and verified evidence observed by the author.
    pub evidence_revision: MemoryKey,
    /// One explicit change.
    pub change: ReviewAction,
}

/// Best-effort Git observation for a local review. Neither a source snapshot nor a grant.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewCheckout {
    /// Symbolic name at observation time. None for a detached head.
    pub branch: Option<String>,
    /// Full commit ID. None before the first commit.
    pub commit: Option<String>,
    /// Git reported a tracked or untracked change.
    pub dirty: bool,
}

/// The checkout evidence observed for one accepted action. Source content is not retained.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewOrigin {
    /// Complete indexed source and relation publication.
    pub generation: crate::IndexGeneration,
    /// Authored responsibility revision within this checkout.
    pub purposes: u64,
    /// Fingerprint of the cited file contents and approved responsibilities only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<MemoryKey>,
    /// Optional local observation. Absence does not imply a clean tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<ReviewCheckout>,
}

/// One immutable version. Retrying a request returns the same committed revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewEvent {
    /// Store-wide sequence of this change.
    pub revision: MemoryRevision,
    /// Absent on versions recorded before publication tracking was available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ReviewOrigin>,
    /// Unix seconds at commit.
    pub recorded_at: i64,
    /// Active agent assignment, absent for operator decisions and checks.
    pub reviewer: Option<Reviewer>,
    /// Original accepted change, including the scoped evidence stamp.
    pub request: ReviewRequest,
}
