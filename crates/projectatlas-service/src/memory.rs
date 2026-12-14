//! Bounded, read-only worktree memory recovery and authoring policy.

mod cursor;
#[cfg(test)]
mod tests;

use self::cursor::CursorState;
use crate::{ServiceResult, with_index_read_snapshot};
use projectatlas_core::graph::{EntitySelector, GraphEntityKey, ProjectInstanceId, SymbolSelector};
use projectatlas_core::memory::{
    MemoryAgentInstance, MemoryArchitecture, MemoryAssignmentStatus, MemoryBudgetLimits,
    MemoryContractError, MemoryDiscovery, MemoryEffectiveSkill, MemoryFactBody, MemoryInitiative,
    MemoryKind, MemoryNavigation, MemoryNavigationState, MemoryPressureBand, MemoryRead,
    MemoryReadMode, MemoryReadOutcome, MemoryReadScope, MemoryRecoveryPage, MemoryReference,
    MemoryRouteResolution, MemorySkillApplicability, MemorySkillScope, MemoryWarning,
    StoredMemoryFact,
};
use projectatlas_core::{IndexGeneration, NodeKind};
use projectatlas_core::{NavigationNextCall, NavigationNextCapability};
use projectatlas_db::{AtlasStore, DbError, MemoryFactPageSelection, MemoryStoreState};
use serde::Serialize;
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// The selected output renderer whose complete payload is checked against the byte limit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum MemoryOutput {
    /// Compact JSON output.
    Json,
    /// Standard TOON agent output.
    Toon,
}

impl MemoryOutput {
    /// Render exactly the representation used by the bounded recovery check.
    ///
    /// # Errors
    ///
    /// Returns a content-free error if the typed projection could not encode.
    pub fn render(self, page: &MemoryRecoveryPage) -> ServiceResult<String> {
        match self {
            Self::Json => {
                serde_json::to_string(page).map_err(|_encoding| DbError::MemoryStateInvalid.into())
            }
            Self::Toon => Ok(projectatlas_core::toon::encode_agent_payload(page)),
        }
    }
}

/// Caller-owned proof from the existing structural freshness path.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum MemorySourceState {
    /// The caller did not request structural verification.
    Unverified,
    /// The selected project needs a refresh before structural claims.
    RefreshRequired,
    /// The caller established this complete publication for the selected project.
    Fresh(IndexGeneration),
}

/// Authority established by a trusted local or verified host route.
/// Requests and cursors cannot construct or modify this capability.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MemoryReadAuthority {
    /// Trusted local CLI or raw stdio MCP invocation.
    LocalOperator,
    /// Host-verified agent that may read project guidance and its own private lane.
    VerifiedAgent(MemoryAgentInstance),
    /// Authorized observer of shareable assignments and handoffs in one exact worktree.
    WorktreeObserver(ProjectInstanceId),
}

