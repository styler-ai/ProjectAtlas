//! Real transaction, publication, restart, and current/history lookup tests.

use super::{CURRENT, HISTORY, ReviewPublication, SUBJECTS};
use crate::{AtlasStore, DbError};
use projectatlas_core::architecture::ReviewRequest;
use projectatlas_core::memory::MemoryRevision;
use std::{error::Error, io};

#[test]
fn compact_publications_preserves_replay_receipts_and_the_latest_stamp()
-> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = root.join("history.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    let project = store.captured_project_binding()?.project_instance_id;
    let mut index = store.begin_index_publication("app")?;
    index.replace_repository_graph(project, &[], &[], &[], &[])?;
    index.complete()?;
    let (mut input, first) = proposal(&store)?;
    let one = store.commit_review(input, &first, None, 1)?;
    let old = store.compact_review_origins(100_000, Some(1), None, None)?;
    let later = ReviewRequest {
        request_id: "later".to_owned().try_into()?,
        expected_revision: one,
        ..first.clone()
    };
    input.reviews = one;
    let two = store.commit_review(input, &later, None, 100_000)?;
    if !matches!(
        store.compact_review_origins(100_000, Some(1), None, old.preview_token.as_deref()),
        Err(DbError::ReviewConflict)
    ) {
        return Err(io::Error::other("stale preview accepted").into());
    }
    let plan = store.compact_review_origins(100_000, Some(1), None, None)?;
    let token = plan
        .preview_token
        .as_deref()
        .ok_or("missing preview token")?;
    let apply = || store.compact_review_origins(100_000, Some(1), None, Some(token));
    if plan.through != one
        || plan.bytes == 0
        || plan.more
        || store
            .compact_review_origins(1, None, Some(0), None)?
            .through
            != one
        || !matches!(
            store.compact_review_origins(100_000, None, Some(0), Some(token)),
            Err(DbError::ReviewConflict)
        )
    {
        return Err(io::Error::other("wrong retention preview").into());
    }
    store.connection.execute_batch(
        "CREATE TEMP TRIGGER fail_floor BEFORE INSERT ON metadata
        WHEN NEW.key='architecture_origin_through' BEGIN SELECT RAISE(ABORT,'floor'); END;",
    )?;
    if !matches!(apply(), Err(DbError::Sqlite(_)))
        || store.compacted_review_origin()? != MemoryRevision::INITIAL
        || store
            .review_changes(one, 1)?
            .first()
            .is_none_or(|row| row.origin.is_none())
    {
        return Err(io::Error::other("partial compaction").into());
    }
    store.connection.execute_batch("DROP TRIGGER fail_floor")?;
    apply()?;
    drop(store);
    let reopened = AtlasStore::open_current_for_memory(&db, root)?;
    if reopened.compacted_review_origin()? != one
        || reopened.review_revision()? != two
        || reopened.commit_review(input, &first, None, 100_001)? != one
        || !reopened
            .review_changes(one, 1)?
            .first()
            .is_some_and(|row| row.origin.is_none() && row.request == first)
        || !reopened
            .current_review(&first.subject)?
            .first()
            .is_some_and(|row| row.origin.is_some() && row.revision == two)
        || reopened.historical_proposals(one, None, 1)?.len() != 1
    {
        return Err(io::Error::other("lost history or receipt").into());
    }
    Ok(())
}

/// Submit a bounded review subject for storage and hydration tests.
pub(crate) fn proposal(
    store: &AtlasStore,
) -> Result<(ReviewPublication, ReviewRequest), Box<dyn Error>> {
    let publication = ReviewPublication {
        generation: store
            .repository_graph_generation()?
            .ok_or(io::Error::other("missing graph"))?,
        purposes: store.authored_purpose_revision()?,
        reviews: store.review_revision()?,
    };
    let request = serde_json::from_value(serde_json::json!({
        "project_instance": store.project_instance_id()?,
        "request_id": "first", "subject": "orders",
        "expected_revision": "0", "evidence_revision": "orders-hash",
        "change": {"action":"propose","scope":{
            "title":"Orders", "boundary":{"kind":"component"},
            "evidence":[{"path":"orders.rs","role":"implementation"}]
        }}
    }))?;
    Ok((publication, request))
}

