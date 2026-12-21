//! Memory Atlas transaction, hydration, and query-plan contracts.

use super::{
    APPLICABLE_FACT_PAGE, EXACT_FACT_PAGE, INITIATIVE_FACT_PAGE, KIND_FACT_PAGE, MemoryFactFilter,
    MemoryFactPageSelection, PROJECT_FACT_PAGE, create_schema, register_memory_contains,
};
use crate::{AtlasStore, MemoryWriteAuthority};
use projectatlas_core::memory::{
    MemoryBudgetLimits, MemoryRevision, MemoryUpdate, MemoryUpdateOutcome, MemoryWriteScope,
    decode_memory_request,
};
use rusqlite::{Connection, params};
use std::{error::Error, fs, io, num::NonZeroU32};

/// Test evidence with a bounded diagnostic on failure.
fn require(condition: bool, message: &'static str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(message).into())
    }
}

/// Small valid replacement composed through the same safe entry decoder as adapters.
fn proposed_goal(revision: MemoryRevision, summary: &str) -> Result<MemoryUpdate, Box<dyn Error>> {
    let body = serde_json::json!({
        "scope": "shared_context", "expected_revision": revision, "upsert": [{
            "key": "projectatlas", "summary": summary, "review": "reviewed",
            "lifecycle": {"state": "current"}, "body": {"kind": "project_goal"},
        }],
    });
    Ok(decode_memory_request(&serde_json::to_vec(&body)?)?)
}

#[test]
fn shared_memory_replacement_noop_conflict_and_pressure_are_atomic() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("selected-worktree");
    fs::create_dir(&root)?;
    let database = temp.path().join("atlas.db");
    let store = AtlasStore::open_for_project(&database, &root)?;
    let original = store.memory_store_state()?;
    let revision_one = MemoryRevision::INITIAL.next()?;
    let defaults = MemoryBudgetLimits::default();
    let actor = MemoryWriteAuthority::LocalOperator;
    let changed = store.apply_memory_update(
        proposed_goal(original.shared_revision, "ProjectAtlas orientation")?,
        &actor,
        defaults,
        101,
    )?;
    require(
        changed
            == MemoryUpdateOutcome::Changed {
                revision: revision_one,
                scope: MemoryWriteScope::SharedContext,
            },
        "initial write must advance shared memory once",
    )?;

    let rows = NonZeroU32::new(1).ok_or_else(|| io::Error::other("nonzero page"))?;
    let stored = store.memory_fact_page(MemoryFactFilter::Project, 102, 0, rows)?;
    require(stored.facts.len() == 1, "saved goal missing")?;
    require(
        stored.state.usage.rows == 1 && stored.state.usage.retained_bytes > 0,
        "authored accounting",
    )?;
    let noop = store.apply_memory_update(
        proposed_goal(revision_one, "ProjectAtlas orientation")?,
        &actor,
        defaults,
        110,
    )?;
    require(
        noop == MemoryUpdateOutcome::Unchanged {
            revision: revision_one,
        },
        "identical state must be a no-op",
    )?;
    let stale = AtlasStore::open_for_project(&database, &root)?;
    let conflict = stale.apply_memory_update(
        proposed_goal(original.shared_revision, "Stale writer")?,
        &actor,
        defaults,
        110,
    )?;
    require(
        conflict
            == MemoryUpdateOutcome::Conflict {
                scope: MemoryWriteScope::SharedContext,
                revision: revision_one,
            },
        "stale writer must observe the committed scope stamp",
    )?;

    let strict = MemoryBudgetLimits {
        record_bytes: 32,
        ..defaults
    };
    let pressure = store.apply_memory_update(
        proposed_goal(
            revision_one,
            "Oversize replacement under the configured record budget",
        )?,
        &actor,
        strict,
        120,
    )?;
    require(
        matches!(pressure, MemoryUpdateOutcome::Pressure { .. }),
        "tight configured byte limit must refuse the proposed update",
    )?;
    require(
        store.memory_fact_page(MemoryFactFilter::Project, 120, 0, rows)? == stored,
        "no-op, conflict and pressure must preserve bytes, timestamps and revisions",
    )?;
    Ok(())
}

