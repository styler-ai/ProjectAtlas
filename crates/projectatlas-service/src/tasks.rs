//! Join only explicit, public assignment references to indexed `OpenSpec` checklists.
//! A checkbox reports work on a task. It cannot certify implementation or close a finding.

use crate::ServiceResult;
use projectatlas_core::{
    NodeKind,
    memory::{
        MemoryAssignmentProjection, MemoryAssignmentSelector, MemoryInitiative, MemoryIssue,
        MemoryKey, MemoryReference, MemoryRevision,
    },
};
use projectatlas_db::AtlasStore;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;
pub mod tracker;

/// One authoritative local item. Identifiers are scoped to a single change.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Task {
    /// Numeric identifier as written in the checklist.
    pub id: String,
    /// Visible single-line label with normalized whitespace.
    pub label: String,
    /// A mark in the local checklist only.
    pub done: bool,
    /// Exact task or whole change from the active assignment.
    pub assigned: bool,
    /// A repository-qualified assignment reference matching the mapped range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<MemoryIssue>,
}

/// Source status is independent of task progress and remote availability.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecklistState {
    /// Assignment and visible task identities match.
    Current,
    /// No current, bounded indexed text was available.
    Unavailable,
    /// The checklist or requested task could not be identified exactly.
    Ambiguous,
    /// Local progress is readable but issue ownership is not established.
    Unmapped,
}

/// One visible checklist total.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Count {
    /// Number of completed items.
    pub done: usize,
    /// Number of items in this scope.
    pub total: usize,
}

/// The current local projection for one assignment and change.
#[derive(Debug, Serialize)]
pub struct Checklist {
    /// Sole `OpenSpec` change for the rows.
    pub change: MemoryKey,
    /// Exact repository-relative source.
    pub path: String,
    /// Whether a local join could be established.
    pub state: ChecklistState,
    /// Explicitly assigned subset.
    pub assigned: Count,
    /// All tasks in this change, independent of tracker mirrors.
    pub overall: Count,
    /// Local rows, never overlaid with remote checkbox values.
    pub rows: Vec<Task>,
}

/// Public references for a single current assignment.
#[derive(Debug, Serialize)]
pub struct TaskBoard {
    /// Assignment owner, including the verified project instance.
    pub target: MemoryAssignmentSelector,
    /// Reassignment makes the old board historical.
    pub revision: MemoryRevision,
    /// Qualified and unqualified explicit references, deduplicated.
    pub issues: Vec<MemoryIssue>,
    /// Active changes named by the assignment.
    pub changes: Vec<Checklist>,
    /// Further references exceed the detail budget.
    pub truncated: bool,
}

/// Collapse repeated references. A whole-change assignment covers each of its tasks.
#[derive(Default)]
struct Sources {
    /// Referenced checklist and explicit task IDs. None includes the whole checklist.
    changes: BTreeMap<MemoryKey, BTreeSet<Option<String>>>,
    /// Keep a bare issue separate from a qualified one.
    issues: Vec<MemoryIssue>,
}

impl Sources {
    /// No tracker or project discovery through arbitrary file contents.
    fn from_assignment(assignment: &MemoryAssignmentProjection) -> Self {
        let mut sources = Self::default();
        match &assignment.initiative {
            Some(MemoryInitiative::Issue { issue }) => sources.issues.push(issue.clone()),
            Some(MemoryInitiative::OpenSpecTask { change, task }) => {
                sources
                    .changes
                    .entry(change.clone())
                    .or_default()
                    .insert(Some(task.as_str().to_owned()));
            }
            None => {}
        }
        for reference in &assignment.scope {
            match reference {
                MemoryReference::Issue { issue } if !sources.issues.contains(issue) => {
                    sources.issues.push(issue.clone());
                }
                MemoryReference::OpenSpec { change, task } => {
                    sources
                        .changes
                        .entry(change.clone())
                        .or_default()
                        .insert(task.as_ref().map(|id| id.as_str().to_owned()));
                }
                _ => {}
            }
        }
        sources
    }
}

/// Read from one pinned publication. Never follow a live path supplied by a tracker.
fn indexed(store: &AtlasStore, path: &str) -> ServiceResult<Option<String>> {
    let Some(node) = store.load_node_by_path(path)?.map(|row| row.node) else {
        return Ok(None);
    };
    if node.kind != NodeKind::File
        || !matches!(node.size_bytes, Some(1..=262_144))
        || node.content_hash.is_none()
    {
        return Ok(None);
    }
    Ok(store
        .load_file_text(path)?
        .filter(|file| {
            file.content_hash == node.content_hash
                && file.byte_count == file.content.len()
                && file.byte_count <= 262_144
        })
        .map(|file| file.content))
}