/// Compose and encode one read in the exact selected database snapshot.
///
/// # Errors
///
/// Refuses unauthorized or conflicting selectors, stale continuations, failed
/// storage reads, or a compiled/configured budget that cannot fit the envelope.
pub fn recover_memory(
    store: &AtlasStore,
    request: &MemoryRead,
    authority: &MemoryReadAuthority,
    limits: MemoryBudgetLimits,
    source: MemorySourceState,
    output: MemoryOutput,
    now: u64,
) -> ServiceResult<MemoryRecoveryPage> {
    let limits = limits.validate().map_err(DbError::from)?;
    with_index_read_snapshot(store, || {
        let state = store.memory_store_state()?;
        authorize(authority, &request.scope, state.project_instance)?;
        let source = if request.source {
            source
        } else {
            MemorySourceState::Unverified
        };
        let generation = match source {
            MemorySourceState::Fresh(generation) => {
                if store
                    .index_publication()?
                    .is_none_or(|current| current.generation != generation)
                {
                    return Err(DbError::from(MemoryContractError::StaleCursor).into());
                }
                Some(generation.get())
            }
            MemorySourceState::Unverified | MemorySourceState::RefreshRequired => None,
        };
        let fingerprint = serde_json::to_vec(&(
            &request.scope,
            request.mode,
            &request.identity,
            request.kind,
            &request.initiative,
            &request.query,
            request.limit,
            request.source,
            limits,
            source,
            output,
        ))
        .map_err(|_private_wire| DbError::MemoryStateInvalid)?;
        let mut cursor = CursorState::open(
            store,
            request.cursor.as_ref(),
            state.sequence,
            generation,
            blake3::hash(&fingerprint),
            now,
        )?;
        let limit = request.limit.map_or(limits.recovery_rows, |bound| {
            u32::from(bound.get()).min(limits.recovery_rows)
        });
        let mut page = begin_page(state, &cursor, limits, source, generation);
        let start = cursor.offset;
        let selected = select_page(store, request, &mut page, start, limit, now)?;
        page.navigation = navigation(store, &page.outcome, page.project_instance, source)?;
        if start == 0
            && selected.selected == 0
            && request.mode == MemoryReadMode::Recover
            && request.identity.is_none()
            && request.kind.is_none()
            && matches!(
                page.outcome,
                MemoryReadOutcome::SharedContext { .. } | MemoryReadOutcome::Agent { .. }
            )
        {
            if !page.warnings.contains(&MemoryWarning::Empty) {
                page.warnings.push(MemoryWarning::Empty);
            }
            if source != MemorySourceState::RefreshRequired {
                let task = request.query.as_ref().or_else(|| match &page.outcome {
                    MemoryReadOutcome::Agent { assignment, .. }
                        if assignment.status == MemoryAssignmentStatus::Active =>
                    {
                        Some(&assignment.terms.outcome)
                    }
                    _ => None,
                });
                page.discovery =
                    Some(
                        task.map_or(MemoryDiscovery::Overview, |query| MemoryDiscovery::Next {
                            query: query.clone(),
                        }),
                    );
                if matches!(source, MemorySourceState::Fresh(_)) {
                    discover_guidance(store, &mut page.navigation)?;
                }
                // The task route and guide suggestions share the same four slots.
                if page.navigation.len() >= NAVIGATION_LIMIT {
                    page.navigation.truncate(NAVIGATION_LIMIT - 1);
                    page.warnings.push(MemoryWarning::NavigationLimit);
                }
            }
        }
        fit_page(
            store,
            &mut page,
            &mut cursor,
            start,
            &selected,
            limits,
            output,
        )?;
        Ok(page)
    })
}

/// Authorize the requested disclosure independently of any cursor or asserted selector.
fn authorize(
    authority: &MemoryReadAuthority,
    scope: &MemoryReadScope,
    project: ProjectInstanceId,
) -> ServiceResult<()> {
    let allowed = match (authority, scope) {
        (MemoryReadAuthority::LocalOperator, _) => true,
        (
            MemoryReadAuthority::VerifiedAgent(actor),
            MemoryReadScope::Status | MemoryReadScope::SharedContext,
        ) => actor.project_instance == project,
        (
            MemoryReadAuthority::VerifiedAgent(actor),
            MemoryReadScope::Agent { target } | MemoryReadScope::Handoff { target },
        ) => {
            actor.project_instance == project
                && target.project_instance == project
                && actor.agent_instance == target.agent_instance
        }
        (MemoryReadAuthority::WorktreeObserver(selected), MemoryReadScope::Assignments) => {
            *selected == project
        }
        (MemoryReadAuthority::WorktreeObserver(selected), MemoryReadScope::Handoff { target }) => {
            *selected == project && target.project_instance == project
        }
        _ => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(DbError::from(MemoryContractError::ScopeNotAdmitted).into())
    }
}

/// Build the content-free base shared by every memory view.
fn begin_page(
    state: MemoryStoreState,
    cursor: &CursorState,
    limits: MemoryBudgetLimits,
    source: MemorySourceState,
    generation: Option<u64>,
) -> MemoryRecoveryPage {
    let pressure = limits.pressure(state.usage);
    let mut warnings = Vec::new();
    if pressure.band != MemoryPressureBand::Available {
        warnings.push(MemoryWarning::Pressure);
    }
    if source == MemorySourceState::RefreshRequired {
        warnings.push(MemoryWarning::SourceRefreshRequired);
    }
    MemoryRecoveryPage {
        project_instance: state.project_instance,
        sequence: state.sequence,
        scope_revision: Some(state.shared_revision),
        structural_generation: generation,
        evaluated_at: cursor.evaluated_at,
        pressure,
        outcome: MemoryReadOutcome::Status,
        skill_routes: Vec::new(),
        navigation: Vec::new(),
        discovery: None,
        warnings,
        returned: 0,
        omitted: None,
        next_cursor: None,
    }
}