#[test]
fn review_retries_and_rollback_preserve_the_current_version() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let db = root.join("atlas.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    let project = store.captured_project_binding()?.project_instance_id;
    let mut index = store.begin_index_publication("orders")?;
    index.replace_repository_graph(project, &[], &[], &[], &[])?;
    index.complete()?;
    let (mut input, first) = proposal(&store)?;
    let memory = store.memory_store_state()?;
    let pending = store.begin_source_mutation()?;
    store.commit_review(input, &first, None, 99)?;
    if store.memory_store_state()? != memory || !store.has_active_transaction() {
        return Err(io::Error::other("assignment read displaced review transaction").into());
    }
    pending.rollback()?;
    if !store.current_review(&first.subject)?.is_empty()
        || !store.review_proposals(None, 1)?.is_empty()
    {
        return Err(io::Error::other("assignment read committed a pending review").into());
    }
    let one = store.commit_review(input, &first, None, 100)?;
    let later = ReviewRequest {
        expected_revision: one,
        request_id: "second".to_owned().try_into()?,
        evidence_revision: "updated".to_owned().try_into()?,
        ..first.clone()
    };
    let other = AtlasStore::open_current_for_memory(&db, root)?;
    if !matches!(
        other.commit_review(input, &later, None, 101),
        Err(DbError::ReviewConflict)
    ) {
        return Err(io::Error::other("stale model overwrote concurrent change").into());
    }
    input.reviews = one;
    store.connection.execute_batch(
        "CREATE TEMP TRIGGER fail_append BEFORE INSERT ON architecture_reviews
         BEGIN SELECT RAISE(ABORT, 'refuse append'); END;",
    )?;
    if !matches!(
        store.commit_review(input, &later, None, 102),
        Err(DbError::Sqlite(_))
    ) || other
        .current_review(&first.subject)?
        .first()
        .map(|event| &event.request)
        != Some(&first)
        || store.review_revision()? != one
    {
        return Err(io::Error::other("failed append displaced the previous scope").into());
    }
    store.connection.execute_batch("DROP TRIGGER fail_append")?;
    let two = store.commit_review(input, &later, None, 103)?;
    drop(store);
    drop(other);
    let reopened = AtlasStore::open_current_for_memory(&db, root)?;
    let changed = ReviewRequest {
        request_id: first.request_id.clone(),
        ..later.clone()
    };
    let current = reopened.review_proposals(None, 2)?;
    if reopened.commit_review(input, &first, None, 104)? != one
        || !matches!(
            reopened.commit_review(input, &changed, None, 104),
            Err(DbError::ReviewRequestReused)
        )
        || reopened.review_revision()? != two
        || reopened.review_history(&first.subject, None)?.len() != 2
        || reopened.review_history(&first.subject, Some(two))?.len() != 1
        || reopened.review_changes(two, 1)? != current
        || reopened.review_changes(one, 2)? != reopened.review_history(&first.subject, Some(two))?
        || reopened.historical_proposals(two, None, 2)? != current
        || !reopened.historical_proposals(two, Some(two), 2)?.is_empty()
        || reopened.historical_proposals(one, None, 2)?
            != reopened.review_at(&first.subject, one)?
        || !reopened
            .review_at(&first.subject, MemoryRevision::INITIAL)?
            .is_empty()
        || reopened
            .review_at(&first.subject, one)?
            .first()
            .map(|event| &event.request)
            != Some(&first)
        || reopened.review_at(&first.subject, two)? != current
        || !current
            .first()
            .and_then(|event| event.origin.as_ref())
            .is_some_and(|stamp| {
                stamp.generation == input.generation && stamp.purposes == input.purposes
            })
        || reopened.review_subjects(None, 1)? != [first.subject.clone()]
        || current.first().map(|event| &event.request) != Some(&later)
        || current.len() != 1
        || !reopened
            .review_proposals(Some(&first.subject), 2)?
            .is_empty()
        || !reopened
            .review_subjects(Some(&first.subject), 1)?
            .is_empty()
        || reopened
            .current_review(&first.subject)?
            .first()
            .map(|event| &event.request)
            != Some(&later)
        || reopened.memory_store_state()?.sequence != MemoryRevision::INITIAL
    {
        return Err(
            io::Error::other("retry or restart lost review identity or advanced memory").into(),
        );
    }
    for (sql, index) in [
        (CURRENT, "idx_architecture_current"),
        (HISTORY, "idx_architecture_history"),
        (super::AT_REVISION, "idx_architecture_versions"),
        (super::MODEL_AT, "idx_architecture_versions"),
        (super::MODEL_AT, "INTEGER PRIMARY KEY"),
        (super::DEPENDENTS, "idx_architecture_input"),
        (SUBJECTS, "idx_architecture_current"),
        (super::PROPOSALS, "idx_architecture_current"),
        (super::impact::SUBJECTS, "idx_architecture_input"),
        (super::impact::ENDPOINTS, "idx_graph_entities_path"),
        (super::impact::ENDPOINTS, "idx_graph_relations_source_kind"),
        (super::impact::ENDPOINTS, "idx_graph_relations_target_kind"),
    ] {
        let mut plan = reopened
            .connection
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
        let steps = plan
            .query_map(
                rusqlite::params_from_iter(std::iter::repeat_n(1, plan.parameter_count())),
                |row| row.get::<_, String>(3),
            )?
            .collect::<Result<Vec<_>, _>>()?;
        if !steps.iter().any(|entry| entry.contains(index))
            || steps.iter().any(|entry| entry.contains("TEMP B-TREE"))
        {
            return Err(io::Error::other(format!("unexpected review plan {steps:?}")).into());
        }
    }
    Ok(())
}

