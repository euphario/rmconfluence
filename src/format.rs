//! Formatting Confluence JSON responses into human-readable text.

use serde_json::Value;

/// Strip HTML tags for plain text display.
fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let lines: Vec<&str> = out.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    lines.join("\n")
}

pub fn format_spaces(data: &Value) -> String {
    let results = match data["results"].as_array() {
        Some(arr) => arr,
        None => return "No spaces found.".to_string(),
    };

    let mut lines = Vec::new();
    lines.push(format!("{:<15} {:<10} {}", "KEY", "TYPE", "NAME"));
    lines.push(format!("{:<15} {:<10} {}", "---", "----", "----"));

    for space in results {
        let key = space["key"].as_str().unwrap_or("?");
        let name = space["name"].as_str().unwrap_or("?");
        let stype = space["type"].as_str().unwrap_or("?");
        lines.push(format!("{key:<15} {stype:<10} {name}"));
    }

    lines.join("\n")
}

pub fn format_pages(data: &Value) -> String {
    let results = match data["results"].as_array() {
        Some(arr) => arr,
        None => return "No pages found.".to_string(),
    };

    if results.is_empty() {
        return "No pages found.".to_string();
    }

    let size = data["size"].as_u64().unwrap_or(0);
    let mut lines = Vec::new();
    lines.push(format!("{size} pages:\n"));
    lines.push(format!("{:<12} {:<5} {}", "ID", "VER", "TITLE"));
    lines.push(format!("{:<12} {:<5} {}", "--", "---", "-----"));

    for page in results {
        let id = page["id"].as_str().unwrap_or("?");
        let title = page["title"].as_str().unwrap_or("?");
        let ver = page["version"]["number"].as_u64().unwrap_or(0);
        lines.push(format!("{id:<12} v{ver:<4} {title}"));
    }

    lines.join("\n")
}

pub fn format_page(data: &Value) -> String {
    let id = data["id"].as_str().unwrap_or("?");
    let title = data["title"].as_str().unwrap_or("?");
    let space_key = data["space"]["key"].as_str().unwrap_or("?");
    let ver = data["version"]["number"].as_u64().unwrap_or(0);
    let by = data["version"]["by"]["displayName"].as_str().unwrap_or("?");
    let when = data["version"]["when"].as_str().map(|s| {
        if s.len() >= 10 { &s[..10] } else { s }
    }).unwrap_or("?");

    let body_html = data["body"]["storage"]["value"].as_str().unwrap_or("");
    let body = strip_html(body_html);

    // Ancestors (breadcrumb)
    let ancestors = data["ancestors"].as_array().map(|arr| {
        arr.iter()
            .filter_map(|a| a["title"].as_str())
            .collect::<Vec<_>>()
            .join(" > ")
    }).unwrap_or_default();

    // Children
    let children = data["children"]["page"]["results"].as_array();

    let mut out = String::new();
    out.push_str(&format!("ID:       {id}\n"));
    out.push_str(&format!("Title:    {title}\n"));
    out.push_str(&format!("Space:    {space_key}\n"));
    out.push_str(&format!("Version:  v{ver} by {by} ({when})\n"));
    if !ancestors.is_empty() {
        out.push_str(&format!("Path:     {ancestors} > {title}\n"));
    }

    if let Some(kids) = children {
        if !kids.is_empty() {
            out.push_str(&format!("\nChild pages ({}):\n", kids.len()));
            for kid in kids {
                let kid_id = kid["id"].as_str().unwrap_or("?");
                let kid_title = kid["title"].as_str().unwrap_or("?");
                out.push_str(&format!("  {kid_id:<12} {kid_title}\n"));
            }
        }
    }

    out.push_str(&format!("\nContent:\n{body}"));
    out
}

pub fn format_search_results(data: &Value) -> String {
    let results = match data["results"].as_array() {
        Some(arr) => arr,
        None => return "No results found.".to_string(),
    };

    if results.is_empty() {
        return "No results found.".to_string();
    }

    let total = data["totalSize"].as_u64().unwrap_or(results.len() as u64);
    let mut lines = Vec::new();
    lines.push(format!("Found {total} results:\n"));

    for r in results {
        // Search API returns fields at top level, not nested under "content"
        let id = r["id"].as_str()
            .or_else(|| r["content"]["id"].as_str())
            .unwrap_or("?");
        let title = r["title"].as_str()
            .or_else(|| r["content"]["title"].as_str())
            .unwrap_or("?");
        let space = r["space"]["key"].as_str()
            .or_else(|| r["content"]["space"]["key"].as_str())
            .unwrap_or("?");
        lines.push(format!("{id:<12} [{space}] {title}"));
    }

    lines.join("\n")
}

pub fn format_children(data: &Value, parent_title: &str) -> String {
    let results = match data["results"].as_array() {
        Some(arr) => arr,
        None => return format!("No child pages under '{parent_title}'."),
    };

    if results.is_empty() {
        return format!("No child pages under '{parent_title}'.");
    }

    let mut lines = Vec::new();
    lines.push(format!("Child pages of '{parent_title}' ({}):\n", results.len()));
    lines.push(format!("{:<12} {:<5} {}", "ID", "VER", "TITLE"));
    lines.push(format!("{:<12} {:<5} {}", "--", "---", "-----"));

    for page in results {
        let id = page["id"].as_str().unwrap_or("?");
        let title = page["title"].as_str().unwrap_or("?");
        let ver = page["version"]["number"].as_u64().unwrap_or(0);
        lines.push(format!("{id:<12} v{ver:<4} {title}"));
    }

    lines.join("\n")
}

pub fn format_created_page(data: &Value) -> String {
    let id = data["id"].as_str().unwrap_or("?");
    let title = data["title"].as_str().unwrap_or("?");
    let space = data["space"]["key"].as_str().unwrap_or("?");
    format!("Created page: {title} (ID: {id}, space: {space})")
}

pub fn format_updated_page(data: &Value) -> String {
    let id = data["id"].as_str().unwrap_or("?");
    let title = data["title"].as_str().unwrap_or("?");
    let ver = data["version"]["number"].as_u64().unwrap_or(0);
    format!("Updated page: {title} (ID: {id}, now v{ver})")
}
