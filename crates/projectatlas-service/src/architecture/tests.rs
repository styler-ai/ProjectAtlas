//! Two-service, no-import lifecycle through actual publications and assignments.

use super::{
    ReviewAdmission, ReviewAuthority, ReviewDetail, ReviewError, ReviewState, inspect_review,
    prepare_review,
};
use crate::{ServiceError, tests::test_node};
use projectatlas_core::architecture::{ReviewAction, ReviewRequest, Reviewer};
use projectatlas_core::memory::{
    MemoryBudgetLimits, MemoryKey, MemoryUpdateOutcome, decode_memory_request,
};
use projectatlas_db::{AtlasStore, MemoryWriteAuthority};
use serde_json::{Value, json};
use std::{error::Error, io};

/// Use the same read-then-commit path as the adapters.
fn apply_review(
    store: &AtlasStore,
    request: &ReviewRequest,
    actor: ReviewAuthority<'_>,
    now: i64,
) -> crate::ServiceResult<projectatlas_core::memory::MemoryRevision> {
    match prepare_review(store, request, actor, now)? {
        ReviewAdmission::Recorded(receipt) => Ok(receipt),
        ReviewAdmission::Ready(change) => change.commit(store, now),
    }
}

/// Keep failure messages free of private assignment content.
fn require(ok: bool, message: &'static str) -> Result<(), Box<dyn Error>> {
    if !ok {
        return Err(io::Error::other(message).into());
    }
    Ok(())
}

/// Publish both sides of the API and an unrelated service, with no syntactic import.
fn publish(store: &mut AtlasStore, orders: &str) -> Result<(), Box<dyn Error>> {
    publish_scope(store, orders, None, None)
}

/// A failed extraction must stay distinguishable from a verified empty dependency list.
fn publish_scope(
    store: &mut AtlasStore,
    orders: &str,
    failed: Option<&str>,
    missing: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    use projectatlas_core::{
        IndexGeneration,
        graph::{
            CoverageRecord, CoverageScope, CoverageState, GraphIdentityText, RepositoryNodePath,
        },
    };
    let project = store.captured_project_binding()?.project_instance_id;
    let generation = store
        .repository_graph_generation()?
        .unwrap_or(IndexGeneration::ZERO)
        .checked_next()
        .ok_or_else(|| io::Error::other("generation overflow"))?;
    let nodes = [
        test_node("orders.rs", orders),
        test_node("payments.rs", "payments"),
        test_node("inventory.rs", "inventory"),
        test_node("contract.rs", "reference"),
        test_node("orders_test.rs", "orders-test"),
        test_node("payments_test.rs", "payments-test"),
    ];
    let mut coverage = Vec::new();
    for node in &nodes {
        if Some(node.path.as_str()) == missing {
            continue;
        }
        let path = RepositoryNodePath::new(std::path::Path::new(&node.path))?;
        let scope = CoverageScope::Path { path };
        let row = if Some(node.path.as_str()) == failed {
            CoverageRecord::new(
                scope,
                None,
                CoverageState::Failed,
                0,
                1,
                generation,
                Some(GraphIdentityText::new("unsupported parser")?),
                None,
            )?
        } else {
            CoverageRecord::new(
                scope,
                None,
                CoverageState::Complete,
                1,
                0,
                generation,
                None,
                None,
            )?
        };
        coverage.push(row);
    }
    let mut index = store.begin_index_publication("shop")?;
    index.stage_review_impact(["orders.rs"], None)?;
    index.upsert_scan_node_batch(&nodes)?;
    index.replace_repository_graph(project, &[], &[], &[], &coverage)?;
    index.complete()?;
    Ok(())
}

#[test]
fn starting_points_rank_entry_files_without_publishing_a_model() -> Result<(), Box<dyn Error>> {
    use projectatlas_core::PurposeSource;
    use projectatlas_core::language::ContentClassification::{Documentation, Source};
    use projectatlas_db::FileContentClassification;
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let mut store = AtlasStore::open_for_project(&root.join("sample.db"), root)?;
    let paths = [
        "a.rs",
        "b.rs",
        "c.rs",
        "d.rs",
        "e.rs",
        "src/main.rs",
        "guide.md",
    ];
    let project = store.captured_project_binding()?.project_instance_id;
    let mut index = store.begin_index_publication("app")?;
    index.upsert_scan_node_batch(&paths.map(|path| test_node(path, "hash")))?;
    index.upsert_file_content_classification_batch(&paths.map(|path| {
        FileContentClassification {
            path: path.into(),
            classification: if path == "guide.md" {
                Documentation
            } else {
                Source
            },
        }
    }))?;
    index.replace_repository_graph(project, &[], &[], &[], &[])?;
    index.complete()?;
    store.set_purpose("src/main.rs", "Server entry point", PurposeSource::Agent)?;
    store.set_suggested_purpose("guide.md", "Unconfirmed design")?;
    let code = super::starting_points(&store, Source)?;
    let docs = super::starting_points(&store, Documentation)?;
    require(
        code.len() == 4
            && code.first().is_some_and(|row| {
                row.path == "src/main.rs" && row.purpose.as_deref() == Some("Server entry point")
            }),
        "entry lost outside the initial path page",
    )?;
    require(
        docs.len() == 1
            && docs
                .first()
                .is_some_and(|row| row.path == "guide.md" && row.purpose.is_none()),
        "suggestion treated as approved",
    )?;
    require(
        store.review_subjects(None, 1)?.is_empty(),
        "invented a proposal",
    )
}

/// Admit or revise one lifecycle with real conditional writes.
fn assignment(store: &AtlasStore, previous: Option<&Reviewer>) -> Result<Reviewer, Box<dyn Error>> {
    let project = store.captured_project_binding()?.project_instance_id;
    let target =
        json!({"project_instance":project,"agent_instance":"reviewer","assignment":"1-shop"});
    let request = json!({
        "scope":"assignment","target":target,
        "expected_revision":previous.map(|r| r.assignment_revision).unwrap_or_default(),
        "change":{"action":if previous.is_none() {"admit"} else {"revise"},
        "terms":{"outcome": if previous.is_none() {"Assess validation"} else {"Review the correction"}, "completion":"Report trade-offs"}}
    });
    let outcome = store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&request)?)?,
        &MemoryWriteAuthority::LocalOperator,
        MemoryBudgetLimits::default(),
        1,
    )?;
    let MemoryUpdateOutcome::Changed { revision, .. } = outcome else {
        return Err(io::Error::other("assignment was not updated").into());
    };
    Ok(Reviewer {
        target: serde_json::from_value(target)?,
        assignment_revision: revision,
    })
}

/// Build a conditional request from the exact selected view.
fn request(
    detail: &ReviewDetail,
    id: &str,
    change: Value,
) -> Result<ReviewRequest, Box<dyn Error>> {
    Ok(ReviewRequest {
        project_instance: detail.project_instance,
        subject: detail.subject.clone(),
        request_id: id.to_owned().try_into()?,
        expected_revision: detail.revision,
        evidence_revision: detail.evidence_revision.clone(),
        change: serde_json::from_value(change)?,
    })
}

/// Read the scope and publish an actual agent proposal.
fn propose(
    store: &AtlasStore,
    agent: &Reviewer,
    name: &str,
    scope: Value,
) -> Result<MemoryKey, Box<dyn Error>> {
    let key = MemoryKey::try_from(name.to_owned())?;
    let scope = serde_json::from_value(scope)?;
    let preview = inspect_review(store, &key, Some(&scope), 5)?;
    let proposal = request(
        &preview,
        &format!("{name}-{}", preview.revision.as_i64()),
        json!({"action":"propose","scope":scope}),
    )?;
    apply_review(store, &proposal, ReviewAuthority::Agent(agent), 5)?;
    Ok(key)
}

