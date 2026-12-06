//! Closed inputs used by the CLI and MCP adapters.

use super::{
    MemoryAssignment, MemoryAssignmentSelector, MemoryCheckpoint, MemoryContractError, MemoryFact,
    MemoryHandoff, MemoryIdentity, MemoryInitiative, MemoryKind, MemoryRevision, MemoryText,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::num::NonZeroU16;

/// Compiled maximum admitted JSON request size.
pub const MAX_MEMORY_REQUEST_BYTES: usize = 128 * 1_024;

/// Maximum bytes accepted for the opaque continuation encoding.
pub const MAX_MEMORY_CURSOR_BYTES: usize = 512;

/// Bounded URL-safe token. Its authority and expiry are checked by the reader.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MemoryCursor(String);

impl MemoryCursor {
    /// Borrow the encoded token for the selected read scope.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MemoryCursor {
    type Error = MemoryContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || value.len() > MAX_MEMORY_CURSOR_BYTES
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(MemoryContractError::InvalidCursor);
        }
        Ok(Self(value))
    }
}

impl From<MemoryCursor> for String {
    fn from(value: MemoryCursor) -> Self {
        value.0
    }
}

/// Decode an adapter request with a hard input bound and a content-free diagnostic.
///
/// # Errors
///
/// Returns a static error and discards all raw decoder detail when the request
/// is oversized, malformed, or fails field-level deserialization.
pub fn decode_memory_request<T: DeserializeOwned>(input: &[u8]) -> Result<T, MemoryContractError> {
    if input.len() > MAX_MEMORY_REQUEST_BYTES {
        return Err(MemoryContractError::InvalidRequest);
    }
    serde_json::from_slice(input).map_err(|_private_wire_error| MemoryContractError::InvalidRequest)
}

/// Closed operation for the parent or operator of an exact assignment lane.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryAssignmentChange {
    /// Admit a new lifecycle with an unoccupied identity.
    Admit {
        /// Full assignment terms and issue scope.
        terms: MemoryAssignment,
    },
    /// Change the terms, invalidating earlier checkpoint writes and handoffs.
    Revise {
        /// Complete replacement terms.
        terms: MemoryAssignment,
    },
    /// Accept the agent's outcome and terminate the assignment.
    Complete,
    /// End the assignment without accepting completion.
    Cancel,
}

/// Closed operation for the agent of an active assignment.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryCheckpointChange {
    /// Replace the private checkpoint and optionally publish a selected handoff atomically.
    Replace {
        /// Complete replacement checkpoint.
        checkpoint: MemoryCheckpoint,
        /// Explicitly shared projection for this revision, if any.
        handoff: Option<MemoryHandoff>,
    },
    /// Publish or replace an explicitly shared summary without editing the checkpoint.
    Publish {
        /// Contents explicitly selected for sharing.
        handoff: MemoryHandoff,
    },
    /// Withdraw the current shared projection.
    Withdraw,
}

/// Revision-conditional write with one exact owned scope per batch.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryUpdate {
    /// Replace and retire explicitly named shared facts in one transaction.
    SharedContext {
        /// Previously observed shared-context revision.
        expected_revision: MemoryRevision,
        /// Complete replacements keyed by responsibility and stable identifier.
        #[serde(default)]
        upsert: Vec<MemoryFact>,
        /// Exact identities to remove as obsolete.
        #[serde(default)]
        remove: Vec<MemoryIdentity>,
    },
    /// Admit, revise, complete, or cancel one exact assignment.
    Assignment {
        /// Full worktree, agent, and assignment lifecycle selector.
        target: MemoryAssignmentSelector,
        /// Previously observed assignment revision.
        expected_revision: MemoryRevision,
        /// Administrative operation on the chosen assignment.
        change: MemoryAssignmentChange,
    },
    /// Update one exact agent lane under its current active assignment.
    Checkpoint {
        /// Full worktree, agent, and assignment lifecycle selector.
        target: MemoryAssignmentSelector,
        /// Previously observed checkpoint scope revision.
        expected_revision: MemoryRevision,
        /// Previously observed exact active assignment revision.
        assignment_revision: MemoryRevision,
        /// Private checkpoint or explicit publication operation.
        change: MemoryCheckpointChange,
    },
}

/// Data visibility requested by a bounded read. The service admits the reader separately.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "view", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryReadScope {
    /// Content-free capability and retained capacity metadata.
    Status,
    /// Project-authored orientation in the selected checkout.
    SharedContext,
    /// Project context with one admitted assignment and its private checkpoint.
    Agent {
        /// Exact agent lifecycle and assignment.
        target: MemoryAssignmentSelector,
    },
    /// Shareable assignment metadata without constraints or private checkpoint text.
    Assignments,
    /// Only the currently published handoff for one exact lifecycle.
    Handoff {
        /// Exact agent lifecycle and assignment.
        target: MemoryAssignmentSelector,
    },
}

/// How the reader wants reviewed facts presented.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryReadMode {
    /// Rank context for resuming work, preserving governing skill routes.
    #[default]
    Recover,
    /// Read reviewed records in stable order with bounded continuation.
    List,
}

/// One exact bounded read, optionally continued under the original snapshot.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryRead {
    /// Target visibility scope, independent of the selected root route.
    pub scope: MemoryReadScope,
    /// Default recovery or explicit stable list.
    #[serde(default)]
    pub mode: MemoryReadMode,
    /// Optional exact shared record selector.
    pub identity: Option<MemoryIdentity>,
    /// Optional filter on shared fact responsibilities.
    pub kind: Option<MemoryKind>,
    /// Optional exact initiative for shared recovery. Agent recovery uses the admitted assignment.
    pub initiative: Option<MemoryInitiative>,
    /// Optional task query used by ordinary recovery ranking.
    pub query: Option<MemoryText>,
    /// Also bind this read to the independently verified structural generation.
    #[serde(default)]
    pub source: bool,
    /// Optional smaller caller-imposed row bound.
    pub limit: Option<NonZeroU16>,
    /// Bounded opaque continuation to be validated by the owning service.
    pub cursor: Option<MemoryCursor>,
}