#[test]
fn shared_reflection_rolls_back_expiry_with_pressure_and_exhaustion() -> Result<(), Box<dyn Error>>
{
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let database = fixture.path().join("memory.db");
    let store = AtlasStore::open_for_project(&database, &root)?;
    let actor = MemoryWriteAuthority::LocalOperator;
    let defaults = MemoryBudgetLimits::default();
    let initial = serde_json::json!({
        "scope": "shared_context", "expected_revision": "0", "upsert": [
            {"key":"project", "summary":"Preserve authored purpose", "review":"reviewed",
             "lifecycle":{"state":"current"}, "body":{"kind":"project_goal"}},
            {"key":"prior", "summary":"Prior accepted decision", "review":"reviewed",
             "lifecycle":{"state":"current"}, "body":{"kind":"decision"}},
            {"key":"temporary", "summary":"Volatile initiative checkpoint", "review":"reviewed",
             "lifecycle":{"state":"volatile","expires_at":20},
             "body":{"kind":"checkpoint","next_action":"Confirm the decision"}},
        ]
    });
    let submit = |wire: &serde_json::Value, limits, time| -> Result<_, Box<dyn Error>> {
        let update = decode_memory_request(&serde_json::to_vec(wire)?)?;
        Ok(store.apply_memory_update(update, &actor, limits, time)?)
    };
    let admitted = submit(&initial, defaults, 10)?;
    let MemoryUpdateOutcome::Changed { revision, .. } = admitted else {
        return Err(io::Error::other("initial reflection was not stored").into());
    };
    let before = store.memory_store_state()?;
    let tight = MemoryBudgetLimits {
        rows: 2,
        recovery_rows: 2,
        checkpoints: 2,
        ..defaults
    };
    let too_tight = MemoryBudgetLimits {
        rows: 1,
        recovery_rows: 1,
        checkpoints: 1,
        ..defaults
    };
    let preview = store.preview_memory_cleanup(too_tight, 21)?;
    let preview_token = preview
        .preview_token
        .as_deref()
        .ok_or_else(|| io::Error::other("cleanup preview token missing"))?;
    require(
        preview.after.rows == 2
            && matches!(
                store.apply_memory_cleanup(too_tight, 21, preview_token),
                Err(crate::DbError::MemoryCleanupPressure)
            )
            && store.memory_store_state()? == before,
        "compaction applied a partial reclaim under protected pressure",
    )?;
    let pressure = serde_json::json!({
        "scope": "shared_context", "expected_revision": revision, "upsert": [
            {"key":"release", "summary":"Release workflow", "review":"reviewed",
             "lifecycle":{"state":"current"}, "body":{"kind":"workflow"}},
        ]
    });
    require(
        matches!(
            submit(&pressure, tight, 21)?,
            MemoryUpdateOutcome::Pressure { .. }
        ) && store.memory_store_state()? == before,
        "pressure partially committed a replacement or eligible expiry",
    )?;
    let reflection = serde_json::json!({
        "scope": "shared_context", "expected_revision": revision,
        "remove":[{"kind":"project_goal","key":"project"}],
        "upsert":[
            {"key":"latest", "summary":"Current accepted decision", "review":"reviewed",
             "lifecycle":{"state":"current"}, "body":{"kind":"decision","supersedes":"prior"}},
        ]
    });
    let changed = submit(&reflection, tight, 21)?;
    require(
        changed
            == MemoryUpdateOutcome::Changed {
                revision: revision.next()?,
                scope: MemoryWriteScope::SharedContext,
            },
        "reflection did not commit exactly one revision",
    )?;
    let page = store.memory_fact_page(MemoryFactFilter::Project, 21, 0, NonZeroU32::MIN)?;
    require(
        page.state.usage.rows == 1
            && matches!(page.facts.as_slice(), [row] if row.fact.key.as_str() == "latest"),
        "reflection did not apply exact removal, supersession, and eligible expiry together",
    )?;
    let locker = Connection::open(&database)?;
    locker.execute_batch("BEGIN IMMEDIATE")?;
    store.connection.busy_timeout(std::time::Duration::ZERO)?;
    let busy = store.apply_memory_update(
        proposed_goal(page.state.shared_revision, "Must not enter a locked store")?,
        &actor,
        defaults,
        22,
    );
    locker.execute_batch("ROLLBACK")?;
    require(
        matches!(
            busy,
            Err(crate::DbError::Sqlite(rusqlite::Error::SqliteFailure(error, _)))
                if error.code == rusqlite::ErrorCode::DatabaseBusy
        ) && store.memory_store_state()? == page.state,
        "busy SQLite writer partially changed the authored state",
    )?;
    store.connection.execute(
        "UPDATE memory_atlas_state SET sequence = ?1 WHERE singleton = 1",
        [i64::MAX],
    )?;
    let exhausted = store.memory_store_state()?;
    let failure = store.apply_memory_update(
        proposed_goal(
            exhausted.shared_revision,
            "Must not partially enter an exhausted store",
        )?,
        &actor,
        defaults,
        22,
    );
    require(
        matches!(
            failure,
            Err(crate::DbError::MemoryContract(
                projectatlas_core::memory::MemoryContractError::RevisionExhausted
            ))
        ) && store.memory_store_state()? == exhausted,
        "sequence exhaustion partially changed the authored state",
    )?;
    Ok(())
}