/// Exclude comments and fenced or indented examples before checking ownership.
fn visible_lines(markdown: &str) -> String {
    let mut visible = String::new();
    let mut tail = markdown;
    while let Some((before, comment)) = tail.split_once("<!--") {
        visible.push_str(before);
        tail = comment.split_once("-->").map_or("", |(_, rest)| rest);
    }
    visible.push_str(tail);
    let mut fence: Option<(char, usize)> = None;
    let mut result = String::new();
    for line in visible.lines() {
        let text = line.trim_start_matches(' ');
        if line.len() - text.len() > 3 || text.starts_with('\t') {
            continue;
        }
        if let Some(ch @ ('`' | '~')) = text.chars().next() {
            let length = text.chars().take_while(|c| *c == ch).count();
            if length >= 3 {
                if let Some((marker, min)) = fence {
                    if ch == marker && length >= min && text[length..].trim().is_empty() {
                        fence = None;
                    }
                } else {
                    fence = Some((ch, length));
                }
                continue;
            }
        }
        if fence.is_some() {
            continue;
        }
        result.push_str(line);
        result.push('\n');
    }
    result
}

/// An issue can contain other numbered checklists, outside the implementation section.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|&ch| ch == '#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(char::is_whitespace))
        .then(|| (level, line[level..].trim()))
}

/// Split the visible mark from the label without interpreting examples as status.
fn checkbox(line: &str) -> Option<(bool, &str)> {
    let rest = line
        .trim_start_matches(' ')
        .strip_prefix(['-', '+', '*'])?
        .strip_prefix(char::is_whitespace)?;
    let (mark, label) = rest.trim_start().strip_prefix('[')?.split_once(']')?;
    (matches!(mark, " " | "x" | "X") && label.starts_with(char::is_whitespace))
        .then_some((mark != " ", label))
}

/// Follow the same numbered subsection boundaries as the repository checklist gate.
fn implementation<'a>(lines: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let mut section = None;
    for (i, line) in lines.iter().enumerate() {
        let Some((level, title)) = heading(line) else {
            continue;
        };
        match title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
            .as_str()
        {
            "openspec tasks" | "openspec task checklist" => return None,
            "implementation tasks" => {
                if section.is_some() {
                    return None;
                }
                section = Some((i + 1, level));
            }
            _ => {}
        }
    }
    let (start, depth) = section?;
    for (offset, line) in lines[start..].iter().enumerate() {
        let Some((level, title)) = heading(line) else {
            continue;
        };
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if level > depth && !title.eq_ignore_ascii_case("Acceptance and Review Tasks") {
            continue;
        }
        let index = start + offset;
        if let Some((prefix, _)) = title.split_once(". ").filter(|(id, _)| numeric(id)) {
            let owned = lines[index + 1..]
                .iter()
                .take_while(|line| heading(line).is_none_or(|(next, _)| next > level))
                .filter_map(|line| checkbox(line))
                .filter_map(|(_, label)| label.split_whitespace().next())
                .any(|id| {
                    numeric(id)
                        && (id == prefix
                            || id
                                .strip_prefix(prefix)
                                .is_some_and(|suffix| suffix.starts_with('.')))
                });
            if owned {
                continue;
            }
        }
        return Some(&lines[start..index]);
    }
    Some(&lines[start..])
}

/// Parse visible numbered rows in order. Never guess which duplicate identity won.
fn tasks(markdown: &str, mirror: bool) -> Option<Vec<Task>> {
    let text = visible_lines(markdown);
    let lines = text.lines().collect::<Vec<_>>();
    let selected = if mirror {
        implementation(&lines)?
    } else {
        &lines
    };
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for (done, label) in selected.iter().filter_map(|line| checkbox(line)) {
        let mut words = label.split_whitespace();
        let id = words.next()?;
        let label = words.collect::<Vec<_>>().join(" ");
        if !numeric(id)
            || id.len() > 64
            || !seen.insert(id.to_owned())
            || label.is_empty()
            || label.len() > 4096
            || rows.len() >= 512
        {
            return None;
        }
        rows.push(Task {
            id: id.to_owned(),
            label,
            done,
            assigned: false,
            issue: None,
        });
    }
    (!rows.is_empty()).then_some(rows)
}

