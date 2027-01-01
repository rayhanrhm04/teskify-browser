use crate::{error, permitted, productivity, tab_tools, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::HashSet, io::Read, path::Path, sync::Mutex};
use tauri::{AppHandle, Manager, Url};

pub struct Library(
    Mutex<Connection>,
    Mutex<Option<Import>>,
    Mutex<Option<crate::report_export::HtmlPreview>>,
);

struct Import {
    history: bool,
    rows: Vec<(String, String, String)>,
    skipped: usize,
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    title: String,
    url: String,
    date: String,
}

impl Library {
    pub(crate) fn export_report(&self, data: &Value) -> Result<crate::report_export::Export> {
        let db = self.0.lock().map_err(error)?;
        crate::reports::export_report(&db, data)
    }

    pub(crate) fn export_reports(&self) -> Result<crate::report_export::ReportCollection> {
        let db = self.0.lock().map_err(error)?;
        crate::reports::export_reports(&db)
    }

    pub(crate) fn export_html(&self, path: &Path, include_screenshots: bool) -> Result<Value> {
        let db = self.0.lock().map_err(error)?;
        let (output, preview) = crate::reports::export_html(&db, path, include_screenshots)?;
        *self.2.lock().map_err(error)? = Some(preview);
        Ok(output)
    }