/// Items with stable cursor positions within the selected projection.
struct PageSelection {
    /// Bounded number of rows admitted for this page before byte fitting.
    selected: u32,
    /// The chosen query established that more eligible rows are available.
    more: bool,
}

/// Pick rows while leaving final byte accounting to the exact renderer.
fn select_page(
    store: &AtlasStore,
    request: &MemoryRead,
    page: &mut MemoryRecoveryPage,
    start: u32,
    limit: u32,
    now: u64,
) -> ServiceResult<PageSelection> {
    if request
        .identity
        .as_ref()
        .zip(request.kind)
        .is_some_and(|(identity, kind)| identity.kind != kind)
    {
        return Err(DbError::from(MemoryContractError::InvalidRequest).into());
    }
    if !matches!(
        request.scope,
        MemoryReadScope::SharedContext | MemoryReadScope::Agent { .. }
    ) && (request.identity.is_some() || request.kind.is_some() || request.query.is_some())
    {
        return Err(DbError::from(MemoryContractError::InvalidRequest).into());
    }
    if request.initiative.is_some() && request.scope != MemoryReadScope::SharedContext {
        return Err(DbError::from(MemoryContractError::InvalidRequest).into());
    }
    match &request.scope {
        MemoryReadScope::Status => Ok(PageSelection {
            selected: 0,
            more: false,
        }),
        MemoryReadScope::Assignments => {
            page.scope_revision = None;
            let (assignments, more) =
                store.memory_assignment_projections(start, nonzero(limit)?)?;
            let selected = assignments.len() as u32;
            page.outcome = MemoryReadOutcome::Assignments { assignments };
            Ok(PageSelection { selected, more })
        }
        MemoryReadScope::Handoff { target } => {
            let handoff = store.memory_handoff_projection(target)?;
            page.scope_revision = handoff.as_ref().map(|value| value.revision);
            let selected = u32::from(handoff.is_some());
            if handoff.is_none() {
                page.warnings.push(MemoryWarning::HandoffUnavailable);
            }
            page.outcome = MemoryReadOutcome::Handoff {
                handoff: handoff.map(Box::new),
            };
            Ok(PageSelection {
                selected,
                more: false,
            })
        }
        MemoryReadScope::SharedContext => {
            let (facts, skills, more) = select_facts(
                store,
                request,
                request.initiative.as_ref(),
                page.evaluated_at,
                start,
                limit,
            )?;
            let selected = (facts.len() + skills.len()) as u32;
            if selected == 0 {
                page.warnings.push(MemoryWarning::Empty);
            }
            page.skill_routes = skills;
            page.outcome = MemoryReadOutcome::SharedContext { facts };
            Ok(PageSelection { selected, more })
        }
        MemoryReadScope::Agent { target } => {
            let agent = store.memory_agent_snapshot(target, now)?;
            page.scope_revision = Some(agent.checkpoint_revision);
            let Some(assignment) = agent.assignment else {
                if request.cursor.is_some() {
                    return Err(DbError::from(MemoryContractError::StaleCursor).into());
                }
                page.warnings.push(MemoryWarning::AssignmentUnavailable);
                return Ok(PageSelection {
                    selected: 0,
                    more: false,
                });
            };
            if assignment.status != MemoryAssignmentStatus::Active || agent.checkpoint.is_none() {
                page.warnings.push(MemoryWarning::CheckpointUnavailable);
            }
            let reserved = 1 + u32::from(agent.checkpoint.is_some());
            if limit <= reserved {
                return Err(DbError::from(MemoryContractError::ReadLimitTooSmall {
                    minimum: reserved + 1,
                })
                .into());
            }
            let (facts, skills, more) = select_facts(
                store,
                request,
                assignment.terms.initiative.as_ref(),
                page.evaluated_at,
                start,
                limit - reserved,
            )?;
            let selected = (facts.len() + skills.len()) as u32;
            page.skill_routes = skills;
            page.outcome = MemoryReadOutcome::Agent {
                facts,
                assignment: Box::new(assignment),
                checkpoint: agent.checkpoint.map(Box::new),
            };
            Ok(PageSelection { selected, more })
        }
    }
}

