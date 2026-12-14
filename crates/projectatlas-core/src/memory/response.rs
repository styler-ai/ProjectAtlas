//! Bounded Memory Atlas recovery, publication, and update outcomes.

use super::{
    MemoryAgentInstance, MemoryAssignment, MemoryAssignmentSelector, MemoryAssignmentStatus,
    MemoryAttribution, MemoryCheckpoint, MemoryCursor, MemoryHandoff, MemoryIdentity,
    MemoryInitiative, MemoryLogicalRoute, MemoryPressure, MemoryReference, MemoryRevision,
    MemoryRouteRequirement, MemoryRouteResolution, MemorySkillScope, MemoryText, MemoryWriteScope,
    StoredMemoryFact,
};
use crate::{NavigationNextCall, graph::ProjectInstanceId};
use serde::{Deserialize, Serialize};

/// Exact assignment with only explicitly shareable metadata and scope.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryAssignmentProjection {
    /// Worktree and agent lifecycle that own this assignment.
    pub target: MemoryAssignmentSelector,
    /// Verified parent relationship where available.
    pub parent: Option<MemoryAgentInstance>,
    /// Exact assignment revision.
    pub revision: MemoryRevision,
    /// Current assignment lifecycle.
    pub status: MemoryAssignmentStatus,
    /// Provenance from the trusted operator or independently bound host actor.
    pub attribution: MemoryAttribution,
    /// Optional permitted issue or specification task reference.
    pub initiative: Option<MemoryInitiative>,
    /// References explicitly authorized for the shared assignment projection.
    pub scope: Vec<MemoryReference>,
}

/// Private assignment shown only on the admitted agent recovery route.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryAssignmentSnapshot {
    /// Exact assignment revision.
    pub revision: MemoryRevision,
    /// Current assignment lifecycle.
    pub status: MemoryAssignmentStatus,
    /// Authorship recorded by the admitted route.
    pub attribution: MemoryAttribution,
    /// Most recent accepted write time, measured in Unix seconds.
    pub updated_at: u64,
    /// Current assignment terms for this agent.
    pub terms: MemoryAssignment,
}

/// Last accepted private checkpoint under a specific assignment revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryCheckpointSnapshot {
    /// Conditional revision for the checkpoint lane.
    pub revision: MemoryRevision,
    /// Active assignment revision observed by the author.
    pub assignment_revision: MemoryRevision,
    /// Most recent accepted write time, measured in Unix seconds.
    pub updated_at: u64,
    /// Provenance recorded by the admitted write route.
    pub attribution: MemoryAttribution,
    /// Current private progress.
    pub checkpoint: MemoryCheckpoint,
}

/// An explicitly published and currently available handoff with provenance.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryHandoffProjection {
    /// Worktree and agent lifecycle owning the publication.
    pub target: MemoryAssignmentSelector,
    /// Current assignment revision that authorizes the publication.
    pub assignment_revision: MemoryRevision,
    /// Revision of the publication change in the checkpoint lane.
    pub revision: MemoryRevision,
    /// Publication time as Unix seconds.
    pub published_at: u64,
    /// Provenance recorded by the admitted publish route.
    pub attribution: MemoryAttribution,
    /// Only contents explicitly selected for sharing.
    pub handoff: MemoryHandoff,
}

/// Applicability retained when several reviewed facts refer to the same skill.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemorySkillApplicability {
    /// Project-goal or exact active initiative scope.
    pub scope: MemorySkillScope,
    /// Accepted capability identity for this scope, when one was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<MemoryLogicalRoute>,
    /// Reviewed explanation from that scope.
    pub rationale: MemoryText,
}

/// One logical skill presented in the required recovery read order.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryEffectiveSkill {
    /// Exact registry selector to resolve in the trusted host.
    pub selector: MemoryLogicalRoute,
    /// Strongest requirement among applicable routes.
    pub requirement: MemoryRouteRequirement,
    /// Earliest order in its governing applicability scope.
    pub read_order: u16,
    /// Recovery records the most conservative applicable resolution.
    pub resolution: MemoryRouteResolution,
    /// All selected scopes and applicability reasons, subject to the recovery bounds.
    pub applicability: Vec<MemorySkillApplicability>,
}

/// Structural pointer truth established by the current recovery call.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryNavigationState {
    /// An admitted path found by convention, without any policy or authority claim.
    IndexedCandidate,
    /// Path is present in the selected fresh structural generation.
    CurrentPath,
    /// A fresh structural generation does not contain the referenced path.
    MissingPath,
    /// The current structural generation has one exact match for the stored symbol.
    CurrentSymbol,
    /// The file is present but the canonical graph does not contain the stored symbol identity.
    UnresolvedSymbol,
    /// The path or symbol exists; the prior line/column anchor needs current source verification.
    SpanNeedsVerification,
    /// Source must be verified before trusting indexed path or symbol evidence.
    RefreshRequired,
    /// Structural verification was not part of this read.
    Unverified,
}

/// One verified route into the selected checkout's authored architecture.
/// The catalog remains the only owner of labels, topology and explanations.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryArchitecture {
    /// The service reserved room for a catalog result before sizing this page.
    NotEvaluated,
    /// Full bindings exceeded the output budget. Narrow the request.
    OutputLimit,
    /// The first unambiguous element in catalog order for this exact reference.
    Mapped {
        /// Stable view identifier within the selected publication.
        view: String,
        /// Stable element identifier within the view.
        element: String,
        /// Number of additional views with a unique verified match.
        other_views: usize,
        /// Indexed specification named by this view, if verified.
        specification: Option<super::MemorySourcePath>,
    },
    /// No available, valid catalog in the verified checkout.
    Unavailable,
    /// No exact verified binding in the available catalog.
    Unresolved,
    /// Matching declarations or diagram elements were not unique.
    Ambiguous,
}

