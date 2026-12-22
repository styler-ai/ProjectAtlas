//! Resolve agent proposals and a repository-owned catalog against one accepted graph.

mod platform;

use crate::{
    AtlasStore, CliError, IndexWorkControl, read_indexed_file_content, validated_indexed_file_key,
};
use projectatlas_core::{
    architecture::Boundary,
    memory::{MemoryKey, MemoryRevision},
};
use projectatlas_db::{SymbolBatchRead, SymbolBatchReadBudget};
use projectatlas_service::architecture::{
    ReviewSelection, ReviewState, ReviewSummary, review_page,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Only one conventional file is consulted in each private checkout.
const CATALOG: &str = "atlas.architecture.json";

/// Authored data cannot supply a resolved status or evidence revision.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    /// Closed catalog format version.
    version: u8,
    /// Stable ID of the entry diagram.
    root_view: String,
    /// Bounded, locally linked diagrams.
    views: Vec<View>,
}

/// Sequence diagrams use ordered elements and edges for participants and messages.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct View {
    /// Stable identifier within the parent scope.
    id: String,
    /// Typed role in this view or selector.
    kind: String,
    /// Display name of this diagram.
    title: String,
    /// Optional authored rationale, separate from verified source facts.
    explanation: Option<Explanation>,
    /// Authored nodes or sequence participants.
    elements: Vec<Element>,
    /// Directed links in authored order.
    edges: Vec<Edge>,
}

/// Evidence links stay local unless a reader explicitly opens a pinned GitHub version.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Explanation {
    /// Why the diagram exists.
    purpose: String,
    /// Ownership boundary.
    responsibility: String,
    /// Documented tradeoff or design rationale.
    decision: Option<String>,
    /// Optional exact local specification path.
    specification: Option<String>,
    /// Explicit GitHub owner/repository and immutable commit.
    github: Option<Version>,
    /// Local specification read from this same publication.
    #[serde(skip_deserializing)]
    binding: Value,
}

/// The browser constructs an HTTPS link only to this exact public host.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Version {
    /// Owner and repository separated by one slash.
    repository: String,
    /// Full commit identifier.
    commit: String,
}

/// References are always local IDs, never executable links.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Edge {
    /// Origin element ID.
    from: String,
    /// Destination element ID.
    to: String,
    #[serde(default)]
    /// Inert display text.
    label: String,
    #[serde(default)]
    /// Typed role in this view or selector.
    kind: String,
    /// Optional destination in this catalog.
    opens_view: Option<String>,
    /// Explicit source or document reference.
    source: Option<Selector>,
    #[serde(skip_deserializing)]
    /// Computed evidence from this checkout only.
    binding: Value,
    /// Only persisted proposals can supply a review target.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    review: Option<ReviewLink>,
}

/// Class members remain authored descriptions, independent of symbol evidence.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Element {
    /// Stable identifier within the parent scope.
    id: String,
    /// Inert display text.
    label: String,
    #[serde(default)]
    /// Typed role in this view or selector.
    kind: String,
    #[serde(default)]
    /// Authored UML attributes.
    fields: Vec<String>,
    #[serde(default)]
    /// Authored UML operations.
    methods: Vec<String>,
    /// Optional destination in this catalog.
    opens_view: Option<String>,
    /// Explicit source or document reference.
    source: Option<Selector>,
    #[serde(skip_deserializing)]
    /// Computed evidence from this checkout only.
    binding: Value,
    /// Only persisted proposals can supply a review target.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    review: Option<ReviewLink>,
}

/// Never guess a symbol when a path contains several declarations.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Selector {
    /// Exact indexed repository key.
    path: String,
    /// Static infrastructure identity in a Platform view.
    resource: Option<String>,
    /// Optional declaration name.
    symbol: Option<String>,
    /// Typed role in this view or selector.
    kind: Option<String>,
}

/// One unambiguous element in a specific diagram.
#[derive(Serialize)]
pub(super) struct Target<'a> {
    /// Local view ID, never a display label.
    pub(super) view: &'a str,
    /// ID scoped to this view.
    pub(super) node: &'a str,
    /// Memory recovery may link to the same verified specification.
    #[serde(skip)]
    pub(super) specification: Option<&'a str>,
}