#[test]
fn retirement_is_atomic_and_keeps_history_and_receipts() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let db = root.join("atlas.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    let project = store.captured_project_binding()?.project_instance_id;
    let mut index = store.begin_index_publication("orders")?;
    index.replace_repository_graph(project, &[], &[], &[], &[])?;
    index.complete()?;
    let (mut input, first) = proposal(&store)?;
    let one = store.commit_review(input, &first, None, 100)?;
    input.reviews = one;
    let retire = ReviewRequest {
        expected_revision: one,
        request_id: "remove".to_owned().try_into()?,
        change: serde_json::from_value(
            serde_json::json!({"action":"retire","reason":"Removed service"}),
        )?,
        ..first.clone()
    };
    let pending = store.begin_source_mutation()?;
    store.commit_review(input, &retire, None, 101)?;
    pending.rollback()?;
    if !store.has_review_connections("orders.rs")?
        || store.current_review(&first.subject)?.len() != 1
    {
        return Err(io::Error::other("rollback lost proposals or inverse references").into());
    }
    let two = store.commit_review(input, &retire, None, 102)?;
    drop(store);
    let reopened = AtlasStore::open_current_for_memory(&db, root)?;
    input.reviews = two;
    let replacement = ReviewRequest {
        expected_revision: two,
        request_id: "reuse".to_owned().try_into()?,
        ..first.clone()
    };
    if reopened.commit_review(input, &retire, None, 103)? != two
        || reopened.commit_review(input, &first, None, 104)? != one
        || !matches!(
            reopened.commit_review(input, &replacement, None, 105),
            Err(DbError::ReviewConflict)
        )
        || reopened.review_history(&first.subject, None)?.len() != 2
        || !reopened.current_review(&first.subject)?.is_empty()
        || reopened
            .review_at(&first.subject, one)?
            .first()
            .map(|event| &event.request)
            != Some(&first)
        || reopened
            .review_at(&first.subject, two)?
            .first()
            .map(|event| &event.request)
            != Some(&retire)
        || !reopened.review_subjects(None, 1)?.is_empty()
        || !reopened.historical_proposals(two, None, 2)?.is_empty()
        || reopened.historical_proposals(one, None, 2)?
            != reopened.review_at(&first.subject, one)?
        || !reopened.review_proposals(None, 1)?.is_empty()
        || reopened.has_review_connections("orders.rs")?
        || reopened.review_revision()? != two
    {
        return Err(io::Error::other("retired subject returned to the live model").into());
    }
    let live = ReviewRequest {
        subject: "kept".to_owned().try_into()?,
        request_id: "keep".to_owned().try_into()?,
        ..first.clone()
    };
    input.reviews = reopened.commit_review(input, &live, None, 106)?;
    for i in 0..24 {
        let subject: projectatlas_core::memory::MemoryKey = format!("removed-{i}").try_into()?;
        let add = ReviewRequest {
            subject: subject.clone(),
            request_id: format!("add-{i}").try_into()?,
            ..first.clone()
        };
        input.reviews = reopened.commit_review(input, &add, None, 107)?;
        let remove = ReviewRequest {
            subject,
            expected_revision: input.reviews,
            request_id: format!("retire-{i}").try_into()?,
            ..retire.clone()
        };
        input.reviews = reopened.commit_review(input, &remove, None, 108)?;
    }
    let retained = reopened.historical_proposals(input.reviews, None, 2)?;
    if retained.len() != 1 || retained.first().map(|event| &event.request) != Some(&live) {
        return Err(io::Error::other("retired subjects consumed the historical page").into());
    }
    Ok(())
}