/// Agent and operator operations use distinct, independently provided authorization.
fn change(
    store: &AtlasStore,
    key: &MemoryKey,
    actor: ReviewAuthority<'_>,
    id: &str,
    action: Value,
) -> Result<ReviewDetail, Box<dyn Error>> {
    let detail = inspect_review(store, key, None, 10)?;
    let input = request(&detail, id, action)?;
    apply_review(store, &input, actor, 10)?;
    Ok(inspect_review(store, key, None, 10)?)
}

/// Single proposal per component and one relationship covering both services.
fn model(store: &AtlasStore, agent: &Reviewer) -> Result<MemoryKey, Box<dyn Error>> {
    for name in ["orders", "payments", "inventory"] {
        propose(
            store,
            agent,
            name,
            json!({
                "title":name, "boundary":{"kind":"component"},
                "evidence":[{"path":format!("{name}.rs"), "role":"implementation"}]
            }),
        )?;
    }
    propose(
        store,
        agent,
        "reference",
        json!({
            "title":"Orders sends the payment reference",
            "boundary":{"kind":"relationship","from":"orders","to":"payments"},
            "evidence":[{"path":"orders.rs","role":"caller"},{"path":"payments.rs","role":"handler"},
                {"path":"contract.rs","role":"contract"},{"path":"orders_test.rs","role":"test"},
                {"path":"payments_test.rs","role":"test"}]
        }),
    )
}