/// Resolve host focus and memory references by the same source identity.
/// Repeated elements make that view ambiguous without hiding other views.
pub(super) fn locate<'a>(
    views: &'a [Value],
    path: &str,
    symbol: Option<&str>,
) -> (Vec<Target<'a>>, bool) {
    let mut ambiguous = false;
    let targets = views
        .iter()
        .filter_map(|view| {
            let mut elements = view["elements"].as_array()?.iter().filter(|node| {
                let source = &node["source"];
                if source["path"] != path
                    || !source["resource"].is_null()
                    || source["symbol"].as_str() != symbol
                {
                    return false;
                }
                let binding = &node["binding"];
                if symbol.is_some() {
                    ambiguous |=
                        binding["status"] == "Ambiguous symbol" || binding["unique"] == false;
                    binding["status"] == "Verified declaration" && binding["unique"] == true
                } else {
                    binding["status"] == "Verified file"
                }
            });
            let element = elements.next()?;
            if elements.next().is_some() {
                ambiguous = true;
                return None;
            }
            let explanation = &view["explanation"];
            Some(Target {
                view: view["id"].as_str()?,
                node: element["id"].as_str()?,
                specification: explanation["specification"]
                    .as_str()
                    .filter(|_| explanation["binding"]["status"] == "Verified file"),
            })
        })
        .collect();
    (targets, ambiguous)
}

/// Validate names independently of user-facing labels.
fn identifier(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

impl Catalog {
    /// All references must stay inside the bounded catalog.
    fn valid(&self) -> bool {
        let views: BTreeSet<_> = self.views.iter().map(|v| &v.id).collect();
        let link = |id: &Option<String>| id.as_ref().is_none_or(|v| views.contains(v));
        self.version == 1
            && views.contains(&self.root_view)
            && views.len() == self.views.len()
            && views.len() <= 16
            && self.views.iter().all(|view| {
                let ids: BTreeSet<_> = view.elements.iter().map(|e| &e.id).collect();
                identifier(&view.id)
                    && matches!(
                        view.kind.as_str(),
                        "system" | "landscape" | "flow" | "sequence" | "class" | "platform"
                    )
                    && view.explanation.as_ref().is_none_or(|e| {
                        e.purpose.len() <= 512
                            && e.responsibility.len() <= 512
                            && e.decision.as_ref().is_none_or(|v| v.len() <= 1024)
                            && e.github.as_ref().is_none_or(|v| {
                                v.repository.split_once('/').is_some_and(|(owner, repo)| {
                                    identifier(owner)
                                        && identifier(repo)
                                        && !matches!(owner, "." | "..")
                                        && !matches!(repo, "." | "..")
                                }) && v.commit.len() == 40
                                    && v.commit.bytes().all(|b| b.is_ascii_hexdigit())
                            })
                    })
                    && (1..=50).contains(&ids.len())
                    && ids.len() == view.elements.len()
                    && view.edges.len() <= 100
                    && view
                        .elements
                        .iter()
                        .all(|e| identifier(&e.id) && link(&e.opens_view) && e.label.len() <= 256)
                    && view.edges.iter().all(|e| {
                        ids.contains(&e.from)
                            && ids.contains(&e.to)
                            && link(&e.opens_view)
                            && e.label.len() <= 256
                    })
            })
    }
}

/// A label and an address for detail. Do not copy assessment text to every tab.
#[derive(Serialize)]
struct ReviewLink {
    /// Stable subject identity, including on edges.
    subject: String,
    /// Expected revision when opening the inspector.
    revision: MemoryRevision,
    /// Current interpretation status, independent of file binding.
    state: ReviewState,
    /// Offer review only for a current concern, never a generic diagram card.
    can_apply: bool,
    /// Only an explicit component boundary can establish hierarchy.
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<MemoryKey>,
    /// Drawing row for a directed proposal. Independent of component containment.
    #[serde(skip_serializing_if = "Option::is_none")]
    layer: Option<usize>,
}

impl From<&ReviewSummary> for ReviewLink {
    fn from(row: &ReviewSummary) -> Self {
        Self {
            subject: row.subject.as_str().to_owned(),
            revision: row.revision,
            state: row.state,
            can_apply: row.can_apply,
            parent: match &row.boundary {
                Boundary::Component { parent } => parent.clone(),
                Boundary::Relationship { .. } => None,
            },
            layer: None,
        }
    }
}

/// Only absence is a normal first-use state.
const NO_CATALOG: &str = "No indexed catalog";

/// Optional diagrams remain available even when a review supersedes the default view.
fn authored(store: &AtlasStore) -> Result<(Option<Catalog>, &'static str), CliError> {
    let Some(node) = store.load_node_by_path(CATALOG)? else {
        return Ok((None, NO_CATALOG));
    };
    if !matches!(node.node.size_bytes, Some(1..=131_072)) {
        return Ok((None, "Catalog size limit"));
    }
    let key = validated_indexed_file_key(store, Path::new(CATALOG))?;
    let text = read_indexed_file_content(store, &key)?;
    Ok((
        serde_json::from_str::<Catalog>(&text)
            .ok()
            .filter(Catalog::valid),
        "Invalid catalog",
    ))
}

/// Project explicit boundaries only. Code proximity and labels never create links.
fn proposed_view<'a>(subjects: impl IntoIterator<Item = &'a ReviewSummary>) -> View {
    let mut view = View {
        id: "review:model".into(),
        kind: "components".into(),
        title: "Proposed components".into(),
        explanation: None,
        elements: Vec::new(),
        edges: Vec::new(),
    };
    for row in subjects {
        let source = Some(Selector {
            path: row.source.path().as_str().to_owned(),
            resource: None,
            symbol: None,
            kind: None,
        });
        let label = row.title.as_str().to_owned();
        let review = Some(ReviewLink::from(row));
        match &row.boundary {
            Boundary::Component { .. } => view.elements.push(Element {
                id: row.subject.as_str().to_owned(),
                label,
                kind: "Component".into(),
                fields: Vec::new(),
                methods: Vec::new(),
                opens_view: None,
                source,
                binding: Value::Null,
                review,
            }),
            Boundary::Relationship { from, to } => view.edges.push(Edge {
                from: from.as_str().to_owned(),
                to: to.as_str().to_owned(),
                label,
                kind: "Relationship".into(),
                opens_view: None,
                source,
                binding: Value::Null,
                review,
            }),
        }
    }
    view
}