/// Publish an actual dependency so removing it exercises the old adjacency index.
fn publish_edge(
    store: &mut AtlasStore,
    step: u64,
    target: &str,
    source_edit: bool,
) -> Result<(), Box<dyn Error>> {
    use projectatlas_core::{
        IndexGeneration,
        graph::{
            Completeness, ConfidenceClass, EntitySelector, GraphEntity, GraphRelationKind,
            LogicalRelation, RelationResolution, RepositoryFilePath,
        },
        symbols::RelationKind,
    };
    let project = store.captured_project_binding()?.project_instance_id;
    let generation = IndexGeneration::new(step);
    let file = |path: &str| {
        GraphEntity::new(
            project,
            EntitySelector::File {
                path: RepositoryFilePath::new(std::path::Path::new(path))?,
            },
            generation,
        )
    };
    let files = [file("orders.rs")?, file(target)?];
    let edge = LogicalRelation::new(
        &files[0],
        GraphRelationKind::Legacy(RelationKind::Imports),
        RelationResolution::resolved(&files[1])?,
        ConfidenceClass::Exact,
        Completeness::Complete,
        generation,
    )?;
    let mut index = store.begin_index_publication("shop")?;
    if source_edit {
        let bulk = (0..535)
            .map(|i| format!("batch/{i:03}.rs"))
            .collect::<Vec<_>>();
        index.stage_review_impact(bulk.iter().map(String::as_str).chain(["orders.rs"]), None)?;
    }
    index.upsert_scan_node_batch(&[
        crate::tests::test_file_node("orders.rs", if source_edit { target } else { "legacy.rs" }),
        crate::tests::test_file_node("handler.rs", "handler"),
        crate::tests::test_file_node("legacy.rs", "handler"),
    ])?;
    index.replace_repository_graph(project, &files, &[edge], &[], &[])?;
    index.complete()?;
    Ok(())
}