/// Only visible, unique task rows count. No other byte, including a link, may change.
fn marks_only(before: &str, after: &str) -> bool {
    if before.len() != after.len() || before == after {
        return false;
    }
    let (Some(old), Some(new)) = (tasks(before, false), tasks(after, false)) else {
        return false;
    };
    if old.len() != new.len() {
        return false;
    }
    let edits = old
        .iter()
        .zip(new)
        .filter(|(a, b)| a.done != b.done)
        .count();
    let mut differences = 0;
    for (a, b) in before
        .split_inclusive('\n')
        .zip(after.split_inclusive('\n'))
    {
        if a == b {
            continue;
        }
        let (Some((was, left)), Some((is, right))) = (checkbox(a), checkbox(b)) else {
            return false;
        };
        if was == is
            || left != right
            || a.len() != b.len()
            || a.bytes().zip(b.bytes()).filter(|(x, y)| x != y).count() != 1
        {
            return false;
        }
        differences += 1;
    }
    differences == edits
}

/// Decide whether a single staged file updates progress independently of architecture.
///
/// # Errors
/// Fails if the existing indexed text or review references cannot be read.
pub fn isolated_progress_edit(
    store: &AtlasStore,
    file: &projectatlas_db::IndexedFileText,
) -> ServiceResult<bool> {
    let Some(change) = file
        .path
        .strip_prefix("openspec/changes/")
        .and_then(|path| path.strip_suffix("/tasks.md"))
    else {
        return Ok(false);
    };
    if change.is_empty() || change.contains('/') || file.content.len() > 262_144 {
        return Ok(false);
    }
    Ok(
        indexed(store, &file.path)?.is_some_and(|before| marks_only(&before, &file.content))
            && !store.has_review_connections(&file.path)?,
    )
}

/// `IssueOps` also supports numeric IDs outside the narrower assignment ID grammar.
fn numeric(id: &str) -> bool {
    id.split('.')
        .all(|segment| !segment.is_empty() && segment.bytes().all(|ch| ch.is_ascii_digit()))
}

/// Repository qualification is explicit, never inferred from an issue number.
#[derive(Deserialize)]
struct Mapping {
    /// Versioned owner slice format.
    schema_version: u8,
    /// Optional for ordinary `IssueOps`. Without it no remote issue can be joined.
    repository: projectatlas_core::memory::MemoryIssueRepository,
    /// Only unique, non-overlapping ownership can be displayed as current.
    #[serde(deserialize_with = "unique_changes")]
    changes: BTreeMap<String, Ownership>,
}

/// Checked by the same two representations as the version-two issue map.
#[derive(Deserialize)]
#[serde(untagged)]
enum Ownership {
    /// One issue owns the entire checklist.
    Whole(std::num::NonZeroU32),
    /// Multiple contiguous task ranges.
    Ranges {
        /// Missing means the original checklist format.
        #[serde(default)]
        contract: Contract,
        /// Must match the first interval.
        primary_issue: std::num::NonZeroU32,
        /// In checklist order.
        owners: Vec<Range>,
    },
}

/// Reject unsupported formats instead of inferring their meaning.
#[derive(Default, Deserialize)]
enum Contract {
    /// The published numbered checklist.
    #[default]
    #[serde(rename = "checklist-v1")]
    Checklist,
}

/// Inclusive task interval owned by one tracker issue.
#[derive(Deserialize)]
struct Range {
    /// Issue number in the current repository.
    issue: std::num::NonZeroU32,
    /// First included local ID.
    first_task: String,
    /// Last included local ID.
    last_task: String,
}

/// A normal map decoder overwrites repeated keys. Reject collisions before insertion.
fn unique_changes<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<String, Ownership>, D::Error> {
    use serde::de::{Error, MapAccess, Visitor};
    /// Validate change keys and reverse issue ownership in the same pass.
    struct Changes;
    impl<'de> Visitor<'de> for Changes {
        type Value = BTreeMap<String, Ownership>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("one change per issue")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
            let mut ids = BTreeSet::new();
            let mut changes = BTreeMap::new();
            while let Some((name, owner)) = entries.next_entry::<String, Ownership>()? {
                let unique = match &owner {
                    Ownership::Whole(issue) => ids.insert(*issue),
                    Ownership::Ranges {
                        contract: Contract::Checklist,
                        primary_issue,
                        owners,
                    } => {
                        owners
                            .first()
                            .is_some_and(|range| range.issue == *primary_issue)
                            && owners.iter().all(|range| ids.insert(range.issue))
                    }
                };
                if !unique || changes.insert(name, owner).is_some() {
                    return Err(A::Error::custom("ambiguous task ownership"));
                }
            }
            Ok(changes)
        }
    }
    input.deserialize_map(Changes)
}