#[test]
fn retirement_requires_a_current_operator_decision_without_dangling_links()
-> Result<(), Box<dyn Error>> {
    use super::{ReviewSelection, review_page};
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let db = root.join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    publish(&mut store, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    let link = model(&store, &reviewer)?;
    let orders = MemoryKey::try_from("orders".to_owned())?;
    let child = propose(
        &store,
        &reviewer,
        "checkout",
        json!({
            "title":"Checkout", "boundary":{"kind":"component","parent":"orders"},
            "evidence":[{"path":"orders.rs","role":"handler"}]
        }),
    )?;
    let retire = |id: &str, key: &MemoryKey| {
        request(
            &inspect_review(&store, key, None, 10)?,
            id,
            json!({"action":"retire","reason":"Responsibility moved"}),
        )
    };
    let operator = ReviewAuthority::Architect;
    let agent = ReviewAuthority::Agent(&reviewer);
    let stale = retire("stale", &orders)?;
    let edge = retire("remove-link", &link)?;
    for role in [agent, ReviewAuthority::Verifier] {
        require(
            matches!(
                apply_review(&store, &edge, role, 11),
                Err(ServiceError::Review(ReviewError::OutsideScope))
            ),
            "unexpected removal authority",
        )?;
    }
    for (id, key) in [("remove-child", &child), ("remove-link", &link)] {
        let blocked = retire("blocked", &orders)?;
        require(
            matches!(
                apply_review(&store, &blocked, operator, 11),
                Err(ServiceError::Review(ReviewError::Referenced))
            ),
            "orphaned dependent",
        )?;
        apply_review(&store, &retire(id, key)?, operator, 12)?;
    }
    require(
        matches!(
            apply_review(&store, &stale, operator, 13),
            Err(ServiceError::Review(ReviewError::Stale))
        ),
        "stale removal accepted",
    )?;
    let removal = retire("remove-orders", &orders)?;
    let version = apply_review(&store, &removal, operator, 14)?;
    drop(store);
    let store = AtlasStore::open_current_for_memory(&db, root)?;
    let page = review_page(&store, None, ReviewSelection::Diagram, 15)?;
    require(
        page.subjects.len() == 2
            && page
                .subjects
                .iter()
                .all(|row| matches!(row.subject.as_str(), "payments" | "inventory"))
            && page.revision == version
            && store.review_history(&orders, None)?.len() == 2
            && matches!(
                inspect_review(&store, &orders, None, 15),
                Err(ServiceError::Review(ReviewError::Retired))
            )
            && apply_review(&store, &removal, operator, 15)? == version,
        "retirement changed on restart or retry",
    )?;
    Ok(())
}

#[test]
fn timeline_replays_only_recorded_boundaries_across_reindex_and_restart()
-> Result<(), Box<dyn Error>> {
    use super::timeline::{RecordedChange, review_model_at, review_timeline};
    use projectatlas_core::memory::MemoryRevision;
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let db = root.join("review.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    publish(&mut store, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    let link = model(&store, &reviewer)?;
    let at = store.review_revision()?;
    let initial = review_model_at(&store, at, None)?;
    require(
        initial.previous.is_none()
            && initial.entries.len() == 4
            && initial.entries.iter().any(|e| e.subject == link)
            && initial
                .names
                .values()
                .any(|name| name.as_str() == "payments"),
        "snapshot missing its cross-service link",
    )?;
    let actor = serde_json::to_value(&initial.event)?;
    require(
        actor["agent"] == reviewer.target.agent_instance.as_str()
            && actor.get("reviewer").is_none()
            && actor.get("assignment").is_none(),
        "revision must identify its author without exposing an assignment",
    )?;
    let old = inspect_review(&store, &link, None, 10)?;
    let remove = request(
        &old,
        "retire-api",
        json!({"action":"retire","reason":"Interface withdrawn"}),
    )?;
    let removed = apply_review(&store, &remove, ReviewAuthority::Architect, 12)?;
    let original = review_timeline(&store, None)?;
    require(
        original
            .entries
            .first()
            .is_some_and(|row| row.agent.is_none()),
        "retirement incorrectly attributed to the proposing agent",
    )?;
    require(
        original.entries.len() == 5 && !original.gap && original.next_before.is_none(),
        "incomplete initial timeline",
    )?;
    for index in 0..27 {
        propose(
            &store,
            &reviewer,
            &format!("extra-{index:02}"),
            json!({
                "title":"Storage", "boundary":{"kind":"component"},
                "evidence":[{"path":"inventory.rs","role":"implementation"}]
            }),
        )?;
    }
    let latest = review_timeline(&store, None)?;
    let next = latest
        .next_before
        .ok_or_else(|| io::Error::other("no continuation"))?;
    propose(
        &store,
        &reviewer,
        "inventory",
        json!({
            "title":"New inventory", "boundary":{"kind":"component","parent":"orders"},
            "evidence":[{"path":"inventory.rs","role":"implementation"}]
        }),
    )?;
    publish(&mut store, "different-publication")?;
    drop(store);
    let store = AtlasStore::open_current_for_memory(&db, root)?;
    let head = store.review_revision()?;
    let older = review_timeline(&store, Some(next))?;
    require(
        older.entries.len() == 16
            && !older.gap
            && older.next_before.is_none()
            && older
                .entries
                .first()
                .is_some_and(|e| e.revision.as_i64() + 1 == next.as_i64())
            && older
                .entries
                .last()
                .is_some_and(|e| e.revision.as_i64() == 1),
        "later changes shifted timeline continuation",
    )?;
    let replay = |point| -> Result<Vec<_>, Box<dyn Error>> {
        let mut rows = Vec::new();
        let mut after = None;
        loop {
            let page = review_model_at(&store, point, after)?;
            require(
                page.event.revision == point
                    && page
                        .event
                        .origin
                        .is_some_and(|stamp| stamp.generation == old.generation),
                "history used current graph",
            )?;
            rows.extend(page.entries);
            after = page.next_after;
            if after.is_none() {
                break;
            }
        }
        Ok(rows)
    };
    let original_rows = replay(at)?;
    let without_link = replay(removed)?;
    let current = replay(head)?;
    let retired = review_model_at(&store, removed, None)?;
    require(
        retired.previous.is_some_and(|former| {
            matches!(former.boundary, projectatlas_core::architecture::Boundary::Relationship { from, to }
                if retired.names.get(&from).is_some_and(|name| name.as_str() == "orders")
                && retired.names.get(&to).is_some_and(|name| name.as_str() == "payments"))
                && former.decision.is_none()
        }) && review_model_at(&store, head, None)?.previous.is_some_and(|former|
            former.title.as_str() == "inventory" && former.decision.is_none()),
        "lost previous placement or borrowed a decision",
    )?;
    require(
        original_rows.len() == 4
            && original_rows.iter().any(|e| {
                e.subject.as_str() == "orders"
                    && e.evidence == super::timeline::HistoricalEvidence::Changed
            })
            && original_rows.iter().any(|e| {
                e.subject.as_str() == "payments"
                    && e.evidence == super::timeline::HistoricalEvidence::Indexed
            })
            && without_link.len() == 3
            && current.len() == 30
            && original_rows.iter().any(|row| row.subject == link)
            && without_link.iter().all(|row| row.subject != link)
            && original_rows
                .iter()
                .any(|row| row.title.as_str() == "inventory")
            && current
                .iter()
                .any(|row| row.title.as_str() == "New inventory")
            && matches!(
                review_model_at(&store, removed, None)?.event.change,
                RecordedChange::Retired { .. }
            ),
        "replay lost a boundary, retirement or rename",
    )?;
    for point in [MemoryRevision::INITIAL, head.next()?] {
        require(
            matches!(
                review_model_at(&store, point, None),
                Err(ServiceError::Review(ReviewError::HistoryGap))
            ),
            "absent revision was presented as recorded",
        )?;
    }
    let rendered = serde_json::to_string(&older)?;
    require(
        !rendered.contains("orders.rs")
            && !rendered.contains("agent_instance")
            && !rendered.contains("1-shop")
            && !rendered.contains("assignment_revision")
            && !rendered.contains("request_id")
            && store.review_revision()? == head,
        "reading the timeline changed history or exposed private fields",
    )?;
    let preview = store.compact_review_origins(1000, None, Some(0), None)?;
    store.compact_review_origins(1000, None, Some(0), preview.preview_token.as_deref())?;
    drop(store);
    let reopened = AtlasStore::open_current_for_memory(&db, root)?;
    let history = review_timeline(&reopened, Some(next))?;
    let base = review_model_at(&reopened, at, None)?;
    let latest = review_model_at(&reopened, head, None)?;
    require(
        !history.gap
            && history.compacted_through == preview.through
            && history.entries.len() == older.entries.len()
            && base.entries.len() == 4
            && base.entries.iter().any(|e| e.subject == link)
            && base
                .entries
                .iter()
                .all(|e| e.evidence == super::timeline::HistoricalEvidence::Pruned)
            && matches!(
                review_model_at(&reopened, removed, None)?.event.change,
                RecordedChange::Retired { .. }
            )
            && latest.event.origin.is_some()
            && latest
                .entries
                .iter()
                .any(|e| e.title.as_str() == "New inventory"),
        "compaction displaced the authored baseline or newer changes",
    )?;
    Ok(())
}

#[test]
fn diagram_keeps_cross_page_endpoints_without_skipping_subjects() -> Result<(), Box<dyn Error>> {
    use super::{ReviewSelection, review_page};
    use std::collections::BTreeSet;

    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let mut store = AtlasStore::open_for_project(&root.join("shop.db"), root)?;
    publish(&mut store, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    model(&store, &reviewer)?;
    for i in 0..30 {
        propose(
            &store,
            &reviewer,
            &format!("product-{i:02}"),
            json!({
                "title":"Product", "boundary":{"kind":"component"},
                "evidence":[{"path":"inventory.rs", "role":"implementation"}]
            }),
        )?;
    }
    let mut after = None;
    let mut seen = BTreeSet::new();
    let mut links = 0;
    loop {
        let page = review_page(&store, after.as_ref(), ReviewSelection::Diagram, 5)?;
        let names = page
            .subjects
            .iter()
            .map(|s| s.subject.as_str())
            .collect::<BTreeSet<_>>();
        if names.len() != page.subjects.len() {
            return Err(io::Error::other("duplicate diagram subject").into());
        }
        if names.contains("reference") {
            if after.as_ref().is_none_or(|key| key.as_str() <= "payments")
                || !names.contains("orders")
                || !names.contains("payments")
            {
                return Err(io::Error::other("missing cross-page endpoint").into());
            }
            links += 1;
        }
        seen.extend(page.subjects.into_iter().map(|s| s.subject));
        let Some(next) = page.next_after else { break };
        if after.as_ref().is_some_and(|key| key >= &next) {
            return Err(io::Error::other("diagram cursor did not advance").into());
        }
        after = Some(next);
    }
    let overview = review_page(&store, None, ReviewSelection::Overview, 5)?;
    let tail = review_page(
        &store,
        overview.next_after.as_ref(),
        ReviewSelection::Overview,
        5,
    )?;
    if links != 1
        || seen.len() != 34
        || overview.subjects.len() + tail.subjects.len() != seen.len()
        || tail.next_after.is_some()
    {
        return Err(io::Error::other("diagram and overview pagination disagree").into());
    }
    Ok(())
}

#[test]
fn outline_keeps_stable_parents_across_pages_and_hydrates_only_selected_subjects()
-> Result<(), Box<dyn Error>> {
    use super::{ReviewSelection, review_outline, review_page};
    use projectatlas_core::architecture::Boundary;
    use std::collections::BTreeMap;

    let dir = tempfile::tempdir()?;
    let db = dir.path().join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, dir.path())?;
    publish(&mut store, "empty-allowed")?;
    let agent = assignment(&store, None)?;
    let link = model(&store, &agent)?;
    let item = |name: &str, parent: &str| {
        json!({
            "title":name,"boundary":{"kind":"component","parent":parent},
            "evidence":[{"path":"inventory.rs","role":"implementation"}]
        })
    };
    for i in 0..405 {
        propose(
            &store,
            &agent,
            &format!("bin-{i:03}"),
            item("Bin", "inventory"),
        )?;
    }
    let moved = propose(&store, &agent, "bin-002", item("Reserved", "orders"))?;
    drop(store);
    let store = AtlasStore::open_current_for_memory(&db, dir.path())?;
    let mut all = BTreeMap::new();
    let mut locations = super::ComponentLocations::default();
    let mut after = None;
    loop {
        let page = review_outline(&store, after.as_ref())?;
        require(page.entries.len() <= 32, "oversized outline page")?;
        locations.extend(after.as_ref(), &page);
        locations.extend(after.as_ref(), &page);
        if page.next_after.is_some() {
            require(
                locations.locate("inventory.rs") == (None, false),
                "partial match",
            )?;
        }
        for row in page.entries {
            require(
                row.indexed_file == matches!(&row.boundary, Boundary::Component { .. }),
                "outline file binding",
            )?;
            require(
                all.insert(row.subject.clone(), row).is_none(),
                "duplicate after move",
            )?;
        }
        let Some(next) = page.next_after else { break };
        require(
            Some(&next) == all.keys().next_back(),
            "outline skipped a subject",
        )?;
        after = Some(next);
    }
    require(all.len() == 409, "missing outline subjects")?;
    require(
        locations.locate("inventory.rs") == (None, true),
        "ambiguous component",
    )?;
    require(
        locations.locate("orders.rs").0.map(MemoryKey::as_str) == Some("orders"),
        "missing component",
    )?;
    require(
        locations.locate("contract.rs") == (None, false),
        "inferred component from contract",
    )?;
    let early = super::timeline::review_model_at(&store, 4_i64.try_into()?, None)?;
    require(
        early.entries.len() == 4
            && early.next_after.is_none()
            && early.entries.iter().any(|entry| entry.subject == link),
        "future components displaced the original model",
    )?;
    let Some(row) = all.get(&moved) else {
        return Err(io::Error::other("lost moved node").into());
    };
    require(
        row.title.as_str() == "Reserved"
            && matches!(&row.boundary, Boundary::Component {parent:Some(parent)} if parent.as_str()=="orders"),
        "stale name or parent",
    )?;
    let select =
        |keys: &[MemoryKey]| review_page(&store, None, ReviewSelection::DiagramSubjects(keys), 10);
    let keys = [link, moved];
    let diagram = select(&keys)?;
    require(
        diagram.subjects.len() == 4 && diagram.next_after.is_none(),
        "missing edge endpoints",
    )?;
    require(
        select(&[]).is_err()
            && select(&[keys[0].clone(), keys[0].clone()]).is_err()
            && select(&all.into_keys().take(17).collect::<Vec<_>>()).is_err(),
        "invalid diagram selection accepted",
    )?;
    Ok(())
}

/// One interpretation to exercise the lifecycle.
fn assessment() -> Value {
    json!({"action":"assess","assessment":{"finding":"Reference validation differs",
        "recommendation":"Share contract tests", "alternatives":"A shared library couples releases", "tags":["dry","contracts"]}})
}

#[test]
fn monitor_waits_for_a_comparable_assessment_after_a_switch() -> Result<(), Box<dyn Error>> {
    use super::monitor::{MonitorQuery, read_monitor};
    use super::timeline::review_timeline;
    use projectatlas_core::architecture::ReviewCheckout;
    let fixture = tempfile::tempdir()?;
    let mut store =
        AtlasStore::open_for_project(&fixture.path().join("branch.db"), fixture.path())?;
    publish(&mut store, "entry")?;
    let reviewer = assignment(&store, None)?;
    model(&store, &reviewer)?;
    let submit = |store: &AtlasStore,
                  name: &str,
                  branch: &str,
                  id: &str,
                  action: Value|
     -> Result<_, Box<dyn Error>> {
        let detail = inspect_review(store, &MemoryKey::try_from(name.to_owned())?, None, 10)?;
        let input = request(&detail, id, action)?;
        let ReviewAdmission::Ready(write) =
            prepare_review(store, &input, ReviewAuthority::Agent(&reviewer), 10)?
        else {
            return Err(io::Error::other("unexpected receipt").into());
        };
        Ok(write
            .with_checkout(Some(ReviewCheckout {
                branch: Some(branch.to_owned()),
                commit: None,
                dirty: true,
            }))
            .commit(store, 10)?)
    };
    let mut finding = assessment();
    finding["assessment"]["outcome"] =
        json!({"kind":"finding","impact":"high","confidence":"reproduced"});
    let claim = json!({"action":"claim"});
    submit(&store, "orders", "alpha", "first", claim.clone())?;
    submit(&store, "orders", "alpha", "report", finding.clone())?;
    let query = MonitorQuery::default();
    require(
        read_monitor(&store, 10, &query)?
            .trend
            .last()
            .is_some_and(|row| row.open == 1),
        "initial finding missing",
    )?;
    let moved = submit(&store, "payments", "beta", "second", claim.clone())?;
    let after = read_monitor(&store, 10, &query)?;
    require(
        after.gap
            && after.trend.is_empty()
            && after.open == 1
            && review_timeline(&store, None)?.segments == [moved]
            && matches!(
                read_monitor(
                    &store,
                    10,
                    &MonitorQuery {
                        at: Some(moved),
                        ..MonitorQuery::default()
                    }
                ),
                Err(ServiceError::Review(ReviewError::HistoryGap))
            ),
        "monitor carried an earlier judgment into the new branch",
    )?;
    publish(&mut store, "changed")?;
    submit(&store, "orders", "beta", "again", claim.clone())?;
    let assessed = submit(&store, "orders", "beta", "confirmed", finding.clone())?;
    let resumed = read_monitor(&store, 10, &query)?;
    require(
        resumed.trend.len() == 1
            && resumed.trend.first().is_some_and(|point| {
                point.revision == assessed && point.change.is_none() && point.open == 1
            }),
        "monitor did not resume at a verified baseline",
    )?;
    let unrelated = MonitorQuery {
        topic: Some(MemoryKey::try_from("dead-code".to_owned())?),
        ..MonitorQuery::default()
    };
    let unassessed = read_monitor(&store, 10, &unrelated)?;
    require(
        unassessed.checked == 0 && unassessed.trend.is_empty(),
        "a branch baseline manufactured a zero for an unchecked topic",
    )?;
    let preview = store.compact_review_origins(20, None, Some(0), None)?;
    store.compact_review_origins(20, None, Some(0), preview.preview_token.as_deref())?;
    let retained = read_monitor(&store, 10, &query)?;
    require(
        review_timeline(&store, None)?.segments.is_empty()
            && retained.trend.len() == 1
            && retained.open == 1,
        "pruning invented a branch change or erased a comparable baseline",
    )?;
    publish(&mut store, "next")?;
    submit(&store, "payments", "gamma", "revisit", claim.clone())?;
    let mut observation = assessment();
    observation["assessment"]["outcome"] = json!({"kind":"observation"});
    observation["assessment"]["tags"] = json!(["security"]);
    submit(&store, "payments", "gamma", "checked", observation)?;
    submit(&store, "orders", "gamma", "refresh", claim)?;
    let baseline = submit(&store, "orders", "gamma", "reproduced", finding)?;
    let verified = read_monitor(
        &store,
        10,
        &MonitorQuery {
            topic: Some(MemoryKey::try_from("security".to_owned())?),
            ..MonitorQuery::default()
        },
    )?;
    require(
        verified.checked == 1
            && verified.open == 0
            && verified.trend.len() == 1
            && verified.trend.first().is_some_and(|point| {
                point.revision == baseline && point.change.is_none() && point.open == 0
            }),
        "an explicit observation did not establish a scoped zero at the branch baseline",
    )?;
    Ok(())
}

#[test]
fn monitor_revisits_observations_and_filters_before_paging() -> Result<(), Box<dyn Error>> {
    use super::monitor::{FindingChange, MonitorQuery, read_monitor};
    use projectatlas_core::architecture::{FindingConfidence, FindingImpact};
    let fixture = tempfile::tempdir()?;
    let db = fixture.path().join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, fixture.path())?;
    publish(&mut store, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let relation = model(&store, &reviewer)?;
    let mut good = assessment();
    good["assessment"]["outcome"] = json!({"kind":"observation"});
    let mut bad = assessment();
    bad["assessment"]["outcome"] =
        json!({"kind":"finding","impact":"high","confidence":"reproduced"});
    for (name, report) in [
        ("orders", good.clone()),
        ("payments", good.clone()),
        ("inventory", assessment()),
        ("reference", bad.clone()),
    ] {
        let subject = MemoryKey::try_from(name.to_owned())?;
        change(
            &store,
            &subject,
            agent,
            &format!("start-{name}"),
            json!({"action":"claim"}),
        )?;
        change(&store, &subject, agent, &format!("assess-{name}"), report)?;
    }
    change(
        &store,
        &relation,
        ReviewAuthority::Verifier,
        "failed",
        json!({"action":"verify","tests":["orders_test.rs","payments_test.rs"],"passed":false,"summary":"Reproduced"}),
    )?;
    let orders = MemoryKey::try_from("orders".to_owned())?;
    change(&store, &orders, agent, "revisit", json!({"action":"claim"}))?;
    bad["assessment"]["outcome"]["confidence"] = json!("limited");
    change(&store, &orders, agent, "problem", bad)?;
    drop(store);
    let store = AtlasStore::open_read_only_for_project(&db, fixture.path())?;
    let all = read_monitor(&store, 12, &MonitorQuery::default())?;
    let dry = MemoryKey::try_from("dry".to_owned())?;
    let bar = all.topics.get(&dry).ok_or("missing DRY")?;
    require(
        all.open == 2
            && all.checked == 3
            && bar.unclassified == 1
            && bar.pending == 1
            && bar.failed == 1
            && bar.checked == 3
            && bar.impact.get(&FindingImpact::High) == Some(&2)
            && bar.confidence.get(&FindingConfidence::Limited) == Some(&1)
            && all
                .trend
                .last()
                .is_some_and(|p| p.change == Some(FindingChange::Reported)),
        "reassessment and category totals disagree",
    )?;
    let mut learning = MonitorQuery {
        status: Some(ReviewState::Observed),
        ..MonitorQuery::default()
    };
    let lessons = read_monitor(&store, 12, &learning)?;
    let observed = lessons.observations.first().ok_or("missing observed use")?;
    require(
        lessons.observations.len() == 1
            && observed.subject.as_str() == "payments"
            && lessons.open == 0
            && lessons.opportunities.is_empty()
            && all.observations.is_empty(),
        "Learn mixed current observations with findings, superseded or unclassified reports",
    )?;
    learning.after = Some(observed.subject.clone());
    let last = read_monitor(&store, 12, &learning)?;
    require(
        last.checked == 1 && last.observations.is_empty(),
        "observation cursor changed totals",
    )?;
    let mut query: MonitorQuery = serde_json::from_value(
        json!({"impact":"high","topic":"dry","confidence":"reproduced","search":"CONTRACT"}),
    )?;
    let filtered = read_monitor(&store, 12, &query)?;
    require(
        filtered.open == 1
            && filtered.trend.len() == 2
            && filtered
                .opportunities
                .first()
                .is_some_and(|it| it.subject == relation),
        "filtered series and evidence disagree",
    )?;
    query.status = Some(ReviewState::Failed);
    query.after = Some(relation);
    let end = read_monitor(&store, 12, &query)?;
    require(
        end.open == 1 && end.opportunities.is_empty() && end.trend.is_empty(),
        "cursor changed totals or live failure was applied to history",
    )?;
    query.at = Some(all.head);
    require(
        read_monitor(&store, 12, &query).is_err(),
        "past reports borrowed a current status",
    )?;
    Ok(())
}

#[test]
fn monitor_replays_explicit_findings_and_never_treats_a_retry_or_exception_as_a_fix()
-> Result<(), Box<dyn Error>> {
    use super::monitor::{FindingChange, MonitorQuery, read_monitor};
    let fixture = tempfile::tempdir()?;
    let db = fixture.path().join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, fixture.path())?;
    publish(&mut store, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let architect = ReviewAuthority::Architect;
    let verifier = ReviewAuthority::Verifier;
    let key = model(&store, &reviewer)?;
    let claim = json!({"action":"claim"});
    let inventory = MemoryKey::try_from("inventory".to_owned())?;
    change(&store, &inventory, agent, "legacy-claim", claim.clone())?;
    change(&store, &inventory, agent, "legacy", assessment())?;
    let mut positive = assessment();
    positive["assessment"]["outcome"] = json!({"kind":"observation"});
    let orders = MemoryKey::try_from("orders".to_owned())?;
    change(&store, &orders, agent, "observe-claim", claim.clone())?;
    let observed = change(&store, &orders, agent, "observe", positive.clone())?;
    let first = read_monitor(&store, 10, &MonitorQuery::default())?;
    require(
        observed.state == ReviewState::Observed
            && first.open == 0
            && first.unclassified == 1
            && first.trend.is_empty(),
        "a proposal, unclassified note or observation became a finding",
    )?;
    let mut issue = assessment();
    issue["assessment"]["outcome"] =
        json!({"kind":"finding","impact":"high","confidence":"reproduced"});
    let active = change(&store, &key, agent, "first-claim", claim.clone())?;
    let report = request(&active, "report", issue.clone())?;
    apply_review(&store, &report, agent, 10)?;
    apply_review(&store, &report, agent, 10)?;
    let identified = read_monitor(&store, 10, &MonitorQuery::default())?;
    require(
        identified.open == 1
            && identified.opportunities.len() == 1
            && identified.trend.len() == 1
            && identified
                .topics
                .values()
                .filter(|bar| bar.open == 1)
                .count()
                == 2,
        "duplicate or missing issue",
    )?;
    let tests = json!(["orders_test.rs", "payments_test.rs"]);
    change(
        &store,
        &key,
        verifier,
        "failed",
        json!({"action":"verify","tests":tests,"passed":false,"summary":"Reproduced"}),
    )?;
    change(&store, &key, agent, "claim-retry", claim.clone())?;
    require(
        change(&store, &key, agent, "erase", positive).is_err(),
        "an observation silently closed the finding",
    )?;
    change(&store, &key, agent, "retry", issue.clone())?;
    change(
        &store,
        &key,
        architect,
        "accept",
        json!({"action":"decide","disposition":"accept","reason":"Check both endpoints"}),
    )?;
    change(
        &store,
        &key,
        verifier,
        "pass",
        json!({"action":"verify","tests":tests,"passed":true,"summary":"Both passed"}),
    )?;
    let fixed = read_monitor(&store, 10, &MonitorQuery::default())?;
    require(
        fixed.open == 0
            && fixed.trend.len() == 3
            && fixed
                .trend
                .last()
                .is_some_and(|p| p.change == Some(FindingChange::Fixed)),
        "failed or repeated checks shifted the total",
    )?;
    publish(&mut store, "regression")?;
    change(&store, &key, agent, "claim-regression", claim.clone())?;
    change(&store, &key, agent, "regression", issue.clone())?;
    change(
        &store,
        &key,
        architect,
        "defer",
        json!({"action":"decide","disposition":"defer","reason":"Wait for next release"}),
    )?;
    require(
        read_monitor(&store, 10, &MonitorQuery::default())?.open == 1,
        "deferred concern omitted",
    )?;
    publish(&mut store, "new-rule")?;
    change(&store, &key, agent, "claim-exception", claim)?;
    change(&store, &key, agent, "confirm", issue)?;
    change(
        &store,
        &key,
        architect,
        "except",
        json!({"action":"decide","disposition":"exception","reason":"Compatibility"}),
    )?;
    drop(store);
    let db = AtlasStore::open_read_only_for_project(&db, fixture.path())?;
    let topic = MemoryKey::try_from("contracts".to_owned())?;
    let result = read_monitor(
        &db,
        20,
        &MonitorQuery {
            topic: Some(topic),
            ..MonitorQuery::default()
        },
    )?;
    let expected = [
        (FindingChange::Reported, 1),
        (FindingChange::Failed, 1),
        (FindingChange::Fixed, 0),
        (FindingChange::Reopened, 1),
        (FindingChange::Exception, 0),
    ];
    require(
        result.open == 0
            && result
                .trend
                .iter()
                .map(|row| (row.change, row.open))
                .eq(expected.map(|(kind, total)| (Some(kind), total))),
        "history did not survive restart",
    )?;
    let past = read_monitor(
        &db,
        20,
        &MonitorQuery {
            at: Some(identified.head),
            ..MonitorQuery::default()
        },
    )?;
    require(
        past.open == 1
            && past
                .trend
                .last()
                .is_some_and(|point| point.revision == identified.head && point.open == past.open)
            && past
                .opportunities
                .first()
                .is_some_and(|row| row.state.is_none()),
        "past report used today's status",
    )?;
    let absent = MemoryKey::try_from("unrelated".to_owned())?;
    let empty = read_monitor(
        &db,
        20,
        &MonitorQuery {
            topic: Some(absent),
            ..MonitorQuery::default()
        },
    )?;
    require(
        empty.open == 0 && empty.trend.is_empty(),
        "unrelated events leaked into a topic",
    )?;
    Ok(())
}

#[test]
fn worktree_comparison_preserves_control_exceptions_and_refuses_mixed_publications()
-> Result<(), Box<dyn Error>> {
    use crate::{FederatedInputWork, FederatedStore, pending_worktree_reviews};
    use projectatlas_core::{IndexCancellation, IndexWorkControl, PurposeSource};
    use projectatlas_core::{
        graph::{
            Completeness, ConfidenceClass, EntitySelector, GraphEntity, GraphRelationKind,
            LogicalRelation, RelationResolution, RepositoryFilePath,
        },
        symbols::RelationKind,
    };
    let root = tempfile::tempdir()?;
    let sibling = tempfile::tempdir()?;
    let open = |dir: &std::path::Path| AtlasStore::open_for_project(&dir.join("shop.db"), dir);
    let mut store = open(root.path())?;
    let mut other = open(sibling.path())?;
    publish(&mut store, "empty-allowed")?;
    publish(&mut other, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let key = model(&store, &reviewer)?;
    change(&store, &key, agent, "take", json!({"action":"claim"}))?;
    change(&store, &key, agent, "report", assessment())?;
    let exception = change(
        &store,
        &key,
        ReviewAuthority::Architect,
        "legacy",
        json!({"action":"decide","disposition":"exception","reason":"Existing clients"}),
    )?;
    let work = IndexWorkControl::new(IndexCancellation::new(), None);
    let pair = || {
        [root.path(), sibling.path()]
            .into_iter()
            .map(|dir| {
                let path = dir.join("shop.db");
                FederatedStore::new(
                    AtlasStore::open_read_only_for_project(&path, dir)?,
                    path,
                    dir.to_owned(),
                    FederatedInputWork::default(),
                )
            })
            .collect::<crate::ServiceResult<Vec<_>>>()
    };
    let same = pending_worktree_reviews(pair()?, None, 10, &work)?;
    require(
        same.control.project != same.sibling.project
            && !same.inbound_incomplete
            && same.subjects.len() == 3
            && same.subjects.iter().all(|row| {
                row.control_state == ReviewState::Pending
                    && row.subject != key
                    && row.changed.is_empty()
                    && row.connections.is_empty()
            }),
        "checkout identity changed the direct evidence",
    )?;
    // A caller outside the declared scope gains a dependency on an unchanged API.
    let project = other.captured_project_binding()?.project_instance_id;
    let generation = same
        .sibling
        .generation
        .checked_next()
        .ok_or_else(|| io::Error::other("generation overflow"))?;
    let file = |path: &str| {
        GraphEntity::new(
            project,
            EntitySelector::File {
                path: RepositoryFilePath::new(std::path::Path::new(path))?,
            },
            generation,
        )
    };
    let files = [file("inventory.rs")?, file("payments.rs")?];
    let edge = LogicalRelation::new(
        &files[0],
        GraphRelationKind::Legacy(RelationKind::Imports),
        RelationResolution::resolved(&files[1])?,
        ConfidenceClass::Exact,
        Completeness::Complete,
        generation,
    )?;
    let mut index = other.begin_index_publication("shop")?;
    index.replace_repository_graph(project, &files, &[edge], &[], &[])?;
    index.complete()?;
    let differs = pending_worktree_reviews(pair()?, None, 10, &work)?;
    require(
        differs.subjects.iter().any(|row| {
            row.subject == key
                && row.control_state == ReviewState::Exception
                && row.connections == ["payments.rs"]
                && row.changed.is_empty()
        }),
        "new caller lost the existing subject",
    )?;
    publish(&mut other, "empty-allowed")?;
    require(
        pending_worktree_reviews(pair()?, None, 10, &work)?
            .subjects
            .iter()
            .all(|row| row.subject != key),
        "matching evidence retained an obsolete difference",
    )?;
    // The target still parses, but the caller publishes no facts.
    publish_scope(&mut other, "empty-allowed", Some("inventory.rs"), None)?;
    let caller = pending_worktree_reviews(pair()?, None, 10, &work)?;
    require(
        caller.inbound_incomplete && caller.subjects.iter().all(|row| row.subject != key),
        "failed caller should qualify the comparison without inventing a dependency",
    )?;
    publish_scope(&mut other, "empty-allowed", None, Some("inventory.rs"))?;
    require(
        pending_worktree_reviews(pair()?, None, 10, &work)?.inbound_incomplete,
        "unreported caller coverage was treated as complete",
    )?;
    publish_scope(&mut other, "empty-allowed", Some("payments.rs"), None)?;
    let failed = pending_worktree_reviews(pair()?, None, 10, &work)?;
    require(
        failed.subjects.iter().any(|row| {
            row.subject == key
                && row.incomplete == ["payments.rs"]
                && row.changed.is_empty()
                && row.connections.is_empty()
        }),
        "failed extraction hid a settled finding",
    )?;
    publish(&mut other, "empty-allowed")?;
    let earlier = pair()?;
    other.set_purpose(
        "payments_test.rs",
        "Check refund handling",
        PurposeSource::Agent,
    )?;
    require(
        matches!(
            pending_worktree_reviews(earlier, None, 10, &work),
            Err(ServiceError::RelationCursorStale { .. })
        ),
        "mixed publications accepted",
    )?;
    let pending = pending_worktree_reviews(pair()?, None, 10, &work)?;
    require(
        !pending.inbound_incomplete,
        "caller coverage did not recover",
    )?;
    let Some(found) = pending.subjects.iter().find(|row| row.subject == key) else {
        return Err(io::Error::other("missing reference finding").into());
    };
    require(
        found.subject == key
            && found.revision == exception.revision
            && found.changed == ["payments_test.rs"]
            && found.missing.is_empty()
            && inspect_review(&store, &key, None, 10)?.state == ReviewState::Exception
            && other.current_review(&key)?.is_empty()
            && pending_worktree_reviews(pair()?, Some(&key), 10, &work)?
                .subjects
                .is_empty(),
        "sibling evidence lost identity or changed a decision",
    )?;
    Ok(())
}

#[test]
fn api_change_invalidates_only_scoped_judgment_and_requires_both_checks()
-> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let db = root.join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, root)?;
    publish(&mut store, "empty-allowed")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let architect = ReviewAuthority::Architect;
    let verifier = ReviewAuthority::Verifier;
    let key = model(&store, &reviewer)?;
    let inventory = MemoryKey::try_from("inventory".to_owned())?;
    let claim = json!({"action":"claim"});
    change(&store, &inventory, agent, "inventory-claim", claim.clone())?;
    let unaffected = change(&store, &inventory, agent, "inventory-report", assessment())?;
    change(&store, &key, agent, "claim", claim.clone())?;
    let assessed = change(&store, &key, agent, "assess", assessment())?;
    let stale = request(&assessed, "late", assessment())?;
    let exception = json!({"action":"decide","disposition":"exception","reason":"Legacy callers still send empty references"});
    require(
        matches!(
            apply_review(
                &store,
                &request(&assessed, "self", exception.clone())?,
                agent,
                10
            ),
            Err(ServiceError::Review(ReviewError::OutsideScope))
        ),
        "agent cannot decide intent",
    )?;
    let accepted = change(&store, &key, architect, "exception", exception)?;
    require(
        accepted.state == ReviewState::Exception,
        "exception not recorded",
    )?;
    let payments = MemoryKey::try_from("payments".to_owned())?;
    let before = inspect_review(&store, &payments, None, 10)?;
    publish(&mut store, "new-rule")?;
    let other_endpoint = inspect_review(&store, &payments, None, 10)?;
    require(
        other_endpoint.evidence_revision != before.evidence_revision
            && other_endpoint.impact.is_some_and(|impact| {
                impact.reason == projectatlas_db::architecture::ImpactReason::Scope
            }),
        "cross-service endpoint retained its old evidence",
    )?;
    let affected = inspect_review(&store, &key, None, 10)?;
    let still = inspect_review(&store, &inventory, None, 10)?;
    require(
        affected.state == ReviewState::NeedsReassessment
            && affected.revision == accepted.revision
            && affected.evidence_revision != accepted.evidence_revision
            && still.state == ReviewState::AwaitingDecision
            && still.evidence_revision == unaffected.evidence_revision,
        "wrong scoped invalidation",
    )?;
    require(
        matches!(
            apply_review(&store, &stale, agent, 10),
            Err(ServiceError::Review(ReviewError::Stale))
        ),
        "late answer overwrote exception",
    )?;
    change(&store, &key, agent, "claim2", claim.clone())?;
    change(&store, &key, agent, "assess2", assessment())?;
    let failed = change(
        &store,
        &key,
        verifier,
        "fail",
        json!({"action":"verify","tests":["payments_test.rs"],"passed":false,"summary":"Empty input was accepted"}),
    )?;
    require(failed.state == ReviewState::Failed, "failed check was lost")?;
    let redirected = change(
        &store,
        &key,
        architect,
        "redirect",
        json!({"action":"decide","disposition":"redirect","reason":"Check whitespace too"}),
    )?;
    require(
        redirected.state == ReviewState::NeedsReassessment,
        "redirect was not queued",
    )?;
    publish(&mut store, "trim-references")?;
    change(&store, &key, agent, "claim3", claim)?;
    change(&store, &key, agent, "assess3", assessment())?;
    let accept = change(
        &store,
        &key,
        architect,
        "accept",
        json!({"action":"decide","disposition":"accept","reason":"Both endpoints reject empty input"}),
    )?;
    let mut pass = json!({"action":"verify","tests":["orders_test.rs"],"passed":true,"summary":"Contract checks passed"});
    require(
        matches!(
            apply_review(
                &store,
                &request(&accept, "short", pass.clone())?,
                verifier,
                10
            ),
            Err(ServiceError::Review(ReviewError::CheckCoverage))
        ),
        "partial checks resolved concern",
    )?;
    pass["tests"] = json!(["orders_test.rs", "payments_test.rs"]);
    change(&store, &key, verifier, "pass", pass)?;
    drop(store);
    let reopened = AtlasStore::open_read_only_for_project(&db, root)?;
    require(
        inspect_review(&reopened, &key, None, 20)?.state == ReviewState::Verified
            && reopened
                .review_history(&key, None)?
                .iter()
                .any(|e| e.request.request_id.as_str() == "exception"),
        "restart lost verification or exception",
    )?;
    let writer = AtlasStore::open_current_for_memory(&db, root)?;
    let component = |name: &str, parent: Option<&str>| {
        json!({
            "title":name,"boundary":{"kind":"component","parent":parent},
            "evidence":[{"path":"payments.rs","role":"implementation"}]
        })
    };
    let checkout = propose(&writer, &reviewer, "checkout", component("Checkout", None))?;
    let billing = propose(&writer, &reviewer, "billing", component("Billing", None))?;
    propose(
        &writer,
        &reviewer,
        "payments",
        component("Authorize", Some("checkout")),
    )?;
    require(
        inspect_review(&reopened, &key, None, 21)?.state == ReviewState::Verified,
        "pinned reader combined two model revisions",
    )?;
    reopened.finish_index_read_snapshot()?;
    let revised = inspect_review(&reopened, &key, None, 21)?;
    require(
        revised.state == ReviewState::NeedsReassessment
            && revised
                .impact
                .is_some_and(|impact| impact.model_revision.is_some()),
        "revising a component retained verification of its relationship",
    )?;
    let old_parent = inspect_review(&reopened, &checkout, None, 21)?;
    let new_parent = inspect_review(&reopened, &billing, None, 21)?;
    propose(
        &writer,
        &reviewer,
        "payments",
        component("Authorize", Some("billing")),
    )?;
    require(
        inspect_review(&reopened, &checkout, None, 21)?.evidence_revision
            != old_parent.evidence_revision
            && inspect_review(&reopened, &billing, None, 21)?.evidence_revision
                != new_parent.evidence_revision
            && inspect_review(&reopened, &inventory, None, 21)?.evidence_revision
                == unaffected.evidence_revision,
        "reparenting failed to invalidate exactly the former and current owners",
    )
}

#[test]
fn history_keeps_decisions_on_their_own_proposals() -> Result<(), Box<dyn Error>> {
    use super::timeline::review_model_at;
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let mut store = AtlasStore::open_for_project(&root.join("review.db"), root)?;
    publish(&mut store, "entry")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let operator = ReviewAuthority::Architect;
    let link = model(&store, &reviewer)?;
    change(&store, &link, agent, "claim", json!({"action":"claim"}))?;
    change(&store, &link, agent, "answer", assessment())?;
    let decision = change(
        &store,
        &link,
        operator,
        "defer",
        json!({"action":"decide","disposition":"defer","reason":"Wait for clients"}),
    )?;
    let mut next = serde_json::to_value(super::proposed_scope(&decision.events))?;
    next["title"] = json!("Submit payment reference");
    propose(&store, &reviewer, link.as_str(), next)?;
    let renamed = store.review_revision()?;
    let removal = request(
        &inspect_review(&store, &link, None, 10)?,
        "remove",
        json!({"action":"retire","reason":"Replaced"}),
    )?;
    let removed = apply_review(&store, &removal, operator, 12)?;
    let old = review_model_at(&store, renamed, None)?;
    let last = review_model_at(&store, removed, None)?;
    require(
        old.previous
            .and_then(|scope| scope.decision)
            .is_some_and(|prior| {
                prior.revision == decision.revision && prior.reason.as_str() == "Wait for clients"
            })
            && last.previous.is_some_and(|prior| {
                prior.decision.is_none() && prior.title.as_str() == "Submit payment reference"
            }),
        "decision from a different proposal attached to the recorded revision",
    )
}

#[test]
fn abandoned_claims_recover_and_reassignment_revokes_old_answers() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let mut store = AtlasStore::open_for_project(&root.join("shop.db"), root)?;
    publish(&mut store, "reference")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let key = model(&store, &reviewer)?;
    let claim = change(&store, &key, agent, "claim", json!({"action":"claim"}))?;
    let retry = request(&claim, "duplicate", json!({"action":"claim"}))?;
    let answer = request(&claim, "answer", assessment())?;
    require(
        matches!(
            apply_review(&store, &retry, agent, 11),
            Err(ServiceError::Review(ReviewError::Claimed))
        ) && matches!(
            apply_review(&store, &answer, agent, 910),
            Err(ServiceError::Review(ReviewError::ClaimRequired))
        ),
        "duplicate or expired claim accepted",
    )?;
    let ReviewAdmission::Ready(delayed) = prepare_review(&store, &answer, agent, 11)? else {
        return Err(io::Error::other("new answer already recorded").into());
    };
    require(
        matches!(
            delayed.commit(&store, 910),
            Err(ServiceError::Review(ReviewError::ClaimRequired))
        ),
        "claim expired during admission",
    )?;
    let next = assignment(&store, Some(&reviewer))?;
    require(
        apply_review(&store, &answer, agent, 12).is_err()
            && inspect_review(&store, &key, None, 12)?.state == ReviewState::Pending,
        "reassignment did not revoke the outstanding claim",
    )?;
    let receipt = apply_review(&store, &retry, ReviewAuthority::Agent(&next), 12)?;
    require(
        apply_review(&store, &retry, ReviewAuthority::Agent(&next), 13)? == receipt,
        "retry duplicated work",
    )?;
    let absent = serde_json::from_value(
        json!({"title":"Absent","boundary":{"kind":"component"},"evidence":[{"path":"absent.rs","role":"implementation"}]}),
    )?;
    let preview = inspect_review(&store, &"absent".to_owned().try_into()?, Some(&absent), 13)?;
    require(
        preview.state == ReviewState::MissingEvidence
            && matches!(
                apply_review(
                    &store,
                    &ReviewRequest {
                        change: ReviewAction::Propose { scope: absent },
                        ..request(&preview, "bad", json!({"action":"claim"}))?
                    },
                    ReviewAuthority::Agent(&next),
                    13
                ),
                Err(ServiceError::Review(ReviewError::Stale))
            ),
        "missing evidence admitted",
    )
}