#[test]
fn cancelled_review_publication_retains_previous_graph_and_retries() -> Result<(), Box<dyn Error>> {
    use projectatlas_core::{
        IndexCancellation, IndexWorkControl, IndexWorkFailure, IndexWorkStage,
    };
    let temp = tempfile::tempdir()?;
    let mut store = AtlasStore::open_for_project(&temp.path().join("shop.db"), temp.path())?;
    publish_edge(&mut store, 1, "legacy.rs", true)?;
    let (observed, first) = proposal(&store)?;
    store.commit_review(observed, &first, None, 100)?;
    for during_staging in [true, false] {
        let control = IndexWorkControl::new(IndexCancellation::new(), None);
        let mut write = store.begin_index_publication("shop")?;
        let paths = ["orders.rs", "unmapped.rs"].into_iter().inspect(|path| {
            if during_staging && *path == "unmapped.rs" {
                control.cancel();
            }
        });
        let result = write
            .stage_review_impact(paths, Some(&control))
            .and_then(|()| {
                control.cancel();
                write.complete_controlled(Some(&control))
            });
        if !matches!(
            result,
            Err(DbError::IndexWork(IndexWorkFailure::Cancelled {
                stage: IndexWorkStage::Publication
            }))
        ) || store.repository_graph_generation()? != Some(observed.generation)
            || store.review_impact(Some(&first.subject))?.is_some()
            || !store.unassigned_review_paths(None, 1)?.is_empty()
        {
            return Err(io::Error::other("cancelled review leaked a publication").into());
        }
    }
    publish_edge(&mut store, 2, "handler.rs", true)?;
    if store
        .unassigned_review_paths(Some("legacy.rs"), 1)?
        .is_empty()
    {
        return Ok(());
    }
    Err(io::Error::other("stale staged path after retry").into())
}

#[cfg(feature = "sqlite-progress-test-observer")]
#[test]
fn active_impact_query_interruption_rolls_back_both_traversals() -> Result<(), Box<dyn Error>> {
    use crate::sqlite_progress_test_observer::{
        SqliteReadProgressProbe, observe_sqlite_read_progress,
    };
    use projectatlas_core::{
        IndexCancellation, IndexWorkControl, IndexWorkFailure, IndexWorkStage,
    };
    let temp = tempfile::tempdir()?;
    let mut store = AtlasStore::open_for_project(&temp.path().join("shop.db"), temp.path())?;
    publish_edge(&mut store, 1, "legacy.rs", true)?;
    let (observed, first) = proposal(&store)?;
    store.commit_review(observed, &first, None, 100)?;
    let bulk = (0..535)
        .map(|i| format!("unmapped/{i}.rs"))
        .collect::<Vec<_>>();
    for during_stage in [true, false] {
        let cancellation = IndexCancellation::new();
        let control = IndexWorkControl::new(cancellation.clone(), None);
        let mut write = store.begin_index_publication("shop")?;
        let paths = || bulk.iter().map(String::as_str).chain(["orders.rs"]);
        if !during_stage {
            write.stage_review_impact(paths(), Some(&control))?;
        }
        let (result, observed_sql) = observe_sqlite_read_progress(
            SqliteReadProgressProbe::CancelPublication(cancellation),
            move || {
                if during_stage {
                    write.stage_review_impact(paths(), Some(&control))
                } else {
                    write.complete_controlled(Some(&control))
                }
            },
        );
        if observed_sql.callbacks != 1
            || !matches!(
                result,
                Err(DbError::IndexWork(IndexWorkFailure::Cancelled {
                    stage: IndexWorkStage::Publication
                }))
            )
            || store.repository_graph_generation()? != Some(observed.generation)
            || store.review_impact(Some(&first.subject))?.is_some()
            || !store.unassigned_review_paths(None, 1)?.is_empty()
        {
            return Err(io::Error::other(format!("in-flight cancellation failed (stage {during_stage}, callbacks {}, result {result:?})",observed_sql.callbacks)).into());
        }
    }
    publish_edge(&mut store, 2, "handler.rs", true)?;
    if store.review_impact(Some(&first.subject))?.is_none() {
        return Err(io::Error::other("retry failed after interruption").into());
    }
    Ok(())
}