/// Place callers before their dependencies. Cycles retain the ordinary grid.
/// A bounded diagram has at most 48 elements and 16 proposed relationships.
fn arrange_components(view: &mut View) {
    if view.edges.len() < 2 {
        return;
    }
    let mut layers = BTreeMap::new();
    for row in 0..view.elements.len() {
        let before = layers.len();
        for node in &view.elements {
            if !layers.contains_key(&node.id)
                && view.edges.iter().filter(|e| e.to == node.id).all(|e| {
                    layers
                        .get(&e.from)
                        .is_some_and(|&predecessor| predecessor < row)
                })
            {
                layers.insert(node.id.clone(), row);
            }
        }
        if layers.len() == before {
            return;
        }
        if layers.len() == view.elements.len() {
            break;
        }
    }
    for node in &mut view.elements {
        if let Some(review) = &mut node.review {
            review.layer = layers.remove(&node.id);
        }
    }
}

/// Only the shared proposal and an explicitly approved connection carry sources.
pub(super) fn shared_view(selection: &ReviewSummary, connection: Option<&ReviewSummary>) -> Value {
    let mut view = proposed_view(std::iter::once(selection).chain(connection));
    view.title = "Shared selection".into();
    for element in &mut view.elements {
        element.binding = json!({"status":"Shared reference"});
    }
    for edge in &mut view.edges {
        edge.binding = json!({"status":"Shared reference"});
        for endpoint in [&edge.from, &edge.to] {
            if view.elements.iter().any(|element| &element.id == endpoint) {
                continue;
            }
            view.elements.push(Element {
                id: endpoint.clone(),
                label: endpoint.clone(),
                kind: "Component".into(),
                fields: Vec::new(),
                methods: Vec::new(),
                opens_view: None,
                source: None,
                binding: json!({"status":"Endpoint only"}),
                review: None,
            });
        }
    }
    json!(Catalog {
        version: 1,
        root_view: view.id.clone(),
        views: vec![view]
    })
}

