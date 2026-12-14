//! Recovery ranking and cursor isolation through a real worktree database.

use super::{MemoryOutput, MemoryReadAuthority, MemorySourceState, recover_memory};
use crate::ServiceError;
use projectatlas_core::memory::{
    MIN_MEMORY_RECOVERY_BYTES, MemoryAgentInstance, MemoryBudgetLimits, MemoryContractError,
    MemoryKey, MemoryRead, MemoryReadOutcome, MemoryRecoveryPage, MemoryUpdateOutcome,
    decode_memory_request,
};
use projectatlas_db::{AtlasStore, DbError, MemoryWriteAuthority};
use serde_json::json;
use std::{error::Error, fs, io};

/// Return a bounded diagnostic without printing authored test content.
fn require(condition: bool, message: &'static str) -> Result<(), Box<dyn Error>> {
    if condition {
        return Ok(());
    }
    Err(io::Error::other(message).into())
}

/// Read the sole fact under the test's explicit one-row budget.
fn returned_key(page: &MemoryRecoveryPage) -> Option<&str> {
    let MemoryReadOutcome::SharedContext { facts } = &page.outcome else {
        return None;
    };
    match facts.as_slice() {
        [fact] => Some(fact.fact.key.as_str()),
        _ => None,
    }
}

#[test]
fn recovery_ranks_across_indexed_pages_and_binds_the_cursor() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    let other_root = fixture.path().join("other-worktree");
    fs::create_dir(&root)?;
    fs::create_dir(&other_root)?;
    let store = AtlasStore::open_for_project(&fixture.path().join("atlas.db"), &root)?;
    let other = AtlasStore::open_for_project(&fixture.path().join("other.db"), &other_root)?;
    let limits = MemoryBudgetLimits::default();
    let upsert: Vec<_> = (0..70)
        .map(|number| {
            let summary = if number == 69 {
                "Priority reference for recovery"
            } else {
                "Ordinary architecture reference"
            };
            json!({
                "key": format!("arch-{number:02}"), "summary": summary, "review": "reviewed",
                "lifecycle": {"state": "current"}, "body": {"kind": "architecture"},
            })
        })
        .collect();
    let wire = json!({"scope":"shared_context", "expected_revision":"0", "upsert": upsert});
    let write = store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&wire)?)?,
        &MemoryWriteAuthority::LocalOperator,
        limits,
        100,
    )?;
    if !matches!(write, MemoryUpdateOutcome::Changed { .. }) {
        return Err(io::Error::other("recovery fixture was not written").into());
    }
    let mut request: MemoryRead = serde_json::from_value(json!({
        "scope": {"view":"shared_context"}, "query":"priority", "limit":1,
    }))?;
    let recover = |store: &AtlasStore, request: &MemoryRead, now| {
        recover_memory(
            store,
            request,
            &MemoryReadAuthority::LocalOperator,
            limits,
            MemorySourceState::Unverified,
            MemoryOutput::Json,
            now,
        )
    };
    let page = recover(&store, &request, 101)?;
    require(
        returned_key(&page) == Some("arch-69"),
        "later matching fact ranked too low",
    )?;
    request.cursor = page.next_cursor;
    require(
        request.cursor.is_some(),
        "first recovery page lacks a continuation",
    )?;
    let second = recover(&store, &request, 120)?;
    require(
        returned_key(&second) == Some("arch-00") && second.evaluated_at == 101,
        "continuation changed ranking or evaluation time",
    )?;
    require(
        matches!(
            recover(&other, &request, 120),
            Err(ServiceError::Db(DbError::MemoryContract(
                MemoryContractError::InvalidCursor
            )))
        ),
        "continuation was accepted by another worktree",
    )?;
    require(
        matches!(
            recover(&store, &request, 401),
            Err(ServiceError::Db(DbError::MemoryContract(
                MemoryContractError::StaleCursor
            )))
        ),
        "expired continuation was accepted",
    )?;
    request.query = None;
    require(
        matches!(
            recover(&store, &request, 120),
            Err(ServiceError::Db(DbError::MemoryContract(
                MemoryContractError::InvalidCursor
            )))
        ),
        "continuation was accepted with a changed filter",
    )?;
    Ok(())
}

