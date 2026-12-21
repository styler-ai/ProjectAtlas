//! Exercise public progress, scoped owner ranges and visible task identity.
use super::{ChecklistState, Mapping, assignment_tasks, owners, tasks};
use crate::tests::test_node;
use projectatlas_core::memory::{
    MemoryAssignmentSelector, MemoryBudgetLimits, MemoryUpdateOutcome, decode_memory_request,
};
use projectatlas_db::{AtlasStore, IndexedFileText, MemoryWriteAuthority};
use serde_json::json;
use std::{error::Error, io};

/// Hidden prose and example tasks never provide project status.
const CHECKLIST: &str = "## 1. Intent
<!-- - [ ] 9.1 Retired -->
- [x] 1.1 Model
~~~md
- [ ] 9.2 Example
~~~
    - [x] 9.3 Example
## 2. Delivery
* [ ] 2.1 Publish
+ [X] 2.2 Verify
";

#[test]
fn checkmarks_cannot_hide_source_or_example_edits() {
    let after = CHECKLIST.replace("[ ] 2.1", "[x] 2.1");
    assert!(super::marks_only(CHECKLIST, &after));
    for edit in [
        after.replace("Model", "Other"),
        after.replace("9.1", "9.8"),
        after.replace("[ ] 9.2", "[x] 9.2"),
        after.replace("Publish", "[Publish](spec.md)"),
        after.replace("2.2", "2.1"),
        after.replace("* [x]", "- [x]"),
    ] {
        assert!(!super::marks_only(CHECKLIST, &edit));
    }
}

#[test]
fn visible_rows_have_exact_ranges_and_mirror_boundaries() -> Result<(), Box<dyn Error>> {
    let rows = tasks(CHECKLIST, false).ok_or(io::Error::other("checklist missing"))?;
    let issue = format!(
        "## Why\n- [ ] 8.1 Ignore\n## Implementation Tasks\n{CHECKLIST}\n## Acceptance and Review Tasks\n- [ ] Approval"
    );
    if rows.len() != 3
        || tasks(&issue, true).as_ref() != Some(&rows)
        || tasks(&issue.repeat(2), true).is_some()
        || tasks(&CHECKLIST.repeat(2), false).is_some()
    {
        return Err(
            io::Error::other("hidden, duplicate or unrelated tasks changed the mirror").into(),
        );
    }
    let boundary =
        format!("## Implementation Tasks\n{CHECKLIST}## 9. Unrelated\n- [ ] 3.1 External");
    if tasks(&boundary, true).as_ref() != Some(&rows)
        || tasks(&format!("{issue}\n## OpenSpec Tasks"), true).is_some()
    {
        return Err(io::Error::other("unrelated subsection or legacy checklist joined").into());
    }
    let mut map = json!({"primary_issue":9,"owners":[
        {"issue":9,"first_task":"1.1","last_task":"1.1"},
        {"issue":10,"first_task":"2.1","last_task":"2.2"}]});
    let parse = |value: &serde_json::Value| {
        serde_json::from_value(value.clone())
            .ok()
            .and_then(|owner| owners(&owner, &rows))
    };
    let valid = parse(&map);
    map["owners"][1]["first_task"] = json!("2.2");
    if valid != Some(vec![9, 10, 10])
        || parse(&map).is_some()
        || parse(&json!(0)).is_some()
        || parse(&json!(42)) != Some(vec![42; 3])
    {
        return Err(io::Error::other("invalid ownership range").into());
    }
    Ok(())
}