#[test]
fn bounded_shared_fact_queries_use_their_indexed_selection_shapes() -> Result<(), Box<dyn Error>> {
    let connection = Connection::open_in_memory()?;
    create_schema(&connection)?;
    let mut insert = connection.prepare_cached(
        "INSERT INTO memory_atlas_facts
         (kind, stable_key, reviewed, initiative_key, expires_at, revision, updated_at, payload, retained_bytes)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, 0, '{}', 2)",
    )?;
    for number in 0..96 {
        let checkpoint = number % 3 == 0;
        let kind = if checkpoint { "checkpoint" } else { "workflow" };
        let key = format!("fact-{number:02}");
        insert.execute(params![
            kind,
            key,
            number % 4 != 0,
            (number % 5 == 0).then_some("fixture-issue"),
            checkpoint.then_some(30 + number)
        ])?;
    }
    drop(insert);
    connection.execute_batch("ANALYZE")?;
    for (sql, values, index) in [
        (
            PROJECT_FACT_PAGE,
            vec![
                rusqlite::types::Value::Integer(20),
                5_i64.into(),
                0_i64.into(),
            ],
            "idx_memory_facts_project",
        ),
        (
            KIND_FACT_PAGE,
            vec![
                20_i64.into(),
                5_i64.into(),
                "workflow".to_owned().into(),
                0_i64.into(),
            ],
            "PRIMARY KEY",
        ),
        (
            INITIATIVE_FACT_PAGE,
            vec![
                20_i64.into(),
                5_i64.into(),
                "fixture-issue".to_owned().into(),
                0_i64.into(),
            ],
            "idx_memory_facts_initiative",
        ),
        (
            EXACT_FACT_PAGE,
            vec![
                20_i64.into(),
                "workflow".to_owned().into(),
                "fact-01".to_owned().into(),
            ],
            "PRIMARY KEY",
        ),
    ] {
        let mut statement = connection.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
        let plan = statement
            .query_map(rusqlite::params_from_iter(&values), |row| {
                row.get::<_, String>(3)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if !plan.iter().any(|entry| entry.contains(index))
            || plan.iter().any(|entry| entry.contains("TEMP B-TREE"))
        {
            return Err(
                io::Error::other(format!("obsolete fact plan for {index}: {plan:?}")).into(),
            );
        }
        let mut query = connection.prepare(sql)?;
        let actual = query
            .query_map(rusqlite::params_from_iter(values), |row| {
                row.get::<_, String>(1)
            })?
            .count();
        require(
            (1..=5).contains(&actual),
            "bounded indexed fact predicate failed",
        )?;
    }
    register_memory_contains(&connection)?;
    let mut ranked = connection.prepare(&format!("EXPLAIN QUERY PLAN {APPLICABLE_FACT_PAGE}"))?;
    let ranked_plan = ranked
        .query_map(
            params![
                20,
                "fixture-issue",
                None::<String>,
                None::<String>,
                true,
                "fixture",
                5,
                0
            ],
            |row| row.get::<_, String>(3),
        )?
        .collect::<Result<Vec<_>, _>>()?;
    for index in [
        "idx_memory_facts_project",
        "idx_memory_facts_initiative",
        "PRIMARY KEY",
    ] {
        require(
            ranked_plan.iter().any(|entry| entry.contains(index)),
            "ranked plan lost an exact scope or key index",
        )?;
    }
    Ok(())
}

#[test]
fn ranked_recovery_only_decodes_selected_payloads() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let store = AtlasStore::open_for_project(&fixture.path().join("memory.db"), &root)?;
    store.apply_memory_update(
        proposed_goal(MemoryRevision::INITIAL, "Select this governing fact")?,
        &MemoryWriteAuthority::LocalOperator,
        MemoryBudgetLimits::default(),
        1,
    )?;
    store.connection.execute_batch(
        "INSERT INTO memory_atlas_facts
           (kind, stable_key, reviewed, revision, updated_at, payload, retained_bytes)
         VALUES ('architecture', 'unselected', 1, 1, 1, '{}', 2);",
    )?;
    let page = store.memory_applicable_page(
        MemoryFactPageSelection {
            initiative: None,
            identity: None,
            kind: None,
            ranked: true,
            query: Some("governing"),
        },
        2,
        0,
        NonZeroU32::MIN,
    )?;
    require(
        page.more
            && matches!(page.facts.as_slice(), [row] if row.fact.key.as_str() == "projectatlas"),
        "ranked recovery decoded a payload outside the selected logical page",
    )?;
    Ok(())
}

#[test]
fn authored_memory_survives_publication_rollback_cleanup_and_same_root_restore()
-> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let database = fixture.path().join("memory.db");
    let backup_path = fixture.path().join("backup.db");
    let mut store = AtlasStore::open_for_project(&database, &root)?;
    let limits = MemoryBudgetLimits::default();
    let actor = MemoryWriteAuthority::LocalOperator;
    store.apply_memory_update(
        proposed_goal(
            MemoryRevision::INITIAL,
            "Preserved reviewed project direction",
        )?,
        &actor,
        limits,
        1,
    )?;
    let before = store.memory_fact_page(MemoryFactFilter::Project, 1, 0, NonZeroU32::MIN)?;
    let project = before.state.project_instance;
    let mut publication = store.begin_index_publication("memory-test-published")?;
    publication.replace_repository_graph(project, &[], &[], &[], &[])?;
    publication.complete()?;
    let published = store.index_publication()?;
    let mut interrupted = store.begin_index_publication("memory-test-rollback")?;
    interrupted.replace_repository_graph(project, &[], &[], &[], &[])?;
    drop(interrupted);
    store.connection.execute_batch(
        "INSERT INTO nodes(path, kind) VALUES('src/lib.rs', 'file');
         INSERT INTO summaries(node_id, summary_level, subject, summary)
           SELECT id, 'node', '', 'Derived source summary'
           FROM nodes WHERE path = 'src/lib.rs';",
    )?;
    store.clear_source_index_for_path("src/lib.rs")?;
    require(
        store.index_publication()? == published
            && store.memory_fact_page(MemoryFactFilter::Project, 1, 0, NonZeroU32::MIN)? == before,
        "some derived lifecycle changed authored memory or the accepted publication",
    )?;
    let mut backup = Connection::open(&backup_path)?;
    let backup_result = rusqlite::backup::Backup::new(&store.connection, &mut backup)?.step(-1)?;
    require(
        matches!(backup_result, rusqlite::backup::StepResult::Done),
        "same-root online backup did not complete",
    )?;
    drop(backup);
    store.apply_memory_update(
        proposed_goal(before.state.shared_revision, "Newer direction after backup")?,
        &actor,
        limits,
        2,
    )?;
    drop(store);
    let restored = AtlasStore::open_current_for_memory(&backup_path, &root)?;
    require(
        restored.memory_fact_page(MemoryFactFilter::Project, 2, 0, NonZeroU32::MIN)? == before
            && restored.index_publication()? == published,
        "same-root restore did not recover exact authored state and its publication",
    )?;
    Ok(())
}