#[test]
fn agent_recovery_preserves_mandatory_context_at_budget_boundaries() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let store = AtlasStore::open_for_project(&fixture.path().join("atlas.db"), &root)?;
    let limits = MemoryBudgetLimits::default();
    let target = json!({
        "project_instance": store.memory_store_state()?.project_instance,
        "agent_instance": "worker", "assignment": "1-storage-review",
    });
    let write = |wire: serde_json::Value| -> Result<_, Box<dyn Error>> {
        let update = store.apply_memory_update(
            decode_memory_request(&serde_json::to_vec(&wire)?)?,
            &MemoryWriteAuthority::LocalOperator,
            limits,
            100,
        )?;
        if let MemoryUpdateOutcome::Changed { revision, .. } = update {
            Ok(revision)
        } else {
            Err(io::Error::other("agent fixture was not written").into())
        }
    };
    let assignment = write(json!({
        "scope": "assignment", "target": target, "expected_revision": "0",
        "change": {"action":"admit", "terms":{
            "outcome": "Verify source", "completion": "Return evidence",
            "constraints": "Check the exact source. ".repeat(65).trim_end(),
        }},
    }))?;
    write(json!({
        "scope": "checkpoint", "target": target, "expected_revision": "0",
        "assignment_revision": assignment,
        "change": {"action":"replace", "checkpoint":{
            "progress": "Verified source spans. ".repeat(65).trim_end(),
            "next_action": "Return the evidence",
        }},
    }))?;
    write(json!({
        "scope": "shared_context", "expected_revision": "0", "upsert": [
            {"key":"project", "summary":"Project purpose", "review":"reviewed",
             "lifecycle":{"state":"current"}, "body":{"kind":"project_goal"}},
            {"key":"system", "summary":"Verified architecture", "review":"reviewed",
             "lifecycle":{"state":"current"}, "body":{"kind":"architecture"}},
        ],
    }))?;
    let request = |limit| -> Result<MemoryRead, serde_json::Error> {
        serde_json::from_value(json!({"scope":{"view":"agent", "target":target}, "limit":limit}))
    };
    let recover = |request: &MemoryRead, limits| {
        recover_memory(
            &store,
            request,
            &MemoryReadAuthority::LocalOperator,
            limits,
            MemorySourceState::Unverified,
            MemoryOutput::Json,
            101,
        )
    };
    for limit in [1, 2] {
        require(
            matches!(
                recover(&request(limit)?, limits),
                Err(ServiceError::Db(DbError::MemoryContract(
                    MemoryContractError::ReadLimitTooSmall { minimum: 3 }
                )))
            ),
            "agent recovery accepted a limit too small for a checkpoint and pageable context",
        )?;
    }
    let mut request = request(3)?;
    let page = recover(&request, limits)?;
    require(page.returned == 3, "first agent page lost required rows")?;
    request.cursor = page.next_cursor;
    require(
        request.cursor.is_some(),
        "first agent page lacks a continuation",
    )?;
    let second = recover(&request, limits)?;
    require(
        second.returned == 3 && second.next_cursor.is_none(),
        "second agent page lost or repeated rows",
    )?;
    request.cursor = None;
    let other = MemoryReadAuthority::VerifiedAgent(MemoryAgentInstance {
        project_instance: store.memory_store_state()?.project_instance,
        agent_instance: MemoryKey::try_from("other-worker".to_owned())?,
    });
    require(
        matches!(
            recover_memory(
                &store,
                &request,
                &other,
                limits,
                MemorySourceState::Unverified,
                MemoryOutput::Json,
                101
            ),
            Err(ServiceError::Db(DbError::MemoryContract(
                MemoryContractError::ScopeNotAdmitted
            )))
        ),
        "same-worktree sibling received the private agent lane",
    )?;
    require(
        matches!(
            recover(
                &request,
                MemoryBudgetLimits {
                    recovery_bytes: MIN_MEMORY_RECOVERY_BYTES,
                    ..limits
                }
            ),
            Err(ServiceError::Db(DbError::MemoryContract(
                MemoryContractError::ReadOutputTooSmall
            )))
        ),
        "agent recovery claimed success without room for the assignment and checkpoint",
    )?;
    write(json!({
        "scope":"assignment", "target":target, "expected_revision":assignment,
        "change":{"action":"complete"},
    }))?;
    request.limit = Some(std::num::NonZeroU16::try_from(2_u16)?);
    let recover_at = |request: &MemoryRead, now| {
        recover_memory(
            &store,
            request,
            &MemoryReadAuthority::LocalOperator,
            limits,
            MemorySourceState::Unverified,
            MemoryOutput::Json,
            now,
        )
    };
    let cutoff = 100 + 7 * 24 * 60 * 60;
    let prior = recover_at(&request, cutoff - 1)?;
    request.cursor = prior.next_cursor;
    require(
        request.cursor.is_some()
            && matches!(
                recover_at(&request, cutoff),
                Err(ServiceError::Db(DbError::MemoryContract(
                    MemoryContractError::StaleCursor
                )))
            ),
        "a prior continuation exposed private terms after terminal retention expired",
    )?;
    Ok(())
}