/// Return a bounded, positive internal query limit.
fn nonzero(limit: u32) -> ServiceResult<NonZeroU32> {
    NonZeroU32::new(limit).ok_or_else(|| DbError::from(MemoryContractError::InvalidBudgets).into())
}

/// Return regular rows and deduplicated skill routes from the exact selected context.
fn select_facts(
    store: &AtlasStore,
    request: &MemoryRead,
    initiative: Option<&MemoryInitiative>,
    evaluated_at: u64,
    start: u32,
    limit: u32,
) -> ServiceResult<(Vec<StoredMemoryFact>, Vec<MemoryEffectiveSkill>, bool)> {
    let ranked = request.mode == MemoryReadMode::Recover
        && request.identity.is_none()
        && request.kind.is_none();
    let query = request
        .query
        .as_ref()
        .map(|text| text.as_str().to_lowercase());
    let page = store.memory_applicable_page(
        MemoryFactPageSelection {
            initiative,
            identity: request.identity.as_ref(),
            kind: request.kind,
            ranked,
            query: query.as_deref(),
        },
        evaluated_at,
        start,
        nonzero(limit)?,
    )?;
    if !ranked {
        return Ok((page.facts, Vec::new(), page.more));
    }
    let (route_facts, facts): (Vec<_>, Vec<_>) = page
        .facts
        .into_iter()
        .partition(|fact| fact.fact.body.kind() == MemoryKind::SkillRoute);
    Ok((facts, merge_routes(route_facts), page.more))
}

/// Preserve governing scope and both rationales for a portable registry selector.
fn merge_routes(facts: Vec<StoredMemoryFact>) -> Vec<MemoryEffectiveSkill> {
    let mut merged = BTreeMap::new();
    for fact in facts {
        let MemoryFactBody::SkillRoute { route } = fact.fact.body else {
            continue;
        };
        let project_goal = route.scope == MemorySkillScope::ProjectGoal;
        let order = (u8::from(!project_goal), route.read_order.get());
        let entry = merged.entry(route.selector.clone()).or_insert_with(|| {
            (
                order,
                MemoryEffectiveSkill {
                    selector: route.selector,
                    requirement: route.requirement,
                    read_order: route.read_order.get(),
                    resolution: route.resolution,
                    applicability: Vec::new(),
                },
            )
        });
        entry.0 = entry.0.min(order);
        entry.1.read_order = entry.0.1;
        entry.1.requirement = entry.1.requirement.max(route.requirement);
        if route.resolution == MemoryRouteResolution::Unavailable
            || (route.resolution == MemoryRouteResolution::Stale
                && entry.1.resolution == MemoryRouteResolution::Current)
        {
            entry.1.resolution = route.resolution;
        }
        entry.1.applicability.push(MemorySkillApplicability {
            scope: route.scope,
            capability: route.capability,
            rationale: route.rationale,
        });
    }
    let mut routes: Vec<_> = merged.into_values().collect();
    for (_, route) in &mut routes {
        if route.resolution == MemoryRouteResolution::Current && conflicting_capabilities(route) {
            route.resolution = MemoryRouteResolution::Stale;
        }
    }
    routes.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then(left.1.selector.cmp(&right.1.selector))
    });
    routes.into_iter().map(|(_, route)| route).collect()
}

/// An unspecified identity is not evidence that two capabilities differ.
fn conflicting_capabilities(route: &MemoryEffectiveSkill) -> bool {
    let mut identities = route
        .applicability
        .iter()
        .filter_map(|scope| scope.capability.as_ref());
    identities
        .next()
        .is_some_and(|first| identities.any(|other| other != first))
}