#[test]
fn narrow_assignment_cannot_erase_or_extend_unassigned_evidence() -> Result<(), Box<dyn Error>> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    let mut store = AtlasStore::open_for_project(&root.join("shop.db"), root)?;
    publish(&mut store, "reference")?;
    let reviewer = assignment(&store, None)?;
    let link = model(&store, &reviewer)?;
    let revise = json!({
        "scope":"assignment","target":reviewer.target,"expected_revision":reviewer.assignment_revision,
        "change":{"action":"revise","terms":{"outcome":"Review Orders","completion":"Report findings",
            "scope":[{"kind":"file","path":"orders.rs"}]}}
    });
    let outcome = store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&revise)?)?,
        &MemoryWriteAuthority::LocalOperator,
        MemoryBudgetLimits::default(),
        10,
    )?;
    let MemoryUpdateOutcome::Changed { revision, .. } = outcome else {
        return Err(io::Error::other("scope revision failed").into());
    };
    let restricted = Reviewer {
        assignment_revision: revision,
        ..reviewer
    };
    let agent = ReviewAuthority::Agent(&restricted);
    let orders = MemoryKey::try_from("orders".to_owned())?;
    for (subject, scope) in [
        (
            &orders,
            json!({"title":"Orders","boundary":{"kind":"component"},
            "evidence":[{"path":"payments.rs","role":"implementation"}]}),
        ),
        (
            &link,
            json!({"title":"Orders calls Payments","boundary":{"kind":"relationship","from":"orders","to":"payments"},
            "evidence":[{"path":"orders.rs","role":"caller"}]}),
        ),
    ] {
        let proposed = serde_json::from_value(scope.clone())?;
        let detail = inspect_review(&store, subject, Some(&proposed), 10)?;
        let edit = request(&detail, "revise", json!({"action":"propose","scope":scope}))?;
        require(
            matches!(
                apply_review(&store, &edit, agent, 10),
                Err(ServiceError::Review(ReviewError::OutsideScope))
            ),
            "proposal escaped its previous or new assignment scope",
        )?;
    }
    let ask = json!({"action":"claim"});
    let claim = request(
        &inspect_review(&store, &link, None, 10)?,
        "broad",
        ask.clone(),
    )?;
    require(
        matches!(
            apply_review(&store, &claim, agent, 10),
            Err(ServiceError::Review(ReviewError::OutsideScope))
        ),
        "partial contract coverage admitted",
    )?;
    let current = change(&store, &orders, agent, "narrow", ask)?;
    require(
        current.state == ReviewState::InReview,
        "authorized file rejected",
    )
}