#[test]
fn exact_agent_lanes_hold_independent_revisions_and_revoke_shared_progress()
-> Result<(), Box<dyn Error>> {
    use projectatlas_core::memory::{
        MemoryAgentInstance, MemoryAssignmentSelector, MemoryAssignmentStatus, MemoryContractError,
        MemoryKey,
    };

    let temp = tempfile::tempdir()?;
    let root = temp.path().join("worktree");
    let sibling = temp.path().join("unrelated-worktree");
    fs::create_dir(&root)?;
    fs::create_dir(&sibling)?;
    let database = temp.path().join("atlas.db");
    let store = AtlasStore::open_for_project(&database, &root)?;
    let copies = AtlasStore::open_for_project(&temp.path().join("sibling.db"), &sibling)?;
    let project = store.memory_store_state()?.project_instance;
    let agent = |name| -> Result<_, MemoryContractError> {
        Ok(MemoryAgentInstance {
            project_instance: project,
            agent_instance: MemoryKey::try_from(name)?,
        })
    };
    let agent_a = agent("subagent-a".to_owned())?;
    let agent_b = agent("subagent-b".to_owned())?;
    let parent = agent("main-agent".to_owned())?;
    let target_a = MemoryAssignmentSelector {
        project_instance: project,
        agent_instance: agent_a.agent_instance.clone(),
        assignment: MemoryKey::try_from("1-issue-314-storage".to_owned())?,
    };
    let target_b = MemoryAssignmentSelector {
        project_instance: project,
        agent_instance: agent_b.agent_instance.clone(),
        assignment: MemoryKey::try_from("2-issue-314-storage".to_owned())?,
    };
    let limits = MemoryBudgetLimits::default();
    let zero = MemoryRevision::INITIAL;
    let parent_a = MemoryWriteAuthority::VerifiedParent {
        actor: parent.clone(),
        target: target_a.clone(),
    };
    let parent_b = MemoryWriteAuthority::VerifiedParent {
        actor: parent.clone(),
        target: target_b.clone(),
    };
    let author_a = MemoryWriteAuthority::VerifiedCheckpoint { actor: agent_a };
    let author_b = MemoryWriteAuthority::VerifiedCheckpoint { actor: agent_b };
    let assignment = |target, revision, action, summary| -> Result<_, Box<dyn Error>> {
        let body = serde_json::json!({"scope":"assignment","target":target,"expected_revision":revision,"change":{
            "action": action,"terms":{"parent":parent,"outcome":summary,"constraints":"private constraint sentinel","completion":"Pass the assigned contracts"}
        }});
        Ok(decode_memory_request(&serde_json::to_vec(&body)?)?)
    };
    let checkpoint = |target, observed, active, progress, publish| -> Result<_, Box<dyn Error>> {
        let body = serde_json::json!({"scope":"checkpoint","target":target,"expected_revision":observed,"assignment_revision":active,"change":{
            "action":"replace","checkpoint":{"progress":progress,"next_action":"Verify ownership"},"handoff":publish
        }});
        Ok(decode_memory_request(&serde_json::to_vec(&body)?)?)
    };
    let forgery = serde_json::json!({"scope":"assignment","target":target_a,"expected_revision":zero,"change":{
        "action":"admit","terms":{"parent": {"project_instance":project,"agent_instance":"subagent-b"},"outcome":"Unrelated assignment","completion":"Finish"}
    }});
    let refused = store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&forgery)?)?,
        &author_b,
        limits,
        89,
    );
    require(
        matches!(
            refused,
            Err(crate::DbError::MemoryContract(
                MemoryContractError::ScopeNotAdmitted
            ))
        ),
        "verified actor identity must not grant proposed parent authority",
    )?;
    let first = store.apply_memory_update(
        assignment(&target_a, zero, "admit", "Review storage")?,
        &parent_a,
        limits,
        90,
    )?;
    let second = store.apply_memory_update(
        assignment(&target_b, zero, "admit", "Verify platform checks")?,
        &parent_b,
        limits,
        91,
    )?;
    let MemoryUpdateOutcome::Changed {
        revision: assignment_a,
        ..
    } = first
    else {
        return Err(io::Error::other("first assignment not admitted").into());
    };
    let MemoryUpdateOutcome::Changed {
        revision: assignment_b,
        ..
    } = second
    else {
        return Err(io::Error::other("second assignment not admitted").into());
    };

    let private = "old private progress sentinel";
    let handoff = serde_json::json!({"summary":"Verified storage results"});
    let wrong = store.apply_memory_update(
        checkpoint(&target_a, zero, assignment_a, private, handoff.clone())?,
        &author_b,
        limits,
        100,
    );
    require(
        matches!(
            wrong,
            Err(crate::DbError::MemoryContract(
                MemoryContractError::ScopeNotAdmitted
            ))
        ),
        "different verified actor must be refused",
    )?;
    let wrong_root = copies.apply_memory_update(
        checkpoint(&target_a, zero, assignment_a, private, handoff.clone())?,
        &author_a,
        limits,
        100,
    );
    require(
        matches!(
            wrong_root,
            Err(crate::DbError::MemoryContract(
                MemoryContractError::ScopeNotAdmitted
            ))
        ),
        "same lane keys must not select a different worktree",
    )?;

    let first = store.apply_memory_update(
        checkpoint(&target_a, zero, assignment_a, private, handoff.clone())?,
        &author_a,
        limits,
        100,
    )?;
    let sibling_writer = AtlasStore::open_for_project(&database, &root)?;
    let second = sibling_writer.apply_memory_update(
        checkpoint(
            &target_b,
            zero,
            assignment_b,
            "Other private progress",
            serde_json::Value::Null,
        )?,
        &author_b,
        limits,
        101,
    )?;
    let MemoryUpdateOutcome::Changed {
        revision: checkpoint_a,
        ..
    } = first
    else {
        return Err(io::Error::other("first checkpoint write failed").into());
    };
    let MemoryUpdateOutcome::Changed {
        revision: checkpoint_b,
        ..
    } = second
    else {
        return Err(io::Error::other("independent checkpoint write failed").into());
    };
    require(
        checkpoint_a.next()? == checkpoint_b,
        "independent scopes share one monotonic database sequence",
    )?;
    require(
        store.memory_store_state()?.shared_revision == zero,
        "agent checkpoint writes must preserve shared context stamp",
    )?;
    let (both, _) = store.memory_assignment_projections(
        0,
        NonZeroU32::new(4).ok_or_else(|| io::Error::other("nonzero page"))?,
    )?;
    let shared = serde_json::to_string(&both)?;
    let active = store.active_assignment_projection(&target_a, assignment_a)?;
    require(
        both.contains(&active)
            && matches!(
                copies.active_assignment_projection(&target_a, assignment_a),
                Err(crate::DbError::MemoryContract(
                    MemoryContractError::ScopeNotAdmitted
                ))
            ),
        "exact assignment must use the same public projection in the correct checkout",
    )?;
    require(
        both.len() == 2 && !shared.contains("private constraint") && !shared.contains(private),
        "assignment projection must exclude private terms and progress",
    )?;
    let published = store
        .memory_handoff_projection(&target_a)?
        .ok_or_else(|| io::Error::other("published handoff missing"))?;
    require(
        published.assignment_revision == assignment_a
            && published.handoff.summary.as_str() == "Verified storage results",
        "handoff should preserve chosen contents and assignment revision",
    )?;

    require(
        store.memory_handoff_revision(&target_a, assignment_a)? == Some(published.revision)
            && store
                .memory_handoff_revision(&target_b, assignment_b)?
                .is_none()
            && matches!(
                copies.memory_handoff_revision(&target_a, assignment_a),
                Err(crate::DbError::MemoryContract(
                    MemoryContractError::ScopeNotAdmitted
                ))
            ),
        "published, unpublished and wrong-checkout lanes must remain distinct",
    )?;
    // A second connection can revise the assignment between the public
    // stamp and payload reads. A reader must never combine those snapshots.
    let reader = AtlasStore::open_read_only_for_project(&database, &root)?;
    if !reader.has_active_read_snapshot() {
        reader.begin_index_read_snapshot()?;
    }
    let before = reader.memory_handoff_revision(&target_a, assignment_a)?;
    let changed = store.apply_memory_update(
        assignment(
            &target_a,
            assignment_a,
            "revise",
            "Recheck bounded read paths",
        )?,
        &parent_a,
        limits,
        102,
    )?;
    let MemoryUpdateOutcome::Changed {
        revision: revised, ..
    } = changed
    else {
        return Err(io::Error::other("parent revision failed").into());
    };
    require(
        matches!(
            store.memory_handoff_revision(&target_a, assignment_a),
            Err(crate::DbError::MemoryContract(
                MemoryContractError::ScopeNotAdmitted
            ))
        ) && store.memory_handoff_revision(&target_a, revised)?.is_none(),
        "a prior assignment cannot confirm a new lane with no handoff",
    )?;
    require(
        before == Some(published.revision)
            && reader.memory_handoff_projection(&target_a)? == Some(published),
        "a simultaneous revision changed an already captured publication",
    )?;
    reader.finish_index_read_snapshot()?;
    require(
        reader
            .memory_handoff_revision(&target_a, revised)?
            .is_none(),
        "a fresh read retained the old publication",
    )?;
    let current = store.memory_agent_snapshot(&target_a, 103)?;
    require(
        current.checkpoint.is_none() && store.memory_handoff_projection(&target_a)?.is_none(),
        "parent revision must revoke old live checkpoint and handoff",
    )?;
    require(
        store
            .memory_agent_snapshot(&target_b, 103)?
            .checkpoint_revision
            == checkpoint_b,
        "sibling checkpoint scope was changed by another parent revision",
    )?;
    let stale = store.apply_memory_update(
        checkpoint(
            &target_a,
            checkpoint_a,
            assignment_a,
            "Stale payload",
            handoff.clone(),
        )?,
        &author_a,
        limits,
        103,
    )?;
    require(
        stale
            == MemoryUpdateOutcome::Conflict {
                scope: MemoryWriteScope::Assignment {
                    target: target_a.clone(),
                },
                revision: revised,
            },
        "checkpoint must compare current assignment revision inside the write",
    )?;
    let next = store.apply_memory_update(
        checkpoint(
            &target_a,
            current.checkpoint_revision,
            revised,
            "Fresh evidence",
            handoff.clone(),
        )?,
        &author_a,
        limits,
        104,
    )?;
    require(
        matches!(next, MemoryUpdateOutcome::Changed { .. }),
        "a fresh checkpoint under revised terms should succeed",
    )?;

    let complete = decode_memory_request(&serde_json::to_vec(
        &serde_json::json!({"scope":"assignment","target":target_a,"expected_revision":revised,"change":{"action":"complete"}}),
    )?)?;
    let complete = store.apply_memory_update(complete, &parent_a, limits, 105)?;
    let MemoryUpdateOutcome::Changed {
        revision: terminal, ..
    } = complete
    else {
        return Err(io::Error::other("assignment was not completed").into());
    };
    let completed = store.memory_agent_snapshot(&target_a, 105)?;
    require(
        completed
            .assignment
            .as_ref()
            .is_some_and(|terms| terms.status == MemoryAssignmentStatus::Completed),
        "terminal state missing",
    )?;
    require(
        completed.checkpoint.is_none()
            && store.memory_handoff_projection(&target_a)?.is_none()
            && matches!(
                store.memory_handoff_revision(&target_a, terminal),
                Err(crate::DbError::MemoryContract(
                    MemoryContractError::ScopeNotAdmitted
                ))
            ),
        "completed lane must have no live checkpoint or publication",
    )?;
    let write = store.apply_memory_update(
        checkpoint(
            &target_a,
            completed.checkpoint_revision,
            terminal,
            "Latest revision still cannot write",
            handoff,
        )?,
        &author_a,
        limits,
        106,
    )?;
    require(
        write == MemoryUpdateOutcome::AssignmentUnavailable,
        "latest revision does not reopen a terminal assignment",
    )?;
    require(
        store.memory_agent_snapshot(&target_a, 106)? == completed,
        "terminal write attempt mutated the database",
    )?;
    let deadline = 105 + 7 * 24 * 60 * 60;
    require(
        store
            .memory_agent_snapshot(&target_a, deadline - 1)?
            .assignment
            .is_some()
            && store
                .memory_agent_snapshot(&target_a, deadline)?
                .assignment
                .is_none()
            && store.memory_store_state()? == completed.state,
        "read-only recovery exposed an expired terminal packet or mutated the retained state",
    )?;
    Ok(())
}