/// Maximum number of source continuations in one recovery page.
const NAVIGATION_LIMIT: usize = 4;

/// Enforce the exact output framing while retaining a forward-moving continuation.
fn fit_page(
    store: &AtlasStore,
    page: &mut MemoryRecoveryPage,
    cursor: &mut CursorState,
    start: u32,
    selection: &PageSelection,
    limits: MemoryBudgetLimits,
    output: MemoryOutput,
) -> ServiceResult<()> {
    let mut visible = selection.selected;
    loop {
        // Only report conditions on this page, including after byte trimming.
        page.warnings.retain(|warning| {
            !matches!(
                warning,
                MemoryWarning::RouteConflict | MemoryWarning::RouteUnresolved
            )
        });
        if page.skill_routes.iter().any(conflicting_capabilities) {
            page.warnings.push(MemoryWarning::RouteConflict);
        }
        if page
            .skill_routes
            .iter()
            .any(|route| route.resolution != MemoryRouteResolution::Current)
        {
            page.warnings.push(MemoryWarning::RouteUnresolved);
        }
        page.returned = visible + mandatory_rows(&page.outcome);
        let next = start + visible;
        let more = selection.more || visible < selection.selected;
        page.next_cursor = if more && next > start && next <= MemoryBudgetLimits::MAXIMUM.rows {
            Some(cursor.continuation(store, next)?)
        } else {
            None
        };
        // Account for the native CLI's trailing newline as well as the payload.
        if output.render(page)?.len() < limits.recovery_bytes as usize {
            if visible == 0 && selection.selected > 0 {
                return Err(DbError::from(MemoryContractError::ReadOutputTooSmall).into());
            }
            return Ok(());
        }
        if !page.warnings.contains(&MemoryWarning::OutputLimit) {
            page.warnings.push(MemoryWarning::OutputLimit);
        }
        if !page.navigation.is_empty() {
            page.navigation.pop();
            continue;
        }
        if page.discovery.take().is_some() {
            continue;
        }
        if remove_last_optional_row(page) {
            visible = visible.checked_sub(1).ok_or(DbError::MemoryStateInvalid)?;
            continue;
        }
        return Err(DbError::from(MemoryContractError::ReadOutputTooSmall).into());
    }
}

/// The exact private assignment and checkpoint consume the same row budget.
const fn mandatory_rows(outcome: &MemoryReadOutcome) -> u32 {
    if let MemoryReadOutcome::Agent { checkpoint, .. } = outcome {
        if checkpoint.is_some() { 2 } else { 1 }
    } else {
        0
    }
}

/// Trim from the end of the stable logical ordering used by `select_facts`.
fn remove_last_optional_row(page: &mut MemoryRecoveryPage) -> bool {
    match &mut page.outcome {
        MemoryReadOutcome::Agent { facts, .. } | MemoryReadOutcome::SharedContext { facts } => {
            if facts.last().is_some_and(|fact| !is_governing_fact(fact))
                || page.skill_routes.is_empty()
            {
                facts.pop().is_some()
            } else {
                page.skill_routes.pop().is_some()
            }
        }
        MemoryReadOutcome::Assignments { assignments } => assignments.pop().is_some(),
        _ => false,
    }
}

/// Overarching context must remain visible ahead of initiative-specific orientation.
fn is_governing_fact(fact: &StoredMemoryFact) -> bool {
    matches!(
        fact.fact.body.kind(),
        MemoryKind::ProjectGoal | MemoryKind::ProjectScope
    )
}