/// Cached map with an independent review publication and a bounded claim lifetime.
pub(super) struct Mapping {
    /// A subset of the proposal model cannot establish unique focus on its own.
    pub(super) partial: bool,
    /// Catalog selectors and linked specifications that need rebinding on edits.
    pub(super) paths: Vec<String>,
    /// Payload sent only on a real model change.
    pub(super) value: Value,
    /// Store sequence for conditional reuse and steering.
    pub(super) reviews: MemoryRevision,
    /// Do not reuse a claim beyond expiry or a change of assignment.
    pub(super) lease: Option<(i64, MemoryRevision)>,
}

impl Mapping {
    /// This check does not traverse evidence or decode reviews.
    pub(super) fn current(&self, store: &AtlasStore) -> Result<bool, CliError> {
        if store.review_revision()? != self.reviews {
            return Ok(false);
        }
        if let Some((until, sequence)) = self.lease {
            return Ok(crate::architecture::now()? < until
                && sequence == store.memory_store_state()?.sequence);
        }
        Ok(true)
    }
}

/// Keep the same bounded declaration batch available for graph identity
/// reconciliation. The browser only consumes the serialized mapping.
pub(super) fn resolve_with_declarations(
    store: &AtlasStore,
    control: &IndexWorkControl,
    batch: &mut SymbolBatchRead,
) -> Result<Mapping, CliError> {
    let reviews = store.review_revision()?;
    let (authored, reason) = authored(store)?;
    // The revision also advances on the final retirement. No live proposal remains then.
    let has_proposals =
        reviews != MemoryRevision::INITIAL && !store.review_subjects(None, 1)?.is_empty();
    let (value, paths) = if let Some(catalog) = authored {
        // An existing catalog can legitimately use its entire selector and payload budget.
        // Keep proposal pages independent so neither can crowd out the other.
        let (mut value, paths) = bind(store, control, batch, catalog, None)?;
        if has_proposals {
            value["hasProposals"] = json!(true);
        }
        (value, paths)
    } else if has_proposals {
        let mut proposals = resolve_page(store, control, None, None)?;
        if reason != NO_CATALOG {
            proposals.value["catalogWarning"] = json!(reason);
        }
        return Ok(proposals);
    } else {
        (json!({"status":reason}), Vec::new())
    };
    Ok(Mapping {
        paths,
        value,
        reviews,
        partial: false,
        lease: None,
    })
}

/// Load only the requested agent proposals and the endpoints they cite.
pub(super) fn resolve_page(
    store: &AtlasStore,
    control: &IndexWorkControl,
    after: Option<&MemoryKey>,
    subjects: Option<&[MemoryKey]>,
) -> Result<Mapping, CliError> {
    let now = crate::architecture::now()?;
    let selection = subjects.map_or(ReviewSelection::Diagram, ReviewSelection::DiagramSubjects);
    let page = store
        .with_navigation_read_control(control, || review_page(store, after, selection, now))?;
    let lease = match page.subjects.iter().filter_map(|row| row.claim_until).min() {
        Some(until) => Some((until, store.memory_store_state()?.sequence)),
        None => None,
    };
    let mut view = proposed_view(&page.subjects);
    arrange_components(&mut view);
    if view.elements.is_empty() {
        return Err(projectatlas_db::DbError::ReviewInvalid.into());
    }
    let catalog = Catalog {
        version: 1,
        root_view: view.id.clone(),
        views: vec![view],
    };
    let (value, paths) = bind(
        store,
        control,
        &mut SymbolBatchRead::default(),
        catalog,
        page.next_after.as_ref(),
    )?;
    Ok(Mapping {
        paths,
        value,
        reviews: page.revision,
        partial: subjects.is_some() || after.is_some() || page.next_after.is_some(),
        lease,
    })
}