#[test]
fn only_current_public_assignment_selects_checklist_and_issue() -> Result<(), Box<dyn Error>> {
    let root = tempfile::tempdir()?;
    let mut store = AtlasStore::open_for_project(&root.path().join("tasks.db"), root.path())?;
    let project = store.captured_project_binding()?.project_instance_id;
    let mut write = store.begin_index_publication("tasks")?;
    for (path, text) in [
        (
            "openspec/issue-map.json",
            r#"{"schema_version":2,"repository":{"owner":"demo","name":"shop"},"changes":{"shop":41}}"#,
        ),
        ("openspec/changes/shop/tasks.md", CHECKLIST),
    ] {
        let hash = blake3::hash(text.as_bytes()).to_hex().to_string();
        let mut node = test_node(path, &hash);
        node.size_bytes = Some(u64::try_from(text.len())?);
        write.upsert_scan_node_batch(&[node])?;
        write.replace_file_texts_for_paths(
            &[path.to_owned()],
            [&IndexedFileText {
                path: path.to_owned(),
                content_hash: Some(hash),
                byte_count: text.len(),
                line_count: text.lines().count(),
                content: text.to_owned(),
            }],
        )?;
    }
    write.replace_repository_graph(project, &[], &[], &[], &[])?;
    write.complete()?;
    let target: MemoryAssignmentSelector = serde_json::from_value(
        json!({"project_instance":project,"agent_instance":"orders","assignment":"1-delivery"}),
    )?;
    let issue =
        json!({"kind":"issue","issue":{"repository":{"owner":"demo","name":"shop"},"number":41}});
    let input = json!({"scope":"assignment","target":target,"expected_revision":"0",
        "change":{"action":"admit","terms":{"outcome":"Publish","completion":"Check both services",
        "constraints":"private note","initiative":{"kind":"open_spec_task","change":"shop","task":"2.1"},
        "scope":[issue,{"kind":"open_spec","change":"shop","task":"2.1"}]}}});
    let MemoryUpdateOutcome::Changed { revision, .. } = store.apply_memory_update(
        decode_memory_request(&serde_json::to_vec(&input)?)?,
        &MemoryWriteAuthority::LocalOperator,
        MemoryBudgetLimits::default(),
        10,
    )?
    else {
        return Err(io::Error::other("assignment missing").into());
    };
    let mut board = assignment_tasks(&store, &target, revision)?;
    let [list] = board.changes.as_slice() else {
        return Err(io::Error::other("missing change").into());
    };
    if list.state != ChecklistState::Current
        || board.issues.len() != 1
        || (
            list.overall.done,
            list.overall.total,
            list.assigned.done,
            list.assigned.total,
        ) != (2, 3, 0, 1)
        || list
            .rows
            .iter()
            .any(|row| row.issue.as_ref() != board.issues.first())
    {
        return Err(io::Error::other("incorrect assignment coverage or ownership").into());
    }
    if serde_json::to_string(&board)?.contains("private note")
        || assignment_tasks(&store, &target, revision.next()?).is_ok()
    {
        return Err(io::Error::other("leaked private or outdated assignment").into());
    }
    exercise_tracker(&mut board)
}

/// A read-only subscriber keeps the last successful mirror through transient failures.
fn exercise_tracker(board: &mut super::TaskBoard) -> Result<(), Box<dyn Error>> {
    use super::tracker::{Availability, IssueState, Mirror, Reply, Tracker};
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let at = |seconds| now + Duration::from_secs(seconds);
    let issue = board
        .issues
        .first()
        .ok_or(io::Error::other("missing issue"))?;
    let mut unqualified = issue.clone();
    unqualified.repository = None;
    if Tracker::new(unqualified).is_some() {
        return Err(io::Error::other("bare number authorized a tracker").into());
    }
    let mut tracker = Tracker::new(issue.clone()).ok_or(io::Error::other("missing repository"))?;
    let mut stalled = Tracker::new(issue.clone()).ok_or(io::Error::other("missing repository"))?;
    let dropped = stalled
        .begin(now, false)
        .ok_or(io::Error::other("missing reservation"))?;
    stalled.cancel();
    let replacement = stalled
        .begin(now, false)
        .ok_or(io::Error::other("reader blocked"))?;
    if stalled.finish(dropped.attempt, now, 0, Reply::Denied)
        || stalled.revision(at(14)) != dropped.attempt
        || stalled.revision(at(15)) != replacement.attempt
        || !stalled
            .status(at(15), board)
            .is_some_and(|s| s.availability == Availability::Offline)
        || stalled.begin(at(74), true).is_some()
        || stalled.begin(at(75), false).is_none()
    {
        return Err(io::Error::other("abandoned request blocked or leaked a reservation").into());
    }
    let first = tracker
        .begin(now, false)
        .ok_or(io::Error::other("no initial fetch"))?;
    let reply = Reply::Issue {
        state: IssueState::Open,
        etag: Some("W/\"1\"".to_owned()),
        retry_after: Some(60),
        body: format!("## Implementation Tasks\n{CHECKLIST}"),
    };
    if tracker.begin(now, true).is_some()
        || !tracker.finish(first.attempt, now, 1, reply)
        || tracker.begin(at(59), true).is_some()
        || !tracker
            .status(now, board)
            .is_some_and(|s| s.mirror == Mirror::Matches && s.checked_at == Some(1))
    {
        return Err(io::Error::other("duplicate fetch or divergent first mirror").into());
    }
    let next = tracker
        .begin(at(60), false)
        .ok_or(io::Error::other("no scheduled check"))?;
    if next.etag.as_deref() != Some("W/\"1\"")
        || tracker.finish(first.attempt, at(60), 61, Reply::Denied)
        || !tracker.finish(
            next.attempt,
            at(60),
            61,
            Reply::Unchanged { retry_after: None },
        )
    {
        return Err(io::Error::other("late delivery or missing conditional read").into());
    }
    let row = board
        .changes
        .first_mut()
        .and_then(|list| list.rows.first_mut())
        .ok_or(io::Error::other("missing row"))?;
    row.done = false;
    let mut seconds = 61;
    for delay in [60, 120, 240, 300, 720] {
        let start = at(seconds);
        let request = tracker
            .begin(start, true)
            .ok_or(io::Error::other("refresh refused"))?;
        let reply = Reply::Unavailable {
            retry_after: (delay == 720).then_some(720),
        };
        if !tracker.finish(request.attempt, start, seconds + 1, reply)
            || tracker.begin(at(seconds + delay - 1), true).is_some()
            || !tracker.status(start, board).is_some_and(|s| {
                s.availability == Availability::Offline
                    && s.mirror == Mirror::Conflict
                    && s.checked_at == Some(61)
                    && s.retry_in == delay
            })
        {
            return Err(io::Error::other("backoff lost local change or remote history").into());
        }
        seconds += delay;
    }
    let retry = tracker
        .begin(at(seconds), false)
        .ok_or(io::Error::other("recovery blocked"))?;
    if !tracker.finish(
        retry.attempt,
        at(seconds),
        seconds,
        Reply::Issue {
            state: IssueState::Closed,
            etag: None,
            retry_after: None,
            body: CHECKLIST.to_owned(),
        },
    ) || !tracker.status(at(seconds), board).is_some_and(|s| {
        s.availability == Availability::Current
            && s.state == Some(IssueState::Closed)
            && s.mirror == Mirror::Unknown
    }) {
        return Err(io::Error::other("closed issue changed the checklist").into());
    }
    let last = tracker
        .begin(at(seconds), true)
        .ok_or(io::Error::other("denial check blocked"))?;
    if !tracker.finish(last.attempt, at(seconds), seconds, Reply::Denied)
        || tracker.begin(at(seconds + 600), true).is_some()
        || !tracker.status(at(seconds), board).is_some_and(|s| {
            s.availability == Availability::Denied && s.state.is_none() && s.checked_at.is_none()
        })
    {
        return Err(io::Error::other("access refusal leaked issue state").into());
    }
    Ok(())
}

