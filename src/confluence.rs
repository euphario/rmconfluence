//! HTTP client for Confluence Server REST API.

use reqwest::Client;
use serde_json::Value;

use crate::error::ConfluenceError;

pub struct ConfluenceClient {
    client: Client,
    base_url: String,
}

impl ConfluenceClient {
    pub fn new(base_url: &str, pat: &str) -> Result<Self, ConfluenceError> {
        use reqwest::header::{self, HeaderMap, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {pat}"))
                .map_err(|e| ConfluenceError::Config(format!("invalid PAT: {e}")))?,
        );
        headers.insert(header::ACCEPT, HeaderValue::from_static("application/json"));

        let client = Client::builder()
            .default_headers(headers)
            .timeout(std::time::Duration::from_secs(30))
            .build()?;

        let base_url = base_url.trim_end_matches('/').to_string();
        Ok(Self { client, base_url })
    }

    async fn get(&self, path: &str) -> Result<Value, ConfluenceError> {
        let url = format!("{}{}", self.base_url, path);
        tracing::debug!(url = %url, "GET");

        let resp = self.client.get(&url).send().await?;
        let status = resp.status();

        if status.as_u16() == 429 {
            let retry = resp.headers().get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok());
            return Err(ConfluenceError::RateLimited { retry_after: retry });
        }

        if !status.is_success() {
            let code = status.as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(ConfluenceError::ApiError { status: code, message: body });
        }

        Ok(resp.json().await?)
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<Value, ConfluenceError> {
        let url = format!("{}{}", self.base_url, path);
        tracing::debug!(url = %url, "POST");

        let resp = self.client.post(&url)
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let code = status.as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(ConfluenceError::ApiError { status: code, message: body });
        }

        Ok(resp.json().await?)
    }

    async fn put_json(&self, path: &str, body: &Value) -> Result<Value, ConfluenceError> {
        let url = format!("{}{}", self.base_url, path);
        tracing::debug!(url = %url, "PUT");

        let resp = self.client.put(&url)
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let code = status.as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(ConfluenceError::ApiError { status: code, message: body });
        }

        Ok(resp.json().await?)
    }

    // -----------------------------------------------------------------------
    // Read operations
    // -----------------------------------------------------------------------

    /// List all spaces visible to the user.
    pub async fn list_spaces(&self, limit: u32) -> Result<Value, ConfluenceError> {
        self.get(&format!("/rest/api/space?limit={limit}&expand=description.plain")).await
    }

    /// Get a space by key.
    #[allow(dead_code)]
    pub async fn get_space(&self, key: &str) -> Result<Value, ConfluenceError> {
        self.get(&format!("/rest/api/space/{key}?expand=description.plain,homepage")).await
    }

    /// List pages in a space.
    pub async fn list_pages(&self, space_key: &str, limit: u32, start: u32) -> Result<Value, ConfluenceError> {
        self.get(&format!(
            "/rest/api/space/{space_key}/content/page?limit={limit}&start={start}&expand=version,ancestors"
        )).await
    }

    /// Get a page by ID with full body content.
    pub async fn get_page(&self, page_id: &str) -> Result<Value, ConfluenceError> {
        self.get(&format!(
            "/rest/api/content/{page_id}?expand=body.storage,version,space,ancestors,children.page"
        )).await
    }

    /// Get child pages of a page.
    pub async fn get_children(&self, page_id: &str, limit: u32) -> Result<Value, ConfluenceError> {
        self.get(&format!(
            "/rest/api/content/{page_id}/child/page?limit={limit}&expand=version"
        )).await
    }

    /// Search content using CQL.
    pub async fn search(&self, cql: &str, limit: u32) -> Result<Value, ConfluenceError> {
        let encoded: String = cql.bytes().flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
            b' ' => vec!['+'],
            _ => format!("%{:02X}", b).chars().collect(),
        }).collect();
        self.get(&format!("/rest/api/content/search?cql={encoded}&limit={limit}&expand=version,space")).await
    }

    /// Get page by space key and title.
    #[allow(dead_code)]
    pub async fn get_page_by_title(&self, space_key: &str, title: &str) -> Result<Value, ConfluenceError> {
        let encoded: String = title.bytes().flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
            b' ' => vec!['+'],
            _ => format!("%{:02X}", b).chars().collect(),
        }).collect();
        self.get(&format!(
            "/rest/api/content?spaceKey={space_key}&title={encoded}&expand=body.storage,version,space,ancestors"
        )).await
    }

    // -----------------------------------------------------------------------
    // Write operations
    // -----------------------------------------------------------------------

    /// Create a new page.
    pub async fn create_page(
        &self,
        space_key: &str,
        title: &str,
        body_html: &str,
        parent_id: Option<&str>,
    ) -> Result<Value, ConfluenceError> {
        let mut payload = serde_json::json!({
            "type": "page",
            "title": title,
            "space": { "key": space_key },
            "body": {
                "storage": {
                    "value": body_html,
                    "representation": "storage"
                }
            }
        });

        if let Some(pid) = parent_id {
            payload["ancestors"] = serde_json::json!([{ "id": pid }]);
        }

        self.post_json("/rest/api/content", &payload).await
    }

    /// Update an existing page. Requires current version number.
    pub async fn update_page(
        &self,
        page_id: &str,
        title: &str,
        body_html: &str,
        current_version: u64,
    ) -> Result<Value, ConfluenceError> {
        let payload = serde_json::json!({
            "type": "page",
            "title": title,
            "body": {
                "storage": {
                    "value": body_html,
                    "representation": "storage"
                }
            },
            "version": {
                "number": current_version + 1
            }
        });

        self.put_json(&format!("/rest/api/content/{page_id}"), &payload).await
    }
}