#[test]
fn review_impact_commits_with_both_ends_of_a_replaced_connection() -> Result<(), Box<dyn Error>> {
    use super::ImpactReason;
    let temp = tempfile::tempdir()?;
    let db = temp.path().join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, temp.path())?;
    publish_edge(&mut store, 1, "legacy.rs", true)?;
    let (observed, first) = proposal(&store)?;
    store.commit_review(observed, &first, None, 100)?;
    store.connection.execute_batch(
        "CREATE TEMP TRIGGER fail_hint BEFORE INSERT ON architecture_impact
         BEGIN SELECT RAISE(ABORT, 'refuse impact'); END;",
    )?;
    if publish_edge(&mut store, 2, "handler.rs", true).is_ok()
        || store.repository_graph_generation()? != Some(observed.generation)
        || store.review_impact(Some(&first.subject))?.is_some()
        || !store.unassigned_review_paths(None, 2)?.is_empty()
    {
        return Err(io::Error::other("failed hint advanced graph or pending work").into());
    }
    store.connection.execute_batch("DROP TRIGGER fail_hint")?;
    publish_edge(&mut store, 2, "handler.rs", true)?;
    drop(store);
    let mut store = AtlasStore::open_current_for_memory(&db, temp.path())?;
    let old_new = store.unassigned_review_paths(Some("batch/534.rs"), 3)?;
    if !matches!(&old_new[..],[handler,legacy] if handler.path=="handler.rs" && legacy.path=="legacy.rs"
        && handler.impact==legacy.impact && handler.impact.reason==ImpactReason::Connection)
        || !store
            .review_impact(Some(&first.subject))?
            .is_some_and(|impact| {
                impact.generation.get() == 2 && impact.reason == ImpactReason::Source
            })
        || store.unassigned_review_paths(Some("handler.rs"), 1)?.len() != 1
    {
        return Err(
            io::Error::other(format!("incomplete impact after restart {old_new:?}")).into(),
        );
    }
    publish_edge(&mut store, 3, "handler.rs", false)?;
    let bulk = (0..535)
        .map(|i| format!("batch/{i:03}.rs"))
        .collect::<Vec<_>>();
    let mut paths = Vec::<String>::new();
    loop {
        let changes = store.unassigned_review_paths(paths.last().map(String::as_str), 24)?;
        if changes.is_empty() {
            break;
        }
        paths.extend(changes.into_iter().map(|change| change.path));
    }
    if !paths.starts_with(&bulk) || paths.len() != bulk.len() + 2 {
        return Err(io::Error::other("bulk edit lost unassigned paths after restart").into());
    }
    if !store
        .review_impact(Some(&first.subject))?
        .is_some_and(|impact| impact.generation.get() == 2 && impact.reason == ImpactReason::Source)
    {
        return Err(io::Error::other("a no-change graph rebuild modified impact").into());
    }
    Ok(())
}

#[test]
fn review_graph_rebuild_observes_new_connections_without_file_changes() -> Result<(), Box<dyn Error>>
{
    let temp = tempfile::tempdir()?;
    let mut store = AtlasStore::open_for_project(&temp.path().join("shop.db"), temp.path())?;
    publish_edge(&mut store, 1, "legacy.rs", true)?;
    let (observed, first) = proposal(&store)?;
    store.commit_review(observed, &first, None, 100)?;
    publish_edge(&mut store, 2, "legacy.rs", false)?;
    if store.review_impact(Some(&first.subject))?.is_some() {
        return Err(io::Error::other("unchanged reconstruction expired review").into());
    }
    publish_edge(&mut store, 3, "handler.rs", false)?;
    let paths = store.unassigned_review_paths(None, 3)?;
    if !matches!(&paths[..],[new,old] if new.path=="handler.rs"&&old.path=="legacy.rs") {
        return Err(io::Error::other("graph-only change lost an unrepresented endpoint").into());
    }
    if !store
        .review_impact(Some(&first.subject))?
        .is_some_and(|impact| {
            impact.generation.get() == 3 && impact.reason == super::ImpactReason::Connection
        })
    {
        return Err(io::Error::other("parser-only edge change lost").into());
    }
    Ok(())
}

pub(crate) fn approval(
    first: &ReviewRequest,
    revision: MemoryRevision,
    recipient: projectatlas_core::architecture::Reviewer,
) -> Result<super::steering::Approval, Box<dyn Error>> {
    Ok(super::steering::Approval {
        apply_id: "fix-one".to_owned().try_into()?,
        recipient,
        subject: first.subject.clone(),
        revision,
        evidence_revision: first.evidence_revision.clone(),
        digest: blake3::hash(b"authorized message")
            .to_hex()
            .to_string()
            .try_into()?,
    })
}