/// Race two scoped requests using independent connections and one start barrier.
fn race_memory_writes(
    database: &std::path::Path,
    root: &std::path::Path,
    left: MemoryUpdate,
    right: MemoryUpdate,
    now: u64,
) -> Result<[MemoryUpdateOutcome; 2], Box<dyn Error>> {
    let barrier = std::sync::Barrier::new(3);
    std::thread::scope(|scope| {
        let write = |update| {
            let opened = AtlasStore::open_current_for_memory(database, root);
            barrier.wait();
            opened.and_then(|store| {
                store.apply_memory_update(
                    update,
                    &MemoryWriteAuthority::LocalOperator,
                    MemoryBudgetLimits::default(),
                    now,
                )
            })
        };
        let first = scope.spawn(move || write(left));
        let second = scope.spawn(move || write(right));
        barrier.wait();
        let first = first
            .join()
            .map_err(|_panic| io::Error::other("first writer panicked"))??;
        let second = second
            .join()
            .map_err(|_panic| io::Error::other("second writer panicked"))??;
        Ok([first, second])
    })
}

#[test]
fn separate_connections_serialize_shared_writes_and_keep_unrelated_lanes_independent()
-> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let database = fixture.path().join("memory.db");
    let owner = AtlasStore::open_for_project(&database, &root)?;
    let project = owner.memory_store_state()?.project_instance;
    let zero = MemoryRevision::INITIAL;
    let limits = MemoryBudgetLimits::default();
    let operator = MemoryWriteAuthority::LocalOperator;
    let target = |agent, birth: MemoryRevision| serde_json::json!({"project_instance":project,"agent_instance":agent,"assignment":format!("{birth}-parallel-proof")});
    let admit = |agent| {
        let birth = owner.memory_store_state()?.sequence.next()?;
        Ok::<_, Box<dyn Error>>(
            serde_json::json!({"scope":"assignment","target":target(agent, birth),"expected_revision":zero,
        "change":{"action":"admit","terms":{"outcome":"Verify the shared checkout", "completion":"Report tested behavior"}}}),
        )
    };
    let admit_both = |agent, at| -> Result<MemoryRevision, Box<dyn Error>> {
        let request = decode_memory_request(&serde_json::to_vec(&admit(agent)?)?)?;
        match owner.apply_memory_update(request, &operator, limits, at)? {
            MemoryUpdateOutcome::Changed { revision, .. } => Ok(revision),
            _ => Err(io::Error::other("fixture admission failed").into()),
        }
    };
    let revision_a = admit_both("agent-a", 50)?;
    let revision_b = admit_both("agent-b", 51)?;
    let checkpoint = |agent, assignment_revision| {
        serde_json::json!({"scope":"checkpoint","target":target(agent, assignment_revision),
        "expected_revision":zero,"assignment_revision":assignment_revision,"change":{
            "action":"replace","checkpoint":{"progress":"Verified an affected contract","next_action":"Send evidence to the parent"}
        }})
    };
    let a = decode_memory_request(&serde_json::to_vec(&checkpoint("agent-a", revision_a))?)?;
    let b = decode_memory_request(&serde_json::to_vec(&checkpoint("agent-b", revision_b))?)?;
    let submitted = AtlasStore::open_read_only_for_project(&database, &root)?;
    let before = submitted.memory_store_state()?;
    let lane_results = race_memory_writes(&database, &root, a, b, 60)?;
    require(
        lane_results.iter().all(|result| {
            matches!(
                result,
                MemoryUpdateOutcome::Changed {
                    scope: MemoryWriteScope::Checkpoint { .. },
                    ..
                }
            )
        }),
        "independent lanes must both commit through separate writers",
    )?;
    require(
        submitted.memory_store_state()? == before,
        "held reader must retain coherent prior authored counters",
    )?;
    submitted.finish_index_read_snapshot()?;
    let current = submitted.memory_store_state()?;
    require(
        current.sequence == before.sequence.next()?.next()?
            && current.shared_revision == zero
            && current.usage.checkpoints == 2,
        "unrelated lane changes must advance only changed stamps and the shared sequence",
    )?;

    let results = race_memory_writes(
        &database,
        &root,
        proposed_goal(zero, "First proposal")?,
        proposed_goal(zero, "Second proposal")?,
        70,
    )?;
    let changed = results
        .iter()
        .filter(|result| matches!(result, MemoryUpdateOutcome::Changed { .. }))
        .count();
    let conflict = results
        .iter()
        .filter(|result| matches!(result, MemoryUpdateOutcome::Conflict { .. }))
        .count();
    require(
        changed == 1 && conflict == 1,
        "same-scope stale writers must observe exactly one commit and one conflict",
    )?;
    let after = owner.memory_store_state()?;
    require(
        after.sequence == current.sequence.next()?
            && after.shared_revision == after.sequence
            && after.usage.rows == current.usage.rows + 1,
        "same-scope race must change only one stable fact and stamp",
    )?;
    Ok(())
}