#[test]
fn steering_requires_current_findings_and_independent_verification() -> Result<(), Box<dyn Error>> {
    check_steering_verification(false)
}

#[test]
fn steering_rejects_later_verification_of_unrelated_evidence() -> Result<(), Box<dyn Error>> {
    check_steering_verification(true)
}

fn check_steering_verification(unrelated: bool) -> Result<(), Box<dyn Error>> {
    use super::steering::{Action, Proposal, record};
    use projectatlas_db::architecture::steering::{Approval, Progress};
    let temp = tempfile::tempdir()?;
    let db = temp.path().join("shop.db");
    let mut store = AtlasStore::open_for_project(&db, temp.path())?;
    publish(&mut store, "before")?;
    let reviewer = assignment(&store, None)?;
    let agent = ReviewAuthority::Agent(&reviewer);
    let operator = ReviewAuthority::Architect;
    let key = model(&store, &reviewer)?;
    let proposal = |detail: ReviewDetail| -> Result<Proposal, Box<dyn Error>> {
        Ok(Proposal {
            subject: key.clone(),
            revision: detail.revision,
            evidence_revision: detail.evidence_revision,
            instruction: "Check both sides before changing the contract"
                .to_owned()
                .try_into()?,
        })
    };
    let id = MemoryKey::try_from("apply-one".to_owned())?;
    let unchecked = proposal(inspect_review(&store, &key, None, 10)?)?;
    require(
        unchecked
            .preview(&store, id.clone(), reviewer.clone(), 10)
            .is_err(),
        "an unchecked proposal became an instruction",
    )?;
    let mut issue = assessment();
    issue["assessment"]["outcome"] =
        json!({"kind":"finding","impact":"high","confidence":"reproduced"});
    let assess = |s: &AtlasStore, name: &str| -> Result<Proposal, Box<dyn Error>> {
        change(
            s,
            &key,
            agent,
            &format!("claim-{name}"),
            json!({"action":"claim"}),
        )?;
        proposal(change(s, &key, agent, name, issue.clone())?)
    };
    let initial = assess(&store, "initial")?;
    let approved = initial.preview(&store, id.clone(), reviewer.clone(), 10)?;
    let mut edited = initial.clone();
    edited.instruction = "A different request".to_owned().try_into()?;
    let other = edited.preview(&store, id, reviewer.clone(), 10)?;
    require(
        other.digest != approved.digest,
        "editing did not affect the authorization",
    )?;
    let commit = |s: &AtlasStore, a: &Approval, actor, action| -> crate::ServiceResult<bool> {
        let tx = s.begin_source_mutation()?;
        let result = record(s, a, actor, action, 10)?;
        tx.commit()?;
        Ok(result.changed)
    };
    require(
        commit(&store, &approved, agent, Action::Approve(&initial)).is_err()
            && commit(&store, &approved, operator, Action::Approve(&initial))?
            && !commit(&store, &approved, operator, Action::Approve(&initial))?
            && commit(&store, &other, operator, Action::Approve(&edited)).is_err()
            && commit(&store, &approved, operator, Action::Claim(&initial)).is_err()
            && commit(&store, &approved, agent, Action::Claim(&edited)).is_err(),
        "operator, agent or payload mismatch",
    )?;
    publish(&mut store, "changed-before-dispatch")?;
    require(
        commit(&store, &approved, agent, Action::Claim(&initial)).is_err()
            && commit(&store, &approved, operator, Action::Cancel)?,
        "an obsolete request could execute or could not be withdrawn",
    )?;
    let next = assess(&store, "current")?;
    let active = next.preview(
        &store,
        "apply-two".to_owned().try_into()?,
        reviewer.clone(),
        10,
    )?;
    commit(&store, &active, operator, Action::Approve(&next))?;
    for action in [
        Action::Claim(&next),
        Action::Receive(&next),
        Action::Acknowledge(&next),
        Action::Start(&next),
    ] {
        require(
            commit(&store, &active, agent, action)?,
            "missing transition",
        )?;
    }
    drop(store);
    let mut store = AtlasStore::open_for_project(&db, temp.path())?;
    require(
        !commit(&store, &active, agent, Action::Start(&next))?
            && commit(&store, &active, operator, Action::Cancel).is_err(),
        "restart allowed a second execution or hid the outcome",
    )?;
    publish(&mut store, "after")?;
    commit(&store, &active, agent, Action::Report)?;
    if unrelated {
        publish(&mut store, "different change")?;
    }
    let updated = assess(&store, "updated")?;
    require(
        commit(
            &store,
            &active,
            ReviewAuthority::Verifier,
            Action::Verify(updated.revision),
        )
        .is_err(),
        "assessment verified the work without checks",
    )?;
    change(
        &store,
        &key,
        operator,
        "accept",
        json!({"action":"decide","disposition":"accept","reason":"Review both endpoints"}),
    )?;
    let verified = change(
        &store,
        &key,
        ReviewAuthority::Verifier,
        "verify-result",
        json!({
            "action":"verify","tests":["orders_test.rs","payments_test.rs"],"passed":true,"summary":"Both endpoints passed"
        }),
    )?;
    let revision = verified.revision;
    if unrelated {
        return require(
            verified.state == ReviewState::Verified
                && commit(
                    &store,
                    &active,
                    ReviewAuthority::Verifier,
                    Action::Verify(revision),
                )
                .is_err(),
            "a passing check on different evidence closed the earlier request",
        );
    }
    require(
        commit(&store, &active, agent, Action::Verify(revision)).is_err()
            && commit(
                &store,
                &active,
                ReviewAuthority::Verifier,
                Action::Verify(revision),
            )?
            && store.latest_steering(&key)?.is_some_and(|r| {
                r.latest()
                    .is_ok_and(|t| t.progress == Progress::Verified { revision })
            }),
        "only a separate passing verification can complete the receipt",
    )?;
    Ok(())
}