/// A live assignment authorizes delivery, never a second execution.
#[test]
fn steering_reservation_is_durable_and_start_is_exclusive() -> Result<(), Box<dyn Error>> {
    use super::steering::{Approval, Progress};
    use crate::MemoryWriteAuthority;
    use projectatlas_core::architecture::Reviewer;
    use projectatlas_core::memory::{
        MemoryBudgetLimits, MemoryUpdateOutcome, decode_memory_request,
    };
    use serde_json::json;
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let db = root.join("delivery.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    let project = store.captured_project_binding()?.project_instance_id;
    let mut index = store.begin_index_publication("reader")?;
    index.replace_repository_graph(project, &[], &[], &[], &[])?;
    index.complete()?;
    let (input, first) = proposal(&store)?;
    let revision = store.commit_review(input, &first, None, 1)?;
    let target =
        json!({"project_instance":project,"agent_instance":"reviewer","assignment":"1-orders"});
    let assign = |db: &AtlasStore,
                  expected: MemoryRevision,
                  action: &str|
     -> Result<Reviewer, Box<dyn Error>> {
        let update = json!({"scope":"assignment","target":target,"expected_revision":expected,
          "change":{"action":action,"terms":{"outcome":action,"completion":"Verify the result"}}});
        let MemoryUpdateOutcome::Changed { revision, .. } = db.apply_memory_update(
            decode_memory_request(&serde_json::to_vec(&update)?)?,
            &MemoryWriteAuthority::LocalOperator,
            MemoryBudgetLimits::default(),
            2,
        )?
        else {
            return Err(io::Error::other("assignment unchanged").into());
        };
        Ok(Reviewer {
            target: serde_json::from_value(target.clone())?,
            assignment_revision: revision,
        })
    };
    let approval = approval(
        &first,
        revision,
        assign(&store, MemoryRevision::INITIAL, "admit")?,
    )?;
    let record = |s: &AtlasStore, progress| s.record_steering(&approval, progress, 10);
    let id = &approval.apply_id;
    let withdrawn = Approval {
        apply_id: "withdrawn".to_owned().try_into()?,
        ..approval.clone()
    };
    let wrong = Approval {
        evidence_revision: "outdated".to_owned().try_into()?,
        ..withdrawn.clone()
    };
    if !matches!(
        store.record_steering(&wrong, Progress::Approved, 10),
        Err(DbError::ReviewConflict)
    ) {
        return Err(io::Error::other("stale evidence permitted").into());
    }
    let competing = Approval {
        apply_id: "alternate".to_owned().try_into()?,
        ..withdrawn.clone()
    };
    let race = |a: &Approval, b: &Approval, stage: Progress| -> Result<Approval, Box<dyn Error>> {
        let start = std::sync::Barrier::new(2);
        let write = |request: &Approval| {
            let opened = AtlasStore::open_current_for_memory(&db, root);
            start.wait();
            opened.and_then(|s| s.record_steering(request, stage.clone(), 10))
        };
        let (left, right) = std::thread::scope(|scope| {
            let other = scope.spawn(|| write(a));
            let right = write(b);
            (other.join(), right)
        });
        let left = left.map_err(|_panic| io::Error::other("writer panicked"))?;
        let mut winner = None;
        for result in [left, right] {
            match result {
                Ok(saved) if saved.changed && winner.is_none() => {
                    winner = Some(saved.receipt.approval);
                }
                Ok(saved) if !saved.changed && a == b => {}
                Err(DbError::ReviewConflict) if a != b => {}
                Err(DbError::Sqlite(error))
                    if matches!(
                        error.sqlite_error_code(),
                        Some(
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        )
                    ) => {}
                _ => return Err(io::Error::other("unexpected competing writer outcome").into()),
            }
        }
        winner.ok_or_else(|| io::Error::other("no winner").into())
    };
    let withdrawn = race(&withdrawn, &competing, Progress::Approved)?;
    if store
        .connection
        .query_row("SELECT count(*) FROM architecture_steering", [], |row| {
            row.get::<_, i64>(0)
        })?
        != 1
    {
        return Err(io::Error::other("two concurrent reservations").into());
    }
    store.record_steering(&withdrawn, Progress::Canceled, 10)?;
    if store
        .record_steering(&withdrawn, Progress::Claimed, 10)
        .is_ok()
    {
        return Err(io::Error::other("canceled delivery continued").into());
    }
    let pending = store.begin_source_mutation()?;
    record(&store, Progress::Approved)?;
    pending.rollback()?;
    if store.steering_receipt(id)?.is_some()
        || race(&approval, &approval, Progress::Approved)? != approval
    {
        return Err(io::Error::other("rolled back approval blocked the request").into());
    }
    drop(store);
    let store = AtlasStore::open_current_for_memory(&db, root)?;
    let other = AtlasStore::open_current_for_memory(&db, root)?;
    let changed = Approval {
        digest: "0".repeat(64).try_into()?,
        ..approval.clone()
    };
    let competitor = Approval {
        apply_id: "fix-two".to_owned().try_into()?,
        ..changed.clone()
    };
    if record(&store, Progress::Approved)?.changed
        || !matches!(
            store.record_steering(&changed, Progress::Approved, 10),
            Err(DbError::ReviewRequestReused)
        )
        || !matches!(
            store.record_steering(&competitor, Progress::Approved, 10),
            Err(DbError::ReviewConflict)
        )
        || !matches!(
            record(&store, Progress::Started),
            Err(DbError::ReviewConflict)
        )
        || store.review_revision()? != revision
    {
        return Err(io::Error::other("approval crossed a delivery or review boundary").into());
    }
    record(&store, Progress::Claimed)?;
    record(&store, Progress::Delivered)?;
    record(&store, Progress::Acknowledged)?;
    store.connection.execute_batch(
        "CREATE TEMP TRIGGER fail_start BEFORE UPDATE ON architecture_steering
        BEGIN SELECT RAISE(ABORT,'start refused'); END;",
    )?;
    if !matches!(record(&store, Progress::Started), Err(DbError::Sqlite(_)))
        || race(&approval, &approval, Progress::Started)? != approval
        || record(&store, Progress::Started)?.changed
    {
        return Err(io::Error::other("execution was skipped or repeated").into());
    }
    store.connection.execute_batch("DROP TRIGGER fail_start")?;
    let report = Progress::Reported {
        generation: input.generation,
        evidence_revision: first.evidence_revision.clone(),
        revision,
    };
    let stale = Progress::Reported {
        generation: projectatlas_core::IndexGeneration::ZERO,
        evidence_revision: first.evidence_revision,
        revision,
    };
    if !matches!(record(&other, stale), Err(DbError::ReviewConflict)) {
        return Err(io::Error::other("stale publication accepted as completion").into());
    }
    let reported = record(&store, report)?;
    if !matches!(
        record(&other, Progress::Canceled),
        Err(DbError::ReviewConflict)
    ) || !matches!(
        record(&other, Progress::Verified { revision }),
        Err(DbError::ReviewConflict)
    ) || store.latest_steering(&approval.subject)?.as_ref() != Some(&reported.receipt)
        || store.steering_receipt(id)?.as_ref() != Some(&reported.receipt)
    {
        return Err(io::Error::other("completion invented a verified result").into());
    }
    let bytes: Vec<u8> = store.connection.query_row(
        "SELECT payload FROM architecture_steering WHERE apply_id=?1",
        [id.as_str()],
        |r| r.get(0),
    )?;
    if String::from_utf8_lossy(&bytes).contains("authorized message") {
        return Err(io::Error::other("private message in delivery record").into());
    }
    assign(&store, approval.recipient.assignment_revision, "revise")?;
    if record(&other, Progress::Started).is_ok() {
        return Err(io::Error::other("obsolete assignment accepted").into());
    }
    store.connection.execute(
        "UPDATE architecture_steering SET payload=x'00' WHERE apply_id=?1",
        [id.as_str()],
    )?;
    if !matches!(
        other.latest_steering(&approval.subject),
        Err(DbError::ReviewInvalid)
    ) {
        return Err(io::Error::other("malformed receipt accepted").into());
    }
    Ok(())
}