#[test]
fn terminal_assignment_and_checkpoint_race_leaves_no_live_progress() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let database = fixture.path().join("memory.db");
    let store = AtlasStore::open_for_project(&database, &root)?;
    let project = store.memory_store_state()?.project_instance;
    let limits = MemoryBudgetLimits::default();
    let operator = MemoryWriteAuthority::LocalOperator;
    let target = serde_json::json!({"project_instance":project,"agent_instance":"agent","assignment":"1-review"});
    let admit = serde_json::json!({
        "scope":"assignment","target":target,"expected_revision":"0",
        "change":{"action":"admit","terms":{"outcome":"Review code","completion":"Return evidence"}}
    });
    let admitted = store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&admit)?)?,
        &operator,
        limits,
        1,
    )?;
    let MemoryUpdateOutcome::Changed { revision, .. } = admitted else {
        return Err(io::Error::other("race fixture was not admitted").into());
    };
    let complete = decode_memory_request(&serde_json::to_vec(&serde_json::json!({
        "scope":"assignment","target":target,"expected_revision":revision,
        "change":{"action":"cancel"}
    }))?)?;
    let checkpoint = decode_memory_request(&serde_json::to_vec(&serde_json::json!({
        "scope":"checkpoint","target":target,"expected_revision":"0","assignment_revision":revision,
        "change":{"action":"replace","checkpoint":{"progress":"Reviewed code","next_action":"Return evidence"},
                  "handoff":{"summary":"Review complete"}}
    }))?)?;
    let [parent, child] = race_memory_writes(&database, &root, complete, checkpoint, 2)?;
    require(
        matches!(parent, MemoryUpdateOutcome::Changed { .. })
            && matches!(
                child,
                MemoryUpdateOutcome::Changed { .. } | MemoryUpdateOutcome::AssignmentUnavailable
            ),
        "cancellation and checkpoint race yielded an invalid conditional result",
    )?;
    let target = serde_json::from_value(target)?;
    let recovered = store.memory_agent_snapshot(&target, 2)?;
    require(
        recovered.assignment.is_some_and(|assignment| {
            assignment.status == projectatlas_core::memory::MemoryAssignmentStatus::Cancelled
        }) && recovered.checkpoint.is_none()
            && store.memory_handoff_projection(&target)?.is_none(),
        "cancelled assignment retained a live checkpoint or handoff",
    )
}