#[test]
fn selected_initiative_filters_all_shared_modes_and_merges_skill_routes()
-> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let store = AtlasStore::open_for_project(&fixture.path().join("atlas.db"), &root)?;
    let limits = MemoryBudgetLimits::default();
    let issue = json!({"kind":"issue","issue":{"number":314}});
    let sibling = json!({"kind":"issue","issue":{"number":388}});
    let route = |key, scope, selector, requirement| {
        json!({
            "key":key, "summary":"Read the governing workflow", "review":"reviewed",
            "lifecycle":{"state":"current"}, "body":{"kind":"skill_route","route":{
                "scope":scope, "selector":selector, "requirement":requirement, "read_order":1,
                "rationale":"Use the accepted workflow", "resolution":"current",
            }},
        })
    };
    let project_skill = route(
        "project",
        json!({"scope":"project_goal"}),
        "rust",
        "recommended",
    );
    let issue_skill = route(
        "active",
        json!({"scope":"active_issue", "target":issue}),
        "rust",
        "required",
    );
    let sibling_skill = route(
        "sibling",
        json!({"scope":"active_issue", "target":sibling}),
        "linux",
        "required",
    );
    let wire = json!({"scope":"shared_context", "expected_revision":"0", "upsert":[
        project_skill, issue_skill, sibling_skill,
        {"key":"active-progress", "summary":"Verified active issue work", "review":"reviewed",
         "lifecycle":{"state":"current"}, "body":{"kind":"checkpoint","issue":{"number":314},
         "next_action":"Return evidence"}},
    ]});
    store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&wire)?)?,
        &MemoryWriteAuthority::LocalOperator,
        limits,
        100,
    )?;
    let read = |request| -> Result<_, Box<dyn Error>> {
        let request = serde_json::from_value(request)?;
        Ok(recover_memory(
            &store,
            &request,
            &MemoryReadAuthority::LocalOperator,
            limits,
            MemorySourceState::Unverified,
            MemoryOutput::Json,
            101,
        )?)
    };
    let default = read(json!({"scope":{"view":"shared_context"}}))?;
    require(
        default.returned == 1,
        "default project recovery included an unrelated initiative",
    )?;
    let active = read(json!({"scope":{"view":"shared_context"}, "initiative":issue}))?;
    require(
        active.returned == 2
            && matches!(
                active.skill_routes.as_slice(),
                [route] if route.applicability.len() == 2
                    && route.requirement == projectatlas_core::memory::MemoryRouteRequirement::Required
            ),
        "ranked recovery did not merge governing and initiative skill applicability",
    )?;
    let list = read(json!({
        "scope":{"view":"shared_context"}, "initiative":issue, "mode":"list", "kind":"skill_route",
    }))?;
    require(
        list.returned == 2,
        "kind list crossed the admitted initiative",
    )?;
    let exact = read(json!({
        "scope":{"view":"shared_context"}, "initiative":issue,
        "identity":{"kind":"skill_route","key":"sibling"},
    }))?;
    require(
        exact.returned == 0,
        "exact read crossed the admitted initiative",
    )?;
    for (revision, override_id, expected_conflict) in [(1, "rust-v2", true), (2, "rust-v1", false)]
    {
        let mut routes = wire["upsert"]
            .as_array()
            .ok_or_else(|| io::Error::other("missing fixture routes"))?[..2]
            .to_vec();
        routes[0]["body"]["route"]["capability"] = json!("rust-v1");
        routes[1]["body"]["route"]["capability"] = json!(override_id);
        let change = json!({"scope":"shared_context", "expected_revision":revision.to_string(), "upsert":routes});
        store.apply_memory_update(
            decode_memory_request(&serde_json::to_vec(&change)?)?,
            &MemoryWriteAuthority::LocalOperator,
            limits,
            101,
        )?;
        let merged = read(json!({"scope":{"view":"shared_context"}, "initiative":issue}))?;
        let route = &merged.skill_routes[0];
        let identities = route
            .applicability
            .iter()
            .filter_map(|entry| {
                entry
                    .capability
                    .as_ref()
                    .map(projectatlas_core::memory::MemoryLogicalRoute::as_str)
            })
            .collect::<Vec<_>>();
        require(
            identities == ["rust-v1", override_id],
            "lost scope-specific capability identities",
        )?;
        require(
            merged
                .warnings
                .contains(&super::MemoryWarning::RouteConflict)
                == expected_conflict
                && merged
                    .warnings
                    .contains(&super::MemoryWarning::RouteUnresolved)
                    == expected_conflict
                && (route.resolution == super::MemoryRouteResolution::Stale) == expected_conflict,
            "failed to identify or clear a route conflict",
        )?;
        let plain = read(json!({"scope":{"view":"shared_context"}}))?;
        require(
            plain.warnings.is_empty() && plain.skill_routes[0].applicability.len() == 1,
            "other scope introduced a false conflict",
        )?;
    }
    let retire = json!({
        "scope":"shared_context", "expected_revision":"3",
        "remove":[{"kind":"skill_route","key":"active"}],
    });
    store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&retire)?)?,
        &MemoryWriteAuthority::LocalOperator,
        limits,
        102,
    )?;
    let current = read(json!({"scope":{"view":"shared_context"}, "initiative":issue}))?;
    require(
        matches!(
            current.skill_routes.as_slice(),
            [route] if route.applicability.len() == 1
                && route.requirement == projectatlas_core::memory::MemoryRouteRequirement::Recommended
        ),
        "retiring issue-specific instructions changed the governing project route",
    )?;
    Ok(())
}