/// Accept only a single owner or exact contiguous ranges covering the whole checklist.
fn owners(value: &Ownership, rows: &[Task]) -> Option<Vec<u32>> {
    let ranges = match value {
        Ownership::Whole(issue) => return Some(vec![issue.get(); rows.len()]),
        Ownership::Ranges { owners, .. } => owners,
    };
    let mut numbers = Vec::new();
    for range in ranges {
        let remaining = rows.get(numbers.len()..)?;
        if remaining.first()?.id != range.first_task {
            return None;
        }
        let count = remaining.iter().position(|row| row.id == range.last_task)? + 1;
        numbers.extend(std::iter::repeat_n(range.issue.get(), count));
    }
    (rows.len() == numbers.len()).then_some(numbers)
}

impl Checklist {
    /// Keep local status available when no issue or only an ambiguous tracker is known.
    fn reconcile(
        &mut self,
        ids: &BTreeSet<Option<String>>,
        mapping: Option<&Mapping>,
        issues: &[MemoryIssue],
    ) {
        let numbers = mapping
            .and_then(|m| m.changes.get(self.change.as_str()))
            .and_then(|value| owners(value, &self.rows));
        self.state = if numbers.is_some() {
            ChecklistState::Current
        } else {
            ChecklistState::Unmapped
        };
        for (index, row) in self.rows.iter_mut().enumerate() {
            row.assigned = ids.contains(&None) || ids.contains(&Some(row.id.clone()));
            self.overall.total += 1;
            self.overall.done += usize::from(row.done);
            if row.assigned {
                self.assigned.total += 1;
                self.assigned.done += usize::from(row.done);
            }
            if let Some(number) = numbers.as_ref().map(|values| values[index])
                && let Some(map) = mapping
            {
                row.issue = issues
                    .iter()
                    .find(|issue| {
                        issue.number.get() == number
                            && issue.repository.as_ref() == Some(&map.repository)
                    })
                    .cloned();
            }
        }
        if self.rows.iter().all(|row| row.issue.is_none()) {
            self.state = ChecklistState::Unmapped;
        }
        if ids
            .iter()
            .flatten()
            .any(|id| !self.rows.iter().any(|row| row.id == *id))
        {
            self.state = ChecklistState::Ambiguous;
        }
    }
}

impl TaskBoard {
    /// Reserve room for the assignment and other Center details. Keep assigned rows
    /// across all changes before spending remaining bytes on neighboring tasks.
    fn bound_rows(&mut self) -> ServiceResult<()> {
        let mut bytes = 128 * 1024_usize;
        let mut left = 256_usize;
        for assigned in [true, false] {
            for list in &mut self.changes {
                let mut retained = Vec::with_capacity(list.rows.len());
                for row in std::mem::take(&mut list.rows) {
                    if row.assigned == assigned {
                        let size = serde_json::to_vec(&row)?.len() + 1;
                        if left == 0 || size > bytes {
                            self.truncated = true;
                            continue;
                        }
                        bytes -= size;
                        left -= 1;
                    }
                    retained.push(row);
                }
                list.rows = retained;
            }
        }
        Ok(())
    }
}

/// Read the public assignment and reconcile only its explicitly named task sources.
/// The caller provides a current, checkout-verified publication.
///
/// # Errors
/// Returns stale assignment, invalid project or storage failures. Source ambiguity
/// is displayed separately from missing assignment authority.
pub fn assignment_tasks(
    store: &AtlasStore,
    target: &MemoryAssignmentSelector,
    revision: MemoryRevision,
) -> ServiceResult<TaskBoard> {
    crate::with_index_read_snapshot(store, || {
        let sources =
            Sources::from_assignment(&store.active_assignment_projection(target, revision)?);
        let mapping = if sources.changes.is_empty() {
            None
        } else {
            indexed(store, "openspec/issue-map.json")?
                .and_then(|text| serde_json::from_str::<Mapping>(&text).ok())
                .filter(|map| map.schema_version == 2)
        };
        let mut board = TaskBoard {
            target: target.clone(),
            revision,
            issues: sources.issues,
            changes: Vec::new(),
            truncated: false,
        };
        for (change, ids) in sources.changes {
            if board.changes.len() == 8 {
                board.truncated = true;
                break;
            }
            let path = format!("openspec/changes/{}/tasks.md", change.as_str());
            let mut list = Checklist {
                change,
                path,
                state: ChecklistState::Unavailable,
                assigned: Count::default(),
                overall: Count::default(),
                rows: Vec::new(),
            };
            if let Some(text) = indexed(store, &list.path)? {
                if let Some(rows) = tasks(&text, false) {
                    list.rows = rows;
                    list.reconcile(&ids, mapping.as_ref(), &board.issues);
                } else {
                    list.state = ChecklistState::Ambiguous;
                }
            }
            board.changes.push(list);
        }
        board.bound_rows()?;
        Ok(board)
    })
}