    pub(crate) fn open_report_html(&self) -> Result<Value> {
        self.2
            .lock()
            .map_err(error)?
            .as_mut()
            .ok_or("Export an offline HTML bundle first")?
            .open()
    }

    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(error)?;
        Self::initialize(Connection::open(dir.join("browser.sqlite3")).map_err(error)?)
    }

    pub fn temporary() -> Result<Self> {
        Self::initialize(Connection::open_in_memory().map_err(error)?)
    }

    fn initialize(connection: Connection) -> Result<Self> {
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(error)?;
        match version {
            0 => connection.execute_batch("
                BEGIN;
                CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, title TEXT NOT NULL, url TEXT NOT NULL UNIQUE, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
                CREATE TABLE history(id INTEGER PRIMARY KEY, title TEXT NOT NULL, url TEXT NOT NULL, visited_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
                CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                PRAGMA user_version = 1;
                COMMIT;
            ").map_err(error)?,
            1..=4 => {}
            _ => return Err("Browser data was created by a newer version of Teskify".into()),
        }
        if version < 2 {
            crate::reports::migrate(&connection)?;
        }
        if version < 3 {
            crate::reports::migrate_evidence(&connection)?;
        }
        if version < 4 {
            crate::reports::migrate_report_ids(&connection)?;
        }
        Ok(Self(
            Mutex::new(connection),
            Mutex::new(None),
            Mutex::new(None),
        ))
    }

    pub fn visit(&self, url: &str, title: &str) -> Result<()> {
        self.0
            .lock()
            .map_err(error)?
            .execute(
                "INSERT INTO history(title,url) VALUES(?1,?2)",
                params![title, url],
            )
            .map_err(error)?;
        Ok(())
    }

    pub fn appearance(&self) -> Result<String> {
        let db = self.0.lock().map_err(error)?;
        let mode: Option<String> = db
            .query_row(
                "SELECT value FROM settings WHERE key='appearance'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(error)?;
        Ok(mode
            .filter(|mode| matches!(mode.as_str(), "light" | "dark" | "system"))
            .unwrap_or_else(|| "system".into()))
    }

    pub fn save_appearance(&self, mode: &str) -> Result<()> {
        self.0.lock().map_err(error)?.execute(
            "INSERT INTO settings(key,value) VALUES('appearance',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [mode],
        ).map_err(error)?;
        Ok(())
    }

    pub fn action(&self, action: &str, data: &Value) -> Result<Value> {
        let db = self.0.lock().map_err(error)?;
        match action {
            "bug-reports"
            | "bug-report"
            | "delete-bug-report"
            | "report-attachment"
            | "save-structured-report" => crate::reports::action(&db, action, data, None),
            "qa-environments" => {
                let mut query = db.prepare("SELECT substr(key,16),value FROM settings WHERE key GLOB 'qa_environment_*'").map_err(error)?;
                let rows = query
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(error)?;
                let mut environments = serde_json::Map::new();
                for row in rows {
                    let (name, url) = row.map_err(error)?;
                    if tab_tools::environment_name(&json!(name)).is_ok()
                        && tab_tools::environment_url(&url).is_ok()
                    {
                        environments.insert(name, json!(url));
                    }
                }
                Ok(Value::Object(environments))
            }
            "qa-save-environment" => {
                let name = tab_tools::environment_name(&data["name"])?;
                let key = format!("qa_environment_{name}");
                let url = data["url"].as_str().ok_or("Enter a base URL")?;
                if url.trim().is_empty() {
                    db.execute("DELETE FROM settings WHERE key=?1", [key])
                        .map_err(error)?;
                } else {
                    let url = tab_tools::environment_url(url)?;
                    db.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                        params![key,url.as_str()]).map_err(error)?;
                }
                Ok(Value::Null)
            }
            "bookmarks" | "history" => {
                let query = data["query"].as_str().unwrap_or("").trim();
                let sql = if action == "bookmarks" {
                    "SELECT id,title,url,created_at FROM bookmarks WHERE instr(lower(title),lower(?1)) OR instr(lower(url),lower(?1)) ORDER BY id DESC LIMIT 300"
                } else {
                    "SELECT id,title,url,visited_at FROM history WHERE instr(lower(title),lower(?1)) OR instr(lower(url),lower(?1)) ORDER BY id DESC LIMIT 300"
                };
                let mut statement = db.prepare(sql).map_err(error)?;
                let rows = statement
                    .query_map([query], |r| {
                        Ok(Entry {
                            id: r.get(0)?,
                            title: r.get(1)?,
                            url: r.get(2)?,
                            date: r.get(3)?,
                        })
                    })
                    .map_err(error)?
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(error)?;
                Ok(json!(rows))
            }
            "save-bookmark" => {
                let url = data["url"]
                    .as_str()
                    .ok_or("Address required")?
                    .trim()
                    .parse::<Url>()
                    .map_err(error)?;
                if !permitted(&url) {
                    return Err("Use an allowed HTTP or HTTPS address".into());
                }
                let title = data["title"].as_str().unwrap_or("").trim();
                let title = if title.is_empty() {
                    url.host_str().unwrap_or(url.as_str())
                } else {
                    title
                };
                if let Some(id) = data["entryId"].as_i64() {
                    if db
                        .execute(
                            "UPDATE bookmarks SET title=?1,url=?2 WHERE id=?3",
                            params![title, url.as_str(), id],
                        )
                        .map_err(error)?
                        == 0
                    {
                        return Err("Bookmark no longer exists".into());
                    }
                } else {
                    db.execute("INSERT INTO bookmarks(title,url) VALUES(?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title", params![title,url.as_str()]).map_err(error)?;
                }
                Ok(Value::Null)
            }
            "delete-bookmark" | "delete-visit" => {
                let id = data["entryId"].as_i64().ok_or("Entry required")?;
                let sql = if action == "delete-bookmark" {
                    "DELETE FROM bookmarks WHERE id=?1"
                } else {
                    "DELETE FROM history WHERE id=?1"
                };
                db.execute(sql, [id]).map_err(error)?;
                Ok(Value::Null)
            }
            "clear-history" => {
                let removed = db.execute("DELETE FROM history", []).map_err(error)?;
                Ok(json!({"removed":removed}))
            }
            "reset-preferences" => {
                db.execute(
                    "DELETE FROM settings WHERE key IN ('search_engine','custom_search')",
                    [],
                )
                .map_err(error)?;
                Ok(Value::Null)
            }
            "settings" => {
                let mut statement = db
                    .prepare("SELECT value FROM settings WHERE key='search_engine'")
                    .map_err(error)?;
                let search: Option<String> = statement
                    .query([])
                    .map_err(error)?
                    .next()
                    .map_err(error)?
                    .map(|r| r.get(0))
                    .transpose()
                    .map_err(error)?;
                let custom: Option<String> = db
                    .query_row(
                        "SELECT value FROM settings WHERE key='custom_search'",
                        [],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(error)?;
                Ok(
                    json!({"searchEngine":search.as_deref().unwrap_or("duckduckgo"),"customSearch":custom}),
                )
            }
            "save-settings" => {
                let search = data["searchEngine"]
                    .as_str()
                    .filter(|s| matches!(*s, "duckduckgo" | "google" | "bing" | "custom"))
                    .ok_or("Choose a listed search engine")?;
                let tx = db.unchecked_transaction().map_err(error)?;
                if search == "custom" {
                    let template = data["customSearch"]
                        .as_str()
                        .ok_or("Enter a search URL containing {searchTerms}")?;
                    if !valid_template(template) {
                        return Err("Use a valid HTTP(S) search URL with one {searchTerms} placeholder in the query".into());
                    }
                    tx.execute("INSERT INTO settings(key,value) VALUES('custom_search',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[template]).map_err(error)?;
                }
                tx.execute("INSERT INTO settings(key,value) VALUES('search_engine',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[search]).map_err(error)?;
                tx.commit().map_err(error)?;
                Ok(Value::Null)
            }
            _ => Err("Unknown library action".into()),
        }
    }

    pub(crate) fn save_report_with_evidence(
        &self,
        data: &Value,
        evidence: crate::report_evidence::Selection<'_>,
    ) -> Result<Value> {
        let db = self.0.lock().map_err(error)?;
        crate::reports::action(&db, "save-structured-report", data, Some(evidence))
    }

    pub fn file_action(&self, app: &AppHandle, action: &str, data: &Value) -> Result<Value> {
        match action {
            "preview-import" => {
                *self.1.lock().map_err(error)? = None;
                let history = data["kind"].as_str() == Some("history");
                let (label, ext) = if history {
                    ("History CSV", "csv")
                } else {
                    ("Bookmarks HTML", "html")
                };
                let window = app.get_window("main").ok_or("Missing window")?;
                let Some(path) = (if let Some(directory) = productivity::test_exports() {
                    Some(directory.join(format!("import.{ext}")))
                } else {
                    rfd::FileDialog::new()
                        .set_parent(&window)
                        .add_filter(label, &[ext])
                        .pick_file()
                }) else {
                    return Ok(Value::Null);
                };
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .map_err(error)?
                    .take(4 * 1024 * 1024 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(error)?;
                if bytes.len() > 4 * 1024 * 1024 {
                    return Err("Import file is larger than 4 MiB".into());
                }
                let text = std::str::from_utf8(&bytes)
                    .map_err(error)?
                    .trim_start_matches('\u{feff}');
                let mut import = Import {
                    history,
                    rows: vec![],
                    skipped: 0,
                };
                let mut seen = HashSet::new();
                let db = self.0.lock().map_err(error)?;
                let mut add = |title: &str, url: &str, date: &str| -> Result<()> {
                    let date = if history {
                        db.query_row("SELECT datetime(?1)", [date], |r| {
                            r.get::<_, Option<String>>(0)
                        })
                        .map_err(error)?
                    } else {
                        Some(String::new())
                    };
                    let url = Url::parse(url).ok().filter(|u| {
                        permitted(u)
                            && u.username().is_empty()
                            && u.password().is_none()
                            && u.as_str().len() <= 4096
                    });
                    match (url, date) {
                        (Some(url), Some(date))
                            if seen.insert((url.to_string(), date.clone()))
                                && import.rows.len() < 5000 =>
                        {
                            import
                                .rows
                                .push((title.chars().take(512).collect(), url.into(), date));
                        }
                        _ => import.skipped += 1,
                    }
                    Ok(())
                };
                if history {
                    let mut reader = csv::Reader::from_reader(text.as_bytes());
                    if !reader
                        .headers()
                        .map_err(error)?
                        .iter()
                        .eq(["url", "title", "visited_at"])
                    {
                        return Err("Expected CSV columns url,title,visited_at".into());
                    }
                    for row in reader.records() {
                        let row = row.map_err(error)?;
                        add(&row[1], &row[0], &row[2])?;
                    }
                } else {
                    let document = scraper::Html::parse_document(text);
                    let links = scraper::Selector::parse("dl a[href]").map_err(error)?;
                    for link in document.select(&links) {
                        add(
                            &link.text().collect::<String>(),
                            link.value().attr("href").unwrap_or(""),
                            "",
                        )?;
                    }
                }
                let report = json!({"ready":import.rows.len(),"skipped":import.skipped});
                *self.1.lock().map_err(error)? = Some(import);
                Ok(report)
            }
            "cancel-import" => {
                *self.1.lock().map_err(error)? = None;
                Ok(Value::Null)
            }
            "commit-import" => {
                let import = self
                    .1
                    .lock()
                    .map_err(error)?
                    .take()
                    .ok_or("No import preview")?;
                let mut db = self.0.lock().map_err(error)?;
                let tx = db.transaction().map_err(error)?;
                let mut count = 0;
                for (title, url, date) in import.rows {
                    count += if import.history {
                        tx.execute("INSERT INTO history(title,url,visited_at) SELECT ?1,?2,?3 WHERE NOT EXISTS (SELECT 1 FROM history WHERE url=?2 AND visited_at=?3)",params![title,url,date])
                    } else {
                        tx.execute("INSERT OR IGNORE INTO bookmarks(title,url) VALUES(?1,?2)",params![title,url])
                    }.map_err(error)?;
                }
                tx.commit().map_err(error)?;
                Ok(json!({"imported":count}))
            }
            "export-bookmarks" => {
                let Some(path) = productivity::save_path(
                    app,
                    "Bookmarks HTML",
                    "html",
                    "teskify-bookmarks.html",
                )?
                else {
                    return Ok(Value::Null);
                };
                let db = self.0.lock().map_err(error)?;
                let mut statement = db
                    .prepare("SELECT title,url FROM bookmarks ORDER BY id")
                    .map_err(error)?;
                let mut rows = statement.query([]).map_err(error)?;
                let mut html = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
                while let Some(row) = rows.next().map_err(error)? {
                    let title: String = row.get(0).map_err(error)?;
                    let url: String = row.get(1).map_err(error)?;
                    html.push_str(&format!(
                        "  <DT><A HREF=\"{}\">{}</A>\n",
                        escape(&url),
                        escape(&title)
                    ));
                }
                html.push_str("</DL><p>\n");
                std::fs::write(&path, html).map_err(error)?;
                Ok(json!({"file":path}))
            }
            _ => Err("Unknown browser file action".into()),
        }
    }
}

fn valid_template(template: &str) -> bool {
    if template.len() > 2048 || template.matches("{searchTerms}").count() != 1 {
        return false;
    }
    let Ok(url) = Url::parse(&template.replace("{searchTerms}", "TESKIFYQUERY")) else {
        return false;
    };
    permitted(&url)
        && url.username().is_empty()
        && url.password().is_none()
        && url
            .query()
            .is_some_and(|query| query.contains("TESKIFYQUERY"))
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
