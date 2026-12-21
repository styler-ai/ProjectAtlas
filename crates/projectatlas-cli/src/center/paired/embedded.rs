//! Opt-in MCP Apps adapter for a single already paired selection.
//! No general Atlas operations, checkout selection, file reads or browser credentials.

use super::{Navigation, Pair};
use crate::CliError;
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, JsonObject,
        ListResourcesResult, ListToolsResult, MetaObject, PaginatedRequestParams,
        ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
        ResourceContents, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// One static, self-contained view. No credentials or project data in the resource.
const URI: &str = "ui://projectatlas/selection.html";
/// Standard MCP Apps HTML profile.
const MIME: &str = "text/html;profile=mcp-app";
/// Only the model-facing entry point requests a new view.
const SHOW: &str = "atlas_center_show";
/// An existing view revalidates the same grant, without rendering another resource.
const READ: &str = "atlas_center_context";
/// Explicitly request a rendered highlight in the owning window.
const NAVIGATE: &str = "atlas_center_navigate";

/// Load the existing application from the package, without network assets.
fn html() -> String {
    let mut page = include_str!("../index.html")
        .replace(r#"<script src="/appearance.js" defer></script>"#, "")
        .replace(r#"<script src="/agents.js" defer></script>"#, "")
        .replace(r#"<script src="/network.js" defer></script>"#, "")
        .replace(r#"<script src="/monitor.js" defer></script>"#, "")
        .replace("<html lang=\"en\">", "<html lang=\"en\" data-embedded>");
    for (name, css) in [
        ("center", include_str!("../center.css")),
        ("workspace", include_str!("../workspace.css")),
    ] {
        page = page
            .replace(
                &format!("<link rel=\"stylesheet\" href=\"/{name}.css\">"),
                &format!("<style>{css}</style>"),
            )
            .replace(&format!("<script src=\"/{name}.js\" defer></script>"), "");
    }
    page.replace(
        "</html>",
        &format!(
            "<script>{}</script><script>{}</script><script>{}</script></html>",
            include_str!("../center.js"),
            include_str!("../embedded.js"),
            include_str!("../workspace.js")
        ),
    )
}

/// Permission ceiling independent of what a host chooses to advertise.
fn tools() -> Vec<Tool> {
    let read = ToolAnnotations::new().read_only(true).open_world(false);
    let empty = JsonObject::from_iter([
        ("type".into(), json!("object")),
        ("additionalProperties".into(), json!(false)),
    ]);
    let ui = |value| MetaObject(JsonObject::from_iter([("ui".into(), value)]));
    let nav = JsonObject::from_iter([
        ("type".into(), json!("object")),
        (
            "properties".into(),
            json!({"subject":{"type":"string"},"revision":{"type":"string"},"request_id":{"type":"string"},"model":{"type":"string"}}),
        ),
        (
            "required".into(),
            json!(["subject", "revision", "request_id", "model"]),
        ),
        ("additionalProperties".into(), json!(false)),
    ]);
    vec![
        Tool::new(
            SHOW,
            "Show the architecture selection already shared with this session.",
            empty.clone(),
        )
        .with_annotations(read.clone())
        .with_meta(ui(json!({"resourceUri":URI,"visibility":["model"]}))),
        Tool::new(
            READ,
            "Refresh only the shared architecture selection.",
            empty,
        )
        .with_annotations(read)
        .with_meta(ui(json!({"visibility":["app"]}))),
        Tool::new(
            NAVIGATE,
            "Highlight the approved connection if present, otherwise the selection. Wait for rendering.",
            nav,
        )
        .with_annotations(
            ToolAnnotations::new()
                .read_only(false)
                .destructive(false)
                .open_world(false),
        ),
    ]
}

/// Limit active commands per admission, including during cancellation.
struct Embedded(Arc<tokio::sync::Mutex<Pair>>);

/// A distinct handler is essential. Routing through the ordinary server would
/// grant operations outside the consent shown in the originating window.
pub(super) fn serve(pair: Pair) -> Result<(), CliError> {
    pair.perform(None)?;
    crate::mcp::run_stdio(Embedded(Arc::new(tokio::sync::Mutex::new(pair))))
}

#[allow(clippy::unused_async_trait_impl)]
impl ServerHandler for Embedded {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_resources()
                .enable_tools()
                .build(),
        )
        .with_server_info(Implementation::new(
            "projectatlas-center",
            env!("CARGO_PKG_VERSION"),
        ))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(vec![
            Resource::new(URI, "AtlasArchitect").with_mime_type(MIME),
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if request.uri != URI {
            return Err(ErrorData::resource_not_found(
                "Unknown Center resource",
                None,
            ));
        }
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(html(), URI).with_mime_type(MIME),
        ])
        .into())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools().into_iter().find(|t| t.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = request.arguments.unwrap_or_default();
        let invalid = || ErrorData::invalid_params("Expected the approved Center selection", None);
        let nav = match request.name.as_ref() {
            SHOW | READ if args.is_empty() => None,
            NAVIGATE => Some(
                serde_json::from_value::<Navigation>(Value::Object(args))
                    .map_err(|_e| invalid())?,
            ),
            _ => return Err(invalid()),
        };
        let pair = Arc::clone(&self.0)
            .try_lock_owned()
            .map_err(|_e| ErrorData::internal_error("Center request in progress", None))?;
        let result = tokio::task::spawn_blocking(move || pair.perform(nav.as_ref())).await;
        let Ok(Ok(Value::Object(mut data))) = result else {
            return Ok(CallToolResult::structured_error(json!({"status":"unavailable"})).into());
        };
        let view = data
            .remove("diagram")
            .map(|diagram| MetaObject(JsonObject::from_iter([("diagram".into(), diagram)])));
        Ok(CallToolResult::structured(Value::Object(data))
            .with_meta(view)
            .into())
    }
}