/// Expose reusable path selection only when the caller can verify its structural status.
fn navigation(
    store: &AtlasStore,
    outcome: &MemoryReadOutcome,
    project: ProjectInstanceId,
    source: MemorySourceState,
) -> ServiceResult<Vec<MemoryNavigation>> {
    let (facts, lane) = match outcome {
        MemoryReadOutcome::SharedContext { facts } => (facts.as_slice(), None),
        MemoryReadOutcome::Agent {
            facts,
            assignment,
            checkpoint,
        } => (
            facts.as_slice(),
            Some((
                assignment.terms.scope.as_slice(),
                checkpoint
                    .as_ref()
                    .map(|value| value.checkpoint.evidence.as_slice()),
            )),
        ),
        MemoryReadOutcome::Assignments { .. }
        | MemoryReadOutcome::Handoff { .. }
        | MemoryReadOutcome::Status => return Ok(Vec::new()),
    };
    let references = lane
        .into_iter()
        .flat_map(|(scope, checkpoint)| scope.iter().chain(checkpoint.into_iter().flatten()))
        .chain(facts.iter().flat_map(|row| row.fact.references.iter()));
    let mut output: Vec<MemoryNavigation> = Vec::new();
    for reference in references {
        let (path, capability) = match reference {
            MemoryReference::Folder { path } => {
                (path.path().as_str(), NavigationNextCapability::Files)
            }
            MemoryReference::File { path, .. } | MemoryReference::Symbol { path, .. } => {
                (path.path().as_str(), NavigationNextCapability::Summary)
            }
            _ => continue,
        };
        if output.iter().any(|item| &item.reference == reference) {
            continue;
        }
        let state = match source {
            MemorySourceState::RefreshRequired => MemoryNavigationState::RefreshRequired,
            MemorySourceState::Unverified => MemoryNavigationState::Unverified,
            MemorySourceState::Fresh(_)
                if store.load_node_by_path(path)?.is_none_or(|indexed| {
                    (indexed.node.kind == NodeKind::Folder)
                        != matches!(reference, MemoryReference::Folder { .. })
                }) =>
            {
                MemoryNavigationState::MissingPath
            }
            MemorySourceState::Fresh(generation) => {
                verified_reference_state(store, project, generation, reference)?
            }
        };
        let next_call = matches!(
            state,
            MemoryNavigationState::CurrentPath
                | MemoryNavigationState::CurrentSymbol
                | MemoryNavigationState::UnresolvedSymbol
                | MemoryNavigationState::SpanNeedsVerification
                | MemoryNavigationState::Unverified
        )
        .then(|| NavigationNextCall {
            capability,
            path: path.to_owned(),
        });
        // Reserve a small explicit state before fitting the page, so an
        // oversized catalog link never costs a continuation or silently vanishes.
        let architecture = matches!(
            (reference, state),
            (
                MemoryReference::File { .. },
                MemoryNavigationState::CurrentPath
            ) | (
                MemoryReference::Symbol { .. },
                MemoryNavigationState::CurrentSymbol
            )
        )
        .then_some(MemoryArchitecture::NotEvaluated);
        output.push(MemoryNavigation {
            architecture,
            state,
            next_call,
            path: path.to_owned(),
            reference: reference.clone(),
        });
        if output.len() == NAVIGATION_LIMIT {
            break;
        }
    }
    Ok(output)
}

/// Discover conventional guides only in a verified index. Never read or
/// execute their contents. Keep the highest priority direct assignment anchor.
fn discover_guidance(store: &AtlasStore, output: &mut Vec<MemoryNavigation>) -> ServiceResult<()> {
    let mut candidates = vec!["AGENTS.md".to_owned()];
    // Probe at most eight ancestors, nearest first, for one selected task.
    if let Some(task) = output.iter().find(|row| {
        matches!(
            row.state,
            MemoryNavigationState::CurrentPath
                | MemoryNavigationState::CurrentSymbol
                | MemoryNavigationState::SpanNeedsVerification
                | MemoryNavigationState::UnresolvedSymbol
        )
    }) {
        let path = task.path.as_str();
        let folder = if matches!(task.reference, MemoryReference::Folder { .. }) {
            Some(path)
        } else {
            path.rsplit_once('/').map(|(parent, _)| parent)
        };
        for parent in std::iter::successors(folder, |path| {
            path.rsplit_once('/').map(|(parent, _)| parent)
        })
        .take(8)
        {
            if parent != "." {
                candidates.push(format!("{parent}/AGENTS.md"));
            }
        }
    }
    candidates.extend(
        [
            "memory-bank/README.md",
            "README.md",
            "atlas.architecture.json",
        ]
        .map(str::to_owned),
    );
    let nodes = store.load_nodes_by_paths(&candidates)?;
    let mut guides = Vec::new();
    for path in candidates {
        if !nodes.iter().any(|entry| {
            entry.node.path == path
                && entry.node.kind == NodeKind::File
                && entry.node.content_hash.is_some()
        }) {
            continue;
        }
        if let Some(position) = output.iter().position(|row| row.path == path) {
            guides.push(output.remove(position));
            continue;
        }
        let Ok(file) = path.clone().try_into() else {
            continue;
        };
        guides.push(MemoryNavigation {
            architecture: None,
            state: MemoryNavigationState::IndexedCandidate,
            reference: MemoryReference::File {
                path: file,
                span: None,
            },
            next_call: Some(NavigationNextCall {
                capability: NavigationNextCapability::Summary,
                path: path.clone(),
            }),
            path,
        });
    }
    if !output.is_empty() && guides.len() >= NAVIGATION_LIMIT - 1 {
        guides.insert(NAVIGATION_LIMIT - 2, output.remove(0));
    }
    guides.append(output);
    *output = guides;
    Ok(())
}

