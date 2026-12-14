//! Static declarations only. No expansion, state ingestion or provider calls.

use super::{Selector, View};
use crate::{
    AtlasStore, CliError, IndexWorkControl, IndexWorkStage, read_indexed_file_content,
    validated_indexed_file_key,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use yaml_rust2::{
    Yaml, YamlLoader,
    parser::{Event, Parser},
};

/// Only literal identities and reference keys survive projection.
#[derive(Default)]
struct Declaration {
    /// File-relative exact declaration start.
    line: usize,
    /// Inclusive last line before the next document or closing Terraform brace.
    end: usize,
    /// Explicit namespace, never inferred from file layout.
    namespace: String,
    /// Recorded local module source or unresolved reason.
    module: Option<String>,
    /// Literal storage class name or requested class.
    class: Option<String>,
    /// Claims actually mounted through a volume used by a container.
    mounts: BTreeSet<String>,
    /// Workload pod labels or Service selector.
    labels: BTreeMap<String, String>,
}

/// Per-read declaration lookup, never persisted as a second graph.
#[derive(Default)]
pub(super) struct Evidence {
    /// File to typed declaration identity. Duplicates remain ambiguous.
    files: BTreeMap<String, BTreeMap<String, Option<Declaration>>>,
    /// Maximum total decoded source admitted for platform parsing.
    bytes: usize,
}

/// Keep unknown expressions, templates and non-string names unresolved.
fn literal(value: &Yaml) -> Option<String> {
    value
        .as_str()
        .filter(|v| super::identifier(v))
        .map(str::to_owned)
}

/// Literal selectors match only complete sets of key-value pairs.
fn labels(value: &Yaml) -> BTreeMap<String, String> {
    value
        .as_hash()
        .and_then(|map| {
            map.iter()
                .map(|(key, value)| {
                    let key = key.as_str()?;
                    let mut parts = key.split('/');
                    if !super::identifier(parts.next()?)
                        || parts
                            .next()
                            .is_some_and(|suffix| !super::identifier(suffix))
                        || parts.next().is_some()
                    {
                        return None;
                    }
                    Some((key.to_owned(), literal(value)?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Refuse aliases, explicit tags and excessive depth before constructing YAML trees.
fn documents(text: &str) -> Option<Vec<(usize, usize, Yaml)>> {
    let mut parser = Parser::new_from_str(text);
    let lines: Vec<_> = text.lines().collect();
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    let mut depth = 0u32;
    loop {
        let (event, mark) = parser.next_token().ok()?;
        match event {
            Event::StreamEnd => break,
            Event::DocumentEnd => {
                let mut end = mark
                    .line()
                    .saturating_sub(usize::from(mark.col() == 0))
                    .min(lines.len());
                while end > 0
                    && lines
                        .get(end - 1)
                        .is_some_and(|s| s.trim().is_empty() || s.trim_start().starts_with('#'))
                {
                    end -= 1;
                }
                ends.push(end);
            }
            Event::MappingStart(0, None) | Event::SequenceStart(0, None) => {
                if depth == 0 {
                    starts.push(mark.line());
                }
                depth += 1;
                if depth > 40 || starts.len() > 50 {
                    return None;
                }
            }
            Event::Alias(_)
            | Event::Scalar(_, _, _, Some(_))
            | Event::MappingStart(..)
            | Event::SequenceStart(..) => return None,
            Event::MappingEnd | Event::SequenceEnd => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    let docs = YamlLoader::load_from_str(text).ok()?;
    (docs.len() == starts.len() && starts.len() == ends.len()).then(|| {
        starts
            .into_iter()
            .zip(ends)
            .zip(docs)
            .map(|((start, end), doc)| (start, end, doc))
            .collect()
    })
}

/// Match only recognized Kubernetes API families and explicit namespaces.
fn kubernetes(line: usize, doc: &Yaml) -> Option<(String, Declaration)> {
    let kind = literal(&doc["kind"])?;
    let name = literal(&doc["metadata"]["name"])?;
    let mut result = Declaration {
        line,
        ..Declaration::default()
    };
    let spec = &doc["spec"];
    let version = doc["apiVersion"].as_str()?;
    if (version, kind.as_str()) == ("storage.k8s.io/v1", "StorageClass") {
        result.class = Some(name.clone());
        return Some((format!("StorageClass/{name}"), result));
    }
    result.namespace = literal(&doc["metadata"]["namespace"])?;
    match (version, kind.as_str()) {
        ("v1", "PersistentVolumeClaim") => result.class = literal(&spec["storageClassName"]),
        ("v1", "Service") => result.labels = labels(&spec["selector"]),
        ("apps/v1", "Deployment" | "StatefulSet" | "DaemonSet") => {
            let pod = &spec["template"];
            result.labels = labels(&pod["metadata"]["labels"]);
            let spec = &pod["spec"];
            let used: BTreeSet<_> = spec["containers"]
                .as_vec()
                .into_iter()
                .flatten()
                .flat_map(|c| c["volumeMounts"].as_vec().into_iter().flatten())
                .filter_map(|m| literal(&m["name"]))
                .collect();
            for volume in spec["volumes"].as_vec().into_iter().flatten() {
                if literal(&volume["name"]).is_some_and(|v| used.contains(&v))
                    && let Some(claim) = literal(&volume["persistentVolumeClaim"]["claimName"])
                {
                    result.mounts.insert(claim);
                }
            }
        }
        _ => return None,
    }
    Some((format!("{kind}/{}/{name}", result.namespace), result))
}

/// Admit only simple line-oriented literal HCL blocks. Unsupported syntax
/// invalidates this file instead of matching a declaration inside a string.
fn terraform(text: &str) -> Option<Vec<(String, Declaration)>> {
    let mut output = Vec::new();
    let mut blocks = Vec::new();
    let mut current = Declaration::default();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if line == "}" {
            let key = blocks.pop()?;
            if blocks.is_empty() {
                current.end = index + 1;
                output.push((key, std::mem::take(&mut current)));
            }
        } else if let Some(head) = line.strip_suffix('{') {
            let parts: Vec<_> = head.split_whitespace().collect();
            let id = |v: &str| {
                v.strip_prefix('"')?
                    .strip_suffix('"')
                    .filter(|v| super::identifier(v))
                    .map(str::to_owned)
            };
            let key = match parts.as_slice() {
                [kind @ ("module" | "provider"), name] if blocks.is_empty() => {
                    format!("{kind}.{}", id(name)?)
                }
                ["resource", kind, name] if blocks.is_empty() => {
                    format!("{}.{}", id(kind)?, id(name)?)
                }
                [block] if !blocks.is_empty() && super::identifier(block) => (*block).to_string(),
                _ => return None,
            };
            if blocks.is_empty() {
                current.line = index + 1;
            }
            blocks.push(key);
        } else {
            let (field, value) = line.split_once('=')?;
            let value = value.trim();
            if blocks.is_empty()
                || !super::identifier(field.trim())
                || value.contains(['{', '}', '<', '\\'])
                || value.contains("/*")
            {
                return None;
            }
            let literal = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .filter(|v| !v.contains('"'));
            if literal.is_none() && !super::identifier(value) {
                return None;
            }
            if field.trim() == "source" && blocks.len() == 1 {
                current.module = literal
                    .filter(|s| {
                        s.starts_with("./")
                            && s[2..]
                                .split('/')
                                .all(|c| super::identifier(c) && c != ".." && c != ".")
                    })
                    .map(str::to_owned);
            }
            if field.trim() == "name"
                && blocks.len() == 2
                && blocks.last().is_some_and(|b| b == "metadata")
            {
                current.class = literal.filter(|v| super::identifier(v)).map(str::to_owned);
            }
        }
    }
    blocks.is_empty().then_some(output)
}

impl Evidence {
    /// Bound both per-file and cumulative parsing before source materialization.
    pub(super) fn read(
        &mut self,
        store: &AtlasStore,
        node: &projectatlas_core::Node,
        control: &IndexWorkControl,
    ) -> Result<(), CliError> {
        let path = &node.path;
        let extension = Path::new(path).extension().unwrap_or_default();
        let yaml = extension.eq_ignore_ascii_case("yaml") || extension.eq_ignore_ascii_case("yml");
        if !yaml && !extension.eq_ignore_ascii_case("tf") {
            return Ok(());
        }
        let Some(size) = node.size_bytes.filter(|s| *s <= 65_536) else {
            return Ok(());
        };
        self.bytes += usize::try_from(size).unwrap_or(65_536);
        if self.bytes > 512 * 1024 || node.content_hash.is_none() {
            return Ok(());
        }
        control.check(IndexWorkStage::SourceMetadata)?;
        let key = validated_indexed_file_key(store, Path::new(path))?;
        let text = read_indexed_file_content(store, &key)?;
        let rows = if yaml {
            documents(&text).map(|docs| {
                docs.iter()
                    .filter_map(|(line, end, doc)| {
                        let (key, mut d) = kubernetes(*line, doc)?;
                        d.end = *end;
                        Some((key, d))
                    })
                    .collect()
            })
        } else {
            terraform(&text)
        };
        if let Some(rows) = rows {
            let file = self.files.entry(path.clone()).or_default();
            for (id, row) in rows {
                file.entry(id)
                    .and_modify(|v| *v = None)
                    .or_insert(Some(row));
            }
        }
        Ok(())
    }

    /// Keep unavailable declarations on the authored canvas.
    pub(super) fn binding(&self, s: &Selector, resource: &str) -> Value {
        if s.kind.is_some() || s.symbol.is_some() {
            return json!({"status":"Unsupported selector"});
        }
        let Some(file) = self.files.get(&s.path) else {
            return json!({"status":"Unsupported or over limit"});
        };
        let Some(entry) = file.get(resource) else {
            return json!({"status":"Unresolved declaration"});
        };
        let Some(d) = entry else {
            return json!({"status":"Ambiguous declaration"});
        };
        let status = if resource.starts_with("module.") {
            if d.module.is_some() {
                "Declared local module · not expanded"
            } else {
                "External or unevaluated module"
            }
        } else {
            "Declared resource"
        };
        json!({"status":status,"line":d.line,"end":d.end,"namespace":d.namespace,"resource":resource,"module":d.module})
    }

    /// Resolve declared relationships only from the scoped, typed endpoints.
    fn declaration<'a>(
        &'a self,
        view: &'a View,
        id: &str,
    ) -> Option<(&'a Selector, &'a str, &'a Declaration)> {
        let element = view
            .elements
            .iter()
            .find(|e| e.id == id && e.binding["line"].is_u64())?;
        let s = element.source.as_ref()?;
        let key = s.resource.as_deref()?;
        Some((s, key, self.files.get(&s.path)?.get(key)?.as_ref()?))
    }

    /// Never label an authored storage or service link as deployed.
    pub(super) fn connect(&self, view: &mut View) {
        for i in 0..view.edges.len() {
            let edge = &view.edges[i];
            if !matches!(
                edge.kind.as_str(),
                "mounts" | "requests-storage-class" | "selects"
            ) {
                continue;
            }
            let binding=self.declaration(view,&edge.from).zip(self.declaration(view,&edge.to)).and_then(|((source,from,a),(_,to,b))|{
                let resolved=match edge.kind.as_str(){
                    "mounts"=>a.namespace==b.namespace && to.starts_with("PersistentVolumeClaim/") && to.rsplit('/').next().is_some_and(|name|a.mounts.contains(name)),
                    "requests-storage-class"=>from.starts_with("PersistentVolumeClaim/") && (to.starts_with("StorageClass/")||to.starts_with("kubernetes_storage_class_v1.")) && a.class.is_some() && a.class==b.class,
                    "selects"=>from.starts_with("Service/") && matches!(to.split('/').next(),Some("Deployment"|"StatefulSet"|"DaemonSet")) && a.namespace==b.namespace && !a.labels.is_empty() && a.labels.iter().all(|(k,v)|b.labels.get(k)==Some(v)),
                    _=>false,
                };
                resolved.then(||json!({"status":"Declared relationship","line":a.line,"resource":from,"path":source.path}))
            });
            view.edges[i].source = binding.as_ref().and_then(|b| {
                Some(Selector {
                    path: b["path"].as_str()?.to_owned(),
                    resource: Some(b["resource"].as_str()?.to_owned()),
                    kind: None,
                    symbol: None,
                })
            });
            view.edges[i].binding =
                binding.unwrap_or_else(|| json!({"status":"Unresolved relationship"}));
        }
    }
}