#[test]
fn terminal_assignment_history_reaches_steady_state_and_compaction_is_conditional()
-> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let store = AtlasStore::open_for_project(&fixture.path().join("memory.db"), &root)?;
    let root_id = store.memory_store_state()?.project_instance;
    let operator = MemoryWriteAuthority::LocalOperator;
    let limits = MemoryBudgetLimits {
        rows: 4,
        recovery_rows: 4,
        checkpoints: 2,
        ..MemoryBudgetLimits::default()
    };
    let active = serde_json::json!({"project_instance":root_id,"agent_instance":"parent-agent","assignment":"1-working"});
    let assignment = |target: &serde_json::Value,
                      expected: MemoryRevision,
                      action: &serde_json::Value| {
        serde_json::json!({"scope":"assignment","target":target,"expected_revision":expected,"change":action})
    };
    let terms = serde_json::json!({"action":"admit","terms":{"outcome":"Review the assigned code","completion":"Return verified work"}});
    let submit = |value: &serde_json::Value, time| -> Result<MemoryUpdateOutcome, Box<dyn Error>> {
        let request = decode_memory_request(&serde_json::to_vec(value)?)?;
        Ok(store.apply_memory_update(request, &operator, limits, time)?)
    };
    let expected = MemoryRevision::INITIAL;
    let active_result = submit(&assignment(&active, expected, &terms), 1)?;
    let MemoryUpdateOutcome::Changed {
        revision: active_revision,
        ..
    } = active_result
    else {
        return Err(io::Error::other("active assignment admission failed").into());
    };
    let checkpoint = |target, under| {
        serde_json::json!({"scope":"checkpoint","target":target,"expected_revision":"0","assignment_revision":under,
        "change":{"action":"replace","checkpoint":{"progress":"Verified current work","next_action":"Finish the assigned review"}}})
    };
    let progress = submit(&checkpoint(&active, active_revision), 2)?;
    require(
        matches!(progress, MemoryUpdateOutcome::Changed { .. }),
        "active checkpoint must be stored",
    )?;
    let mut previous = None;
    let mut last_target = None;
    for number in 0..10_u64 {
        let birth = store.memory_store_state()?.sequence.next()?;
        let target = serde_json::json!({"project_instance":root_id,"agent_instance":format!("worker-{number}"),"assignment":format!("{birth}-finished-work")});
        let outcome = submit(&assignment(&target, expected, &terms), 10 + number * 2)?;
        let MemoryUpdateOutcome::Changed { revision, .. } = outcome else {
            return Err(io::Error::other(
                "terminal packets did not release capacity for a new lane",
            )
            .into());
        };
        if number == 0 {
            previous = Some((target.clone(), revision));
        }
        last_target = Some(target.clone());
        let end = submit(
            &assignment(&target, revision, &serde_json::json!({"action":"complete"})),
            11 + number * 2,
        )?;
        require(
            matches!(end, MemoryUpdateOutcome::Changed { .. }),
            "short-lived lane should complete",
        )?;
        require(
            store.validate_memory_storage(limits)?.pressure.usage.rows <= limits.rows,
            "completed workers exceeded retained row limits",
        )?;
    }
    let (old_target, old_revision) =
        previous.ok_or_else(|| io::Error::other("historical worker missing"))?;
    let old = submit(&checkpoint(&old_target, old_revision), 40)?;
    require(
        old == MemoryUpdateOutcome::AssignmentUnavailable,
        "reclaimed lifecycle cannot accept an old checkpoint",
    )?;
    require(
        matches!(
            submit(&assignment(&old_target, expected, &terms), 40)?,
            MemoryUpdateOutcome::StaleAdmission { .. }
        ),
        "pressure reclamation must not permit reuse of the lifecycle selector",
    )?;

    let now = 8 * 24 * 60 * 60;
    let preview = store.preview_memory_cleanup(limits, now)?;
    require(
        !preview.applied && preview.after.rows == 2 && preview.after.checkpoints == 1,
        "preview must preserve the active assignment and checkpoint",
    )?;
    require(
        store.memory_store_state()?.usage == preview.before,
        "preview mutated retained rows",
    )?;
    let update = store.apply_memory_update(
        proposed_goal(expected, "Keep project orientation")?,
        &operator,
        limits,
        41,
    )?;
    require(
        matches!(update, MemoryUpdateOutcome::Changed { .. }),
        "interleaved author must advance sequence",
    )?;
    let token = preview
        .preview_token
        .as_deref()
        .ok_or_else(|| io::Error::other("cleanup preview token missing"))?;
    let stale = store.apply_memory_cleanup(limits, now, token);
    require(
        matches!(stale, Err(crate::DbError::MemoryCleanupStale { .. })),
        "a stale cleanup preview must refuse",
    )?;
    let next = store.preview_memory_cleanup(limits, now)?;
    let token = next
        .preview_token
        .as_deref()
        .ok_or_else(|| io::Error::other("cleanup preview token missing"))?;
    let committed = store.apply_memory_cleanup(limits, now, token)?;
    require(
        committed.applied
            && committed.after == next.after
            && committed.sequence == next.observed_sequence.next()?,
        "applied cleanup must match the admitted preview and advance once",
    )?;
    require(
        committed.after.rows == 3 && committed.after.checkpoints == 1,
        "cleanup should leave only the active lane and project goal",
    )?;
    require(
        store.validate_memory_storage(limits)?.pressure.usage == committed.after,
        "storage accounting did not reconcile after cleanup",
    )?;
    let last_target =
        last_target.ok_or_else(|| io::Error::other("last historical worker missing"))?;
    require(
        matches!(
            submit(&assignment(&last_target, expected, &terms), now + 1)?,
            MemoryUpdateOutcome::StaleAdmission { .. }
        ),
        "age reclamation must not permit reuse of the lifecycle selector",
    )?;
    Ok(())
}

