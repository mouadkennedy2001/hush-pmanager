//! Import/export: CSV, JSON (generic / Bitwarden-shaped), KeePass XML.
//! Encrypted backups live in hush-crypto (passphrase blob); here we handle plaintext transfers.

use crate::{Result, UtilError};
use hush_model::{ItemKind, VaultItem};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportFormat {
    Csv,
    Json,
    KeePassXml,
}

/// Minimal RFC-4180-ish CSV writer for one row (quotes fields containing , " or newline).
fn csv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Tiny CSV reader handling quoted fields, "" escapes and CRLF.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.into_iter()
        .filter(|r| r.iter().any(|f| !f.trim().is_empty()))
        .collect()
}

fn header_index(header: &[String]) -> std::collections::HashMap<String, usize> {
    header
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let key = h.trim().to_lowercase().replace(' ', "_");
            (key, i)
        })
        .collect()
}

pub fn export_csv(items: &[VaultItem]) -> String {
    let mut out =
        String::from("title,kind,username,password,url,notes,totp_secret,folder,tags,favorite\n");
    for i in items.iter().filter(|i| !i.deleted) {
        let row = [
            i.title.clone(),
            i.kind.as_str().to_string(),
            i.username.clone(),
            i.password.clone(),
            i.url.clone(),
            i.notes.clone(),
            i.totp_secret.clone(),
            i.folder.clone().unwrap_or_default(),
            i.tags.join(";"),
            i.favorite.to_string(),
        ];
        out.push_str(
            &row.iter()
                .map(|f| csv_field(f))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

pub fn import_csv(text: &str) -> Result<Vec<VaultItem>> {
    let rows = parse_csv(text);
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let idx = header_index(&rows[0]);
    let get = |row: &[String], names: &[&str]| -> String {
        for n in names {
            if let Some(&i) = idx.get(*n) {
                if let Some(v) = row.get(i) {
                    return v.trim().to_string();
                }
            }
        }
        String::new()
    };
    let mut items = Vec::new();
    for row in rows.iter().skip(1) {
        let title = get(row, &["title", "name", "login_name"]);
        if title.is_empty() {
            continue;
        }
        let kind_s = get(row, &["kind", "type"]);
        let mut item = VaultItem::new(ItemKind::parse(&kind_s), title);
        item.username = get(row, &["username", "user", "login_username"]);
        item.password = get(row, &["password", "login_password"]);
        item.url = get(row, &["url", "uri", "website", "login_uri"]);
        item.notes = get(row, &["notes", "note", "comments"]);
        item.totp_secret = get(row, &["totp_secret", "totp", "otp", "totpsecret"]);
        let folder = get(row, &["folder", "group"]);
        if !folder.is_empty() {
            item.folder = Some(folder);
        }
        let tags = get(row, &["tags", "tag"]);
        if !tags.is_empty() {
            item.tags = tags
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        item.favorite = get(row, &["favorite", "favourite"]).eq_ignore_ascii_case("true");
        items.push(item);
    }
    Ok(items)
}

/// Export in a Bitwarden-compatible-ish JSON shape (also our generic format).
pub fn export_json(items: &[VaultItem]) -> String {
    let arr: Vec<Value> = items
        .iter()
        .filter(|i| !i.deleted)
        .map(|i| {
            json!({
                "id": i.id,
                "type": i.kind.as_str(),
                "name": i.title,
                "login": { "username": i.username, "password": i.password, "uris": [{ "uri": i.url }] },
                "notes": i.notes,
                "totp": i.totp_secret,
                "folder": i.folder,
                "tags": i.tags.join(","),
                "favorite": i.favorite,
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({ "encrypted": false, "items": arr })).unwrap_or_default()
}

/// Import generic hush JSON, a bare array, or Bitwarden export JSON.
pub fn import_json_any(text: &str) -> Result<Vec<VaultItem>> {
    let v: Value = serde_json::from_str(text).map_err(|e| UtilError::Parse(e.to_string()))?;
    let arr: Vec<Value> = if let Some(a) = v.get("items").and_then(|x| x.as_array()) {
        a.clone()
    } else if let Some(a) = v.as_array() {
        a.clone()
    } else {
        return Err(UtilError::Parse(
            "JSON must be an array or an object with \"items\"".into(),
        ));
    };
    let mut items = Vec::new();
    for it in &arr {
        // Full hush item?
        if let Ok(full) = serde_json::from_value::<VaultItem>(it.clone()) {
            if !full.title.is_empty() {
                items.push(full);
                continue;
            }
        }
        let title = it
            .get("name")
            .or_else(|| it.get("title"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if title.is_empty() {
            continue;
        }
        let kind_s = it.get("type").and_then(|x| x.as_str()).unwrap_or("login");
        // Bitwarden numeric type: 1=login 2=note 3=card 4=identity
        let kind = match kind_s {
            "1" => ItemKind::Login,
            "2" => ItemKind::Note,
            "3" => ItemKind::Card,
            "4" => ItemKind::Identity,
            other => ItemKind::parse(other),
        };
        let mut item = VaultItem::new(kind, title);
        item.username = it
            .pointer("/login/username")
            .or_else(|| it.get("username"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        item.password = it
            .pointer("/login/password")
            .or_else(|| it.get("password"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        item.url = it
            .pointer("/login/uris/0/uri")
            .or_else(|| it.get("url"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        item.notes = it
            .get("notes")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        item.totp_secret = it
            .get("totp")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        // Card fields (Bitwarden / generic)
        item.card_number = it
            .pointer("/card/number")
            .or_else(|| it.get("card_number"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        item.card_expiry = it
            .pointer("/card/expiryMonth")
            .map(|_| String::new())
            .unwrap_or_default();
        if let Some(s) = it.get("folder").and_then(|x| x.as_str()) {
            if !s.is_empty() {
                item.folder = Some(s.to_string());
            }
        }
        items.push(item);
    }
    Ok(items)
}

/// Import KeePassX XML export (basic: Entry > String > Key/Value, plus Binary-less files).
pub fn import_keepass_xml(text: &str) -> Result<Vec<VaultItem>> {
    let doc = roxmltree::Document::parse(text).map_err(|e| UtilError::Parse(e.to_string()))?;
    let mut items = Vec::new();
    for entry in doc.descendants().filter(|n| n.has_tag_name("Entry")) {
        let mut fields: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for s in entry.children().filter(|n| n.has_tag_name("String")) {
            let key = s
                .children()
                .find(|n| n.has_tag_name("Key"))
                .and_then(|n| n.text())
                .unwrap_or("")
                .trim()
                .to_string();
            let val = s
                .children()
                .find(|n| n.has_tag_name("Value"))
                .and_then(|n| n.text())
                .unwrap_or("")
                .to_string();
            if !key.is_empty() {
                fields.insert(key, val);
            }
        }
        let title = fields.get("Title").cloned().unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let mut item = VaultItem::new(ItemKind::Login, title);
        item.username = fields.get("UserName").cloned().unwrap_or_default();
        item.password = fields.get("Password").cloned().unwrap_or_default();
        item.url = fields.get("URL").cloned().unwrap_or_default();
        item.notes = fields.get("Notes").cloned().unwrap_or_default();
        items.push(item);
    }
    Ok(items)
}

/// Sniff the format and import. `hint` may be "csv" | "json" | "keepass".
pub fn import_text(text: &str, hint: Option<&str>) -> Result<Vec<VaultItem>> {
    let h = hint.unwrap_or("").to_lowercase();
    let trimmed = text.trim_start();
    if h == "csv"
        || (!trimmed.starts_with('<') && !trimmed.starts_with('{') && !trimmed.starts_with('['))
    {
        import_csv(text)
    } else if h == "keepass" || trimmed.starts_with('<') {
        import_keepass_xml(text)
    } else {
        import_json_any(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_roundtrip() {
        let mut i = VaultItem::new(ItemKind::Login, "GitHub, Inc.");
        i.username = "ahmed@example.com".into();
        i.password = "s3cr3t!".into();
        i.url = "https://github.com".into();
        let csv = export_csv(&[i]);
        let back = import_csv(&csv).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].title, "GitHub, Inc.");
        assert_eq!(back[0].password, "s3cr3t!");
    }

    #[test]
    fn bitwarden_json_import() {
        let j = r#"{"encrypted":false,"items":[{"type":1,"name":"Mail","login":{"username":"a@b.c","password":"pw","uris":[{"uri":"https://mail.example.com"}]},"notes":"hi"}]}"#;
        let items = import_json_any(j).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].username, "a@b.c");
        assert_eq!(items[0].url, "https://mail.example.com");
    }

    #[test]
    fn keepass_xml_import() {
        let xml = r#"<KeePassFile><Root><Group><Entry><String><Key>Title</Key><Value>OldMail</Value></String><String><Key>UserName</Key><Value>u1</Value></String><String><Key>Password</Key><Value>p1</Value></String><String><Key>URL</Key><Value>https://old.example.com</Value></String><String><Key>Notes</Key><Value>n1</Value></String></Entry></Group></Root></KeePassFile>"#;
        let items = import_keepass_xml(xml).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].password, "p1");
    }
}