#[test]
fn duplicate_identifiers_cannot_choose_a_tracker_issue() {
    for changes in [
        r#""shop":41,"shop":42"#,
        r#""shop":41,"other":41"#,
        r#""shop":{"primary_issue":42,"owners":[{"issue":41,"issue":42,"first_task":"1.1","last_task":"2.2"}]}"#,
        r#""shop":{"primary_issue":41,"owners":[{"issue":41,"first_task":"1.1","last_task":"1.1"},{"issue":41,"first_task":"2.1","last_task":"2.2"}]}"#,
    ] {
        let text = format!(
            r#"{{"schema_version":2,"repository":{{"owner":"demo","name":"shop"}},"changes":{{{changes}}}}}"#
        );
        assert!(serde_json::from_str::<Mapping>(&text).is_err());
    }
}

#[test]
fn cross_repository_numbers_and_large_checklists_preserve_assignment_scope()
-> Result<(), Box<dyn Error>> {
    use super::{Checklist, Count, Task, TaskBoard};
    let mapping: Mapping = serde_json::from_value(
        json!({"schema_version":2,"repository":{"owner":"demo","name":"shop"},"changes":{"orders":41,"payments":42}}),
    )?;
    let foreign =
        serde_json::from_value(json!({"number":41,"repository":{"owner":"other","name":"shop"}}))?;
    let mut board = TaskBoard {
        target: serde_json::from_value(
            json!({"project_instance":"0123456789abcdef0123456789abcdef","agent_instance":"orders","assignment":"1-shop"}),
        )?,
        revision: projectatlas_core::memory::MemoryRevision::default(),
        issues: vec![foreign],
        changes: Vec::new(),
        truncated: false,
    };
    for name in ["orders", "payments"] {
        let mut list = Checklist {
            change: name.to_owned().try_into()?,
            path: format!("openspec/changes/{name}/tasks.md"),
            state: ChecklistState::Current,
            assigned: Count::default(),
            overall: Count::default(),
            rows: (0..48)
                .map(|id| Task {
                    id: format!("1.{id}"),
                    label: "\"".repeat(4096),
                    done: id < 10,
                    assigned: false,
                    issue: None,
                })
                .collect(),
        };
        list.reconcile(
            &[Some("1.47".to_owned())].into(),
            Some(&mapping),
            &board.issues,
        );
        board.changes.push(list);
    }
    board.bound_rows()?;
    if !board.truncated
        || serde_json::to_vec(&board)?.len() > 160 * 1024
        || board.changes.iter().any(|list| {
            list.state != ChecklistState::Unmapped
                || list.rows.iter().any(|row| row.issue.is_some())
                || !list.rows.iter().any(|row| row.assigned && row.id == "1.47")
                || list.assigned.total != 1
                || list.overall.total != 48
                || list.overall.done != 10
        })
    {
        return Err(io::Error::other(
            "foreign issue joined or assigned progress lost under budget",
        )
        .into());
    }
    Ok(())
}
