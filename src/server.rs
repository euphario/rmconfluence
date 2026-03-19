//! MCP server exposing Confluence operations as tools.

use std::future::Future;
use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::tool::Parameters;
use rmcp::model::{CallToolResult, Content, ErrorCode, ServerCapabilities, ServerInfo};
use rmcp::{tool, tool_handler, tool_router, ErrorData as McpError, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::confluence::ConfluenceClient;
use crate::error::ConfluenceError;
use crate::format;

// ---------------------------------------------------------------------------
// Helper: deserialize u32 from either a number or a string
// ---------------------------------------------------------------------------

fn deserialize_u32_lenient<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de;

    struct U32Visitor;
    impl<'de> de::Visitor<'de> for U32Visitor {
        type Value = Option<u32>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a u32 or a string containing a u32")
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> { Ok(Some(v as u32)) }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> { Ok(Some(v as u32)) }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            v.parse::<u32>().map(Some).map_err(de::Error::custom)
        }
        fn visit_some<D2: serde::Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(U32Visitor)
        }
    }
    deserializer.deserialize_any(U32Visitor)
}

fn deserialize_u64_lenient<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de;

    struct U64Visitor;
    impl<'de> de::Visitor<'de> for U64Visitor {
        type Value = Option<u64>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a u64 or a string containing a u64")
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> { Ok(Some(v)) }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> { Ok(Some(v as u64)) }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            v.parse::<u64>().map(Some).map_err(de::Error::custom)
        }
        fn visit_some<D2: serde::Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(U64Visitor)
        }
    }
    deserializer.deserialize_any(U64Visitor)
}

// ---------------------------------------------------------------------------
// Request parameter structs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListSpacesRequest {
    /// Maximum spaces to return (default: 25).
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListPagesRequest {
    /// Confluence space key (e.g. "PM" or "~heloin").
    pub space_key: String,
    /// Maximum pages to return (default: 25).
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    pub limit: Option<u32>,
    /// Starting offset for pagination (default: 0).
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    pub start: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadPageRequest {
    /// Confluence page ID (numeric string, e.g. "273780523").
    pub page_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadChildrenRequest {
    /// Parent page ID.
    pub page_id: String,
    /// Maximum children to return (default: 25).
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchRequest {
    /// CQL query (e.g. "space = PM AND type = page AND text ~ 'AI security'").
    pub cql: String,
    /// Maximum results (default: 10).
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreatePageRequest {
    /// Space key to create the page in (e.g. "~heloin").
    pub space_key: String,
    /// Page title.
    pub title: String,
    /// Page body in Confluence storage format (XHTML). Simple HTML works too.
    pub body: String,
    /// Parent page ID. If omitted, creates at the space root.
    pub parent_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdatePageRequest {
    /// Page ID to update.
    pub page_id: String,
    /// New page title.
    pub title: String,
    /// New page body in Confluence storage format (XHTML).
    pub body: String,
    /// Current version number of the page (required for conflict detection).
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    pub current_version: Option<u64>,
}

// ---------------------------------------------------------------------------
// MCP Server
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct RmconfluenceServer {
    client: Arc<ConfluenceClient>,
    #[allow(dead_code)]
    default_space: Option<String>,
    tool_router: ToolRouter<Self>,
}

impl RmconfluenceServer {
    pub fn new(client: ConfluenceClient, default_space: Option<String>) -> Self {
        Self {
            client: Arc::new(client),
            default_space,
            tool_router: Self::tool_router(),
        }
    }
}

impl std::fmt::Debug for RmconfluenceServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RmconfluenceServer").finish()
    }
}

#[tool_router]
impl RmconfluenceServer {
    // -----------------------------------------------------------------------
    // Read operations
    // -----------------------------------------------------------------------

    #[tool(description = "List Confluence spaces visible to your account.")]
    async fn list_spaces(
        &self,
        Parameters(req): Parameters<ListSpacesRequest>,
    ) -> Result<CallToolResult, McpError> {
        let data = self.client.list_spaces(req.limit.unwrap_or(25)).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(format::format_spaces(&data))]))
    }

    #[tool(description = "List pages in a Confluence space.")]
    async fn list_pages(
        &self,
        Parameters(req): Parameters<ListPagesRequest>,
    ) -> Result<CallToolResult, McpError> {
        let data = self.client.list_pages(
            &req.space_key,
            req.limit.unwrap_or(25),
            req.start.unwrap_or(0),
        ).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(format::format_pages(&data))]))
    }

    #[tool(description = "Read a Confluence page by its ID. Returns title, breadcrumb path, child pages, and full content (HTML stripped to text).")]
    async fn read_page(
        &self,
        Parameters(req): Parameters<ReadPageRequest>,
    ) -> Result<CallToolResult, McpError> {
        let data = self.client.get_page(&req.page_id).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(format::format_page(&data))]))
    }

    #[tool(description = "List child pages of a Confluence page.")]
    async fn read_children(
        &self,
        Parameters(req): Parameters<ReadChildrenRequest>,
    ) -> Result<CallToolResult, McpError> {
        let data = self.client.get_children(&req.page_id, req.limit.unwrap_or(25)).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(
            format::format_children(&data, &req.page_id),
        )]))
    }

    #[tool(description = "Search Confluence content using CQL (Confluence Query Language). Example: \"space = PM AND type = page AND text ~ 'AI security'\"")]
    async fn search(
        &self,
        Parameters(req): Parameters<SearchRequest>,
    ) -> Result<CallToolResult, McpError> {
        let data = self.client.search(&req.cql, req.limit.unwrap_or(10)).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(format::format_search_results(&data))]))
    }

    // -----------------------------------------------------------------------
    // Write operations
    // -----------------------------------------------------------------------

    #[tool(description = "Create a new Confluence page. Body should be in XHTML/Confluence storage format. Simple HTML tags work.")]
    async fn create_page(
        &self,
        Parameters(req): Parameters<CreatePageRequest>,
    ) -> Result<CallToolResult, McpError> {
        let data = self.client.create_page(
            &req.space_key,
            &req.title,
            &req.body,
            req.parent_id.as_deref(),
        ).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(format::format_created_page(&data))]))
    }

    #[tool(description = "Update an existing Confluence page. Requires page ID and current version number (for conflict detection). Get the current version from read_page.")]
    async fn update_page(
        &self,
        Parameters(req): Parameters<UpdatePageRequest>,
    ) -> Result<CallToolResult, McpError> {
        let version = match req.current_version {
            Some(v) => v,
            None => {
                // Fetch current version if not provided
                let page = self.client.get_page(&req.page_id).await.map_err(conf_err)?;
                page["version"]["number"].as_u64().unwrap_or(1)
            }
        };

        let data = self.client.update_page(
            &req.page_id,
            &req.title,
            &req.body,
            version,
        ).await.map_err(conf_err)?;
        Ok(CallToolResult::success(vec![Content::text(format::format_updated_page(&data))]))
    }
}

#[tool_handler]
impl ServerHandler for RmconfluenceServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            ..Default::default()
        }
    }
}

fn conf_err(e: ConfluenceError) -> McpError {
    McpError {
        code: match &e {
            ConfluenceError::Config(_) => ErrorCode(-32001),
            ConfluenceError::ApiError { .. } => ErrorCode(-32002),
            ConfluenceError::RateLimited { .. } => ErrorCode(-32003),
            ConfluenceError::Http(_) => ErrorCode(-32004),
            ConfluenceError::Parse(_) => ErrorCode(-32005),
        },
        message: e.to_string().into(),
        data: None,
    }
}