/// Verify each distinct saved source once across all visible views.
fn bind(
    store: &AtlasStore,
    control: &IndexWorkControl,
    batch: &mut SymbolBatchRead,
    mut catalog: Catalog,
    next_after: Option<&MemoryKey>,
) -> Result<(Value, Vec<String>), CliError> {
    let selectors: Vec<_> = catalog
        .views
        .iter()
        .flat_map(|v| {
            v.elements
                .iter()
                .filter_map(|e| e.source.as_ref())
                .chain(v.edges.iter().filter_map(|e| e.source.as_ref()))
        })
        .collect();
    let specs: Vec<_> = catalog
        .views
        .iter()
        .filter_map(|v| v.explanation.as_ref()?.specification.clone())
        .collect();
    let paths: BTreeSet<_> = selectors
        .iter()
        .map(|s| s.path.clone())
        .chain(specs.iter().cloned())
        .collect();
    if paths.len() > 64 || selectors.len() + specs.len() > 100 {
        return Ok((json!({"status":"Selector limit"}), Vec::new()));
    }
    let paths = paths.into_iter().collect::<Vec<_>>();
    let nodes = store.load_nodes_by_paths_controlled(&paths, Some(control))?;
    let mut platform = platform::Evidence::default();
    for node in &nodes {
        if selectors
            .iter()
            .any(|s| s.resource.is_some() && s.path == node.node.path)
        {
            platform.read(store, &node.node, control)?;
        }
    }
    let symbols: Vec<_> = selectors
        .iter()
        .filter(|s| s.symbol.is_some())
        .map(|s| s.path.clone())
        .collect();
    *batch = store.load_symbols_for_paths_bounded(
        &symbols,
        SymbolBatchReadBudget::new(64, 4096, 4 * 1024 * 1024)?,
        Some(control),
    )?;
    let bind = |selector: Option<&Selector>| {
        let Some(s) = selector else {
            return json!({"status":"Authored"});
        };
        let Some(row) = nodes
            .iter()
            .find(|n| n.node.path == s.path && n.node.content_hash.is_some())
        else {
            return json!({"status":"Missing file"});
        };
        if let Some(resource) = &s.resource {
            return platform.binding(s, resource);
        }
        let Some(name) = &s.symbol else {
            if s.kind.is_some() {
                return json!({"status":"Unsupported selector"});
            }
            return json!({"status":"Verified file","hash":row.node.content_hash,"line":1});
        };
        if batch.truncated {
            return json!({"status":"Partial coverage"});
        }
        let mut matches = batch.rows.iter().filter(|r| {
            r.path == s.path
                && &r.name == name
                && s.kind.as_ref().is_none_or(|k| json!(r.kind) == *k)
        });
        match (matches.next(), matches.next()) {
            (Some(r), None) => {
                let unique = batch
                    .rows
                    .iter()
                    .filter(|other| other.path == s.path && &other.name == name)
                    .take(2)
                    .count()
                    == 1;
                json!({"status":"Verified declaration","unique":unique,"hash":row.node.content_hash,"line":r.line_start,"end":r.line_end,"kind":r.kind})
            }
            (None, _) => json!({"status":"Unresolved symbol"}),
            _ => json!({"status":"Ambiguous symbol"}),
        }
    };
    let mut identities = BTreeMap::new();
    for view in &mut catalog.views {
        if let Some(explanation) = &mut view.explanation
            && let Some(path) = &explanation.specification
        {
            explanation.binding = bind(Some(&Selector {
                path: path.clone(),
                symbol: None,
                kind: None,
                resource: None,
            }));
        }
        for e in &mut view.elements {
            e.binding = bind(e.source.as_ref());
        }
        for e in &mut view.edges {
            e.binding = bind(e.source.as_ref());
        }
        if view.kind == "platform" {
            platform.connect(view);
        }
        // Identity is local to this verified publication. A shared label or
        // element ID is insufficient to carry selection to a different view.
        for (source, binding) in view
            .elements
            .iter_mut()
            .map(|e| (&e.source, &mut e.binding))
            .chain(view.edges.iter_mut().map(|e| (&e.source, &mut e.binding)))
        {
            if let (Some(source), Some(line)) = (source, binding["line"].as_u64()) {
                let key = (
                    &source.path,
                    &source.symbol,
                    &source.resource,
                    line,
                    binding["kind"].as_str().map(str::to_owned),
                    binding["hash"].as_str().map(str::to_owned),
                );
                let next = identities.len();
                binding["identity"] = json!(identities.entry(key).or_insert(next));
            }
        }
    }
    let digest = blake3::hash(&serde_json::to_vec(&catalog)?)
        .to_hex()
        .to_string();
    let output =
        json!({"status":"Mapped","digest":digest,"model":catalog, "next_after":next_after});
    if serde_json::to_vec(&output)?.len() > 160 * 1024 {
        return Ok((json!({"status":"Mapping size limit"}), paths));
    }
    Ok((output, paths))
}