#[test]
fn applying_cleanup_uses_preview_time_and_refuses_changed_policy() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path().join("worktree");
    fs::create_dir(&root)?;
    let database = fixture.path().join("memory.db");
    let writer = AtlasStore::open_for_project(&database, &root)?;
    let project = writer.memory_store_state()?.project_instance;
    let limits = MemoryBudgetLimits::default();
    let operator = MemoryWriteAuthority::LocalOperator;
    let target = serde_json::json!({"project_instance":project,"agent_instance":"agent","assignment":"1-expiring"});
    let update = |expected, change| -> Result<_, Box<dyn Error>> {
        let body = serde_json::json!({
            "scope": "assignment", "target": target, "expected_revision": expected, "change": change
        });
        Ok(decode_memory_request(&serde_json::to_vec(&body)?)?)
    };
    let admitted = update(
        MemoryRevision::INITIAL,
        serde_json::json!({"action":"admit","terms":{"outcome":"Inspect code","completion":"Report findings"}}),
    )?;
    let admitted = writer.apply_memory_update(admitted, &operator, limits, 1)?;
    let MemoryUpdateOutcome::Changed { revision, .. } = admitted else {
        return Err(io::Error::other("test assignment was not admitted").into());
    };
    let complete = update(revision, serde_json::json!({"action":"complete"}))?;
    writer.apply_memory_update(complete, &operator, limits, 2)?;
    let reader = AtlasStore::open_read_only_for_project(&database, &root)?;
    let deadline = 2 + 7 * 24 * 60 * 60;
    let preview = reader.preview_memory_cleanup(limits, deadline - 1)?;
    let token = preview
        .preview_token
        .as_deref()
        .ok_or_else(|| io::Error::other("cleanup preview token missing"))?;
    let other_limits = MemoryBudgetLimits {
        rows: limits.rows - 1,
        ..limits
    };
    require(
        matches!(
            writer.apply_memory_cleanup(other_limits, deadline, token),
            Err(crate::DbError::MemoryCleanupStale { .. })
        ),
        "changed limits must invalidate a preview without a sequence change",
    )?;
    let applied = writer.apply_memory_cleanup(limits, deadline, token)?;
    require(
        !applied.applied
            && applied.evaluated_at == preview.evaluated_at
            && applied.after.rows == 1
            && applied.sequence == preview.observed_sequence,
        "expiry crossing must not delete an unpreviewed row",
    )?;
    require(
        matches!(
            writer.apply_memory_cleanup(limits, deadline + 301, token),
            Err(crate::DbError::MemoryCleanupStale { .. })
        ),
        "expired preview must refuse a later application",
    )?;
    let fresh = reader.preview_memory_cleanup(limits, deadline)?;
    require(
        fresh.after.rows == 0,
        "fresh preview must include expired history",
    )?;
    Ok(())
}