/// Bounded bridge from a portable source reference into the existing navigation funnel.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryNavigation {
    /// Optional diagram route when the source reference was verified and space permits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub architecture: Option<MemoryArchitecture>,
    /// Whether this path should be refreshed or reselected before use.
    pub state: MemoryNavigationState,
    /// Existing folder/files or file/summary continuation, when usable.
    pub next_call: Option<NavigationNextCall>,
    /// Exact repository-relative path of the reference or discovery candidate.
    pub path: String,
    /// Portable selector, including any authored symbol identity or exact span.
    pub reference: MemoryReference,
}

/// Read-only discovery in the same selected checkout. No host instruction
/// or reviewed relationship is inferred from this recommendation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "capability", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryDiscovery {
    /// Rank repository entry points for the supplied task.
    Next {
        /// Task text from the request or the current assignment.
        query: MemoryText,
    },
    /// Start with the repository overview when no task was supplied.
    Overview,
}

/// Actionable recovery conditions without private content.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryWarning {
    /// No qualifying reviewed facts were available.
    Empty,
    /// More navigation candidates existed than the page can suggest.
    NavigationLimit,
    /// Stored context is near or beyond one limit.
    Pressure,
    /// Source must be verified before trusting structural references.
    SourceRefreshRequired,
    /// A selector has different explicit capability identities in applicable scopes.
    RouteConflict,
    /// One required route is stale or unavailable in the trusted registry.
    RouteUnresolved,
    /// The assignment's latest checkpoint is unavailable or has expired.
    CheckpointUnavailable,
    /// No current shared handoff is available to this reader.
    HandoffUnavailable,
    /// No current assignment matches the admitted lifecycle.
    AssignmentUnavailable,
    /// A complete item needs a larger explicit recovery-output budget.
    OutputLimit,
}

/// Closed page outcomes prevent the assignment or handoff route from exposing private fields.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "view", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryReadOutcome {
    /// Capability and pressure metadata only, as reported by the page fields.
    Status,
    /// Approved project facts selected for the requested scope.
    SharedContext {
        /// Current relevant shared facts.
        facts: Vec<StoredMemoryFact>,
    },
    /// Approved project facts plus the exact agent's private assignment and checkpoint.
    Agent {
        /// Current applicable shared facts.
        facts: Vec<StoredMemoryFact>,
        /// Exact admitted assignment.
        assignment: Box<MemoryAssignmentSnapshot>,
        /// Agent checkpoint if available under this assignment revision.
        checkpoint: Option<Box<MemoryCheckpointSnapshot>>,
    },
    /// Only explicitly shareable assignment metadata.
    Assignments {
        /// Bounded assignment projections.
        assignments: Vec<MemoryAssignmentProjection>,
    },
    /// One publication or an unavailable result without private data.
    Handoff {
        /// Present only while this publication is still current and visible.
        handoff: Option<Box<MemoryHandoffProjection>>,
    },
}

/// Read response bound to one coherent database sequence and lifecycle evaluation time.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryRecoveryPage {
    /// Exact worktree database identity observed by the read.
    pub project_instance: ProjectInstanceId,
    /// Current sequence across authored scopes in this selected database.
    pub sequence: MemoryRevision,
    /// Revision of the admitted mutation scope when one is applicable.
    pub scope_revision: Option<MemoryRevision>,
    /// Structural generation used to verify source evidence, if requested.
    pub structural_generation: Option<u64>,
    /// Effective lifecycle evaluation time from the first read, in Unix seconds.
    pub evaluated_at: u64,
    /// Applicable persistent pressure.
    pub pressure: MemoryPressure,
    /// Scoped recovery content.
    pub outcome: MemoryReadOutcome,
    /// Applicable project and issue skill routes, deduplicated and ordered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skill_routes: Vec<MemoryEffectiveSkill>,
    /// Selected sparse source-navigation continuations with structural truth.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub navigation: Vec<MemoryNavigation>,
    /// Task-oriented fallback when no reviewed context applies to the scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery: Option<MemoryDiscovery>,
    /// Operational conditions and appropriate reader follow-ups.
    pub warnings: Vec<MemoryWarning>,
    /// Number of eligible rows returned on this page.
    pub returned: u32,
    /// Additional eligible rows, only when established by a bounded query.
    pub omitted: Option<u32>,
    /// Continuation when the owning read could establish remaining eligible rows.
    pub next_cursor: Option<MemoryCursor>,
}

/// Scoped conditional update result with static failure states.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryUpdateOutcome {
    /// At least one scope changed and the database sequence advanced once.
    Changed {
        /// Current database sequence, also the stamp of the changed target.
        revision: MemoryRevision,
        /// Exact target changed by the operation.
        scope: MemoryWriteScope,
    },
    /// The proposed state already matches the committed state.
    Unchanged {
        /// Preserved target revision.
        revision: MemoryRevision,
    },
    /// One expected revision failed and no state changed.
    Conflict {
        /// Scope the caller must recover before proposing another write.
        scope: MemoryWriteScope,
        /// Current stamp for the conflicting scope.
        revision: MemoryRevision,
    },
    /// Assignment is terminal or unavailable for checkpointing.
    AssignmentUnavailable,
    /// The proposed new lifecycle key did not use the next authored worktree sequence.
    StaleAdmission {
        /// Observed sequence for a fresh admission with independently checked authority.
        sequence: MemoryRevision,
    },
    /// No permitted cleanup could make the proposed write fit.
    Pressure {
        /// Content-free measurements of the proposed state.
        pressure: MemoryPressure,
        /// Bounded shared identities the responsible operator may reconsider.
        candidates: Vec<MemoryIdentity>,
    },
}