/// Keep graph verification and architecture recovery on one portable identity.
fn symbol_selector(reference: &MemoryReference) -> Option<SymbolSelector> {
    let MemoryReference::Symbol {
        path,
        name,
        symbol_kind,
        parent,
        signature,
        ..
    } = reference
    else {
        return None;
    };
    Some(SymbolSelector {
        file: path.path().clone(),
        name: name.clone(),
        kind: *symbol_kind,
        parent: parent.clone(),
        signature: signature.clone(),
    })
}

/// Confirm that an unambiguous diagram declaration is the exact symbol
/// verified by memory recovery, including qualified scope and signature.
/// Reuse the complete, path-ordered batch already read for the catalog.
///
/// # Errors
///
/// Propagates storage, work-limit and cancellation errors from qualification.
pub fn memory_declaration_matches(
    store: &AtlasStore,
    batch: &projectatlas_db::SymbolBatchRead,
    reference: &MemoryReference,
    control: &projectatlas_core::IndexWorkControl,
) -> ServiceResult<bool> {
    let Some(selector) = symbol_selector(reference) else {
        return Ok(false);
    };
    if batch.truncated || batch.reached_limit.is_some() {
        return Ok(false);
    }
    let path = selector.file.as_str();
    let Some(rows) = batch
        .rows
        .chunk_by(|a, b| a.path == b.path)
        .find(|group| group.first().is_some_and(|row| row.path == path))
    else {
        return Ok(false);
    };
    let mut found = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.name == selector.name.as_str());
    let Some((ordinal, row)) = found.next() else {
        return Ok(false);
    };
    if found.next().is_some() {
        return Ok(false);
    }
    let parents = crate::DeclarationParents::load(
        store,
        path,
        rows,
        true,
        projectatlas_db::MAX_SYMBOL_BATCH_DECODED_BYTES.saturating_sub(batch.work.decoded_bytes),
        Some(control),
    )?;
    Ok(parents.is_some_and(|p| p.matches(ordinal, row, &selector)))
}

/// Reuse canonical graph selectors for identity; a prior source span always requires rechecking.
fn verified_reference_state(
    store: &AtlasStore,
    project: ProjectInstanceId,
    generation: IndexGeneration,
    reference: &MemoryReference,
) -> ServiceResult<MemoryNavigationState> {
    if let Some(symbol) = symbol_selector(reference) {
        let selector = EntitySelector::Symbol { symbol };
        let key = GraphEntityKey::new(project, &selector);
        if store
            .repository_graph_entity(&key)?
            .is_none_or(|entity| entity.generation() != generation)
        {
            return Ok(MemoryNavigationState::UnresolvedSymbol);
        }
        return Ok(
            if matches!(reference, MemoryReference::Symbol { span: Some(_), .. }) {
                MemoryNavigationState::SpanNeedsVerification
            } else {
                MemoryNavigationState::CurrentSymbol
            },
        );
    }
    if matches!(reference, MemoryReference::File { span: Some(_), .. }) {
        Ok(MemoryNavigationState::SpanNeedsVerification)
    } else {
        Ok(MemoryNavigationState::CurrentPath)
    }
}
