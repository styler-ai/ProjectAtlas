//! Resolve a versioned, repository-owned catalog against one accepted graph.

mod platform;

use crate::{
    AtlasStore, CliError, IndexWorkControl, read_indexed_file_content, validated_indexed_file_key,
};
use projectatlas_db::{SymbolBatchRead, SymbolBatchReadBudget};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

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

/// Read only indexed catalog bytes. Missing or invalid authoring leaves agent
/// and graph navigation available without silently substituting demo content.
pub(super) fn resolve(store: &AtlasStore, control: &IndexWorkControl) -> Result<Value, CliError> {
    resolve_with_declarations(store, control, &mut SymbolBatchRead::default())
}

/// Keep the same bounded declaration batch available for graph identity
/// reconciliation. The browser only consumes the serialized mapping.
pub(super) fn resolve_with_declarations(
    store: &AtlasStore,
    control: &IndexWorkControl,
    batch: &mut SymbolBatchRead,
) -> Result<Value, CliError> {
    let Some(node) = store.load_node_by_path(CATALOG)? else {
        return Ok(json!({"status":"No indexed catalog"}));
    };
    if !matches!(node.node.size_bytes, Some(1..=131_072)) {
        return Ok(json!({"status":"Catalog size limit"}));
    }
    let key = validated_indexed_file_key(store, Path::new(CATALOG))?;
    let text = read_indexed_file_content(store, &key)?;
    let Some(mut catalog) = serde_json::from_str::<Catalog>(&text)
        .ok()
        .filter(Catalog::valid)
    else {
        return Ok(json!({"status":"Invalid catalog"}));
    };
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
        return Ok(json!({"status":"Selector limit"}));
    }
    let nodes = store
        .load_nodes_by_paths_controlled(&paths.into_iter().collect::<Vec<_>>(), Some(control))?;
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
    }
    let output = json!({"status":"Mapped","digest":blake3::hash(text.as_bytes()).to_hex().to_string(),"model":catalog});
    if serde_json::to_vec(&output)?.len() > 160 * 1024 {
        return Ok(json!({"status":"Mapping size limit"}));
    }
    Ok(output)
}
