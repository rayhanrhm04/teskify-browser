use crate::{error, report_evidence, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Fields {
    title: String,
    description: String,
    steps: String,
    expected: String,
    actual: String,
    status: String,
    severity: String,
    priority: String,
}

impl Fields {
    fn validate(&mut self) -> Result<()> {
        self.title = self.title.trim().to_owned();
        if self.title.is_empty() || self.title.chars().count() > 160 {
            return Err("Enter a summary of 1–160 characters".into());
        }
        if [&self.description, &self.steps, &self.expected, &self.actual]
            .iter()
            .any(|text| text.chars().count() > 8000)
        {
            return Err("Report fields can contain up to 8,000 characters each".into());
        }
        if !matches!(self.status.as_str(), "Open" | "In progress" | "Resolved")
            || !matches!(
                self.priority.as_str(),
                "Highest" | "High" | "Medium" | "Low" | "Lowest"
            )
            || !matches!(
                self.severity.as_str(),
                "Blocker" | "Critical" | "Major" | "Minor" | "Trivial"
            )
        {
            return Err("Select a valid status, priority, and severity".into());
        }
        Ok(())
    }
}

pub(crate) fn migrate(db: &Connection) -> Result<()> {
    let transaction = db.unchecked_transaction().map_err(error)?;
    transaction
        .execute_batch(
            "
        CREATE TABLE IF NOT EXISTS bug_reports(
            id INTEGER PRIMARY KEY,
            title TEXT NOT NULL,
            status TEXT NOT NULL,
            priority TEXT NOT NULL,
            fields_json TEXT NOT NULL,
            revision INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        PRAGMA user_version = 2;
    ",
        )
        .map_err(error)?;
    transaction.commit().map_err(error)
}

pub(crate) fn migrate_evidence(db: &Connection) -> Result<()> {
    let transaction = db.unchecked_transaction().map_err(error)?;
    transaction
        .execute_batch(
            "
        ALTER TABLE bug_reports ADD COLUMN context_json TEXT;
        CREATE TABLE bug_report_evidence(
            id INTEGER PRIMARY KEY,
            report_id INTEGER NOT NULL REFERENCES bug_reports(id),
            kind TEXT NOT NULL,
            label TEXT NOT NULL,
            timestamp REAL,
            png BLOB
        );
        CREATE INDEX bug_report_evidence_by_report ON bug_report_evidence(report_id);
        PRAGMA user_version = 3;
    ",
        )
        .map_err(error)?;
    transaction.commit().map_err(error)
}

pub(crate) fn migrate_report_ids(db: &Connection) -> Result<()> {
    let transaction = db.unchecked_transaction().map_err(error)?;
    transaction
        .execute_batch(
            "
        CREATE TABLE bug_report_sequence(
            singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
            last_id INTEGER NOT NULL
        );
        INSERT INTO bug_report_sequence SELECT 1, COALESCE(MAX(id), 0) FROM bug_reports;
        PRAGMA user_version = 4;
    ",
        )
        .map_err(error)?;
    transaction.commit().map_err(error)
}

fn report_id(data: &Value) -> Result<i64> {
    data["reportId"]
        .as_i64()
        .filter(|id| *id > 0)
        .ok_or_else(|| "Choose a report".into())
}

pub(crate) fn export_report(db: &Connection, data: &Value) -> Result<crate::report_export::Export> {
    let id = report_id(data)?;
    let report = read(db, id)?;
    let screenshot = if data["includeScreenshot"] == true {
        report["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["kind"] == "screenshot")
            .and_then(|item| item["key"].as_i64())
            .map(|key| report_evidence::attachment_bytes(db, id, key))
            .transpose()?
    } else {
        None
    };
    Ok(crate::report_export::Export {
        name: format!("BUG-{id}"),
        report,
        screenshot,
    })
}

pub(crate) fn export_reports(db: &Connection) -> Result<crate::report_export::ReportCollection> {
    let transaction = db.unchecked_transaction().map_err(error)?;
    let reports = collect_reports(&transaction)?;
    transaction.commit().map_err(error)?;
    Ok(reports)
}

pub(crate) fn export_html(
    db: &Connection,
    path: &std::path::Path,
    include_screenshots: bool,
) -> Result<(Value, crate::report_export::HtmlPreview)> {
    let transaction = db.unchecked_transaction().map_err(error)?;
    collect_reports(&transaction)?.save_html(path, include_screenshots, |id, key| {
        report_evidence::attachment_bytes(&transaction, id, key)
    })
}

fn collect_reports(db: &Connection) -> Result<crate::report_export::ReportCollection> {
    let ids = {
        let mut statement = db
            .prepare("SELECT id FROM bug_reports ORDER BY updated_at DESC, id DESC")
            .map_err(error)?;
        let ids = statement
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(error)?;
        ids.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?
    };
    if ids.is_empty() {
        return Err("There are no saved bug reports to export".into());
    }
    let reports = ids
        .into_iter()
        .map(|id| {
            Ok(crate::report_export::Export {
                name: format!("BUG-{id}"),
                report: read(db, id)?,
                screenshot: None,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(crate::report_export::ReportCollection(reports))
}

fn read(db: &Connection, id: i64) -> Result<Value> {
    let (fields, revision, created, updated, context) = db
        .query_row(
            "SELECT fields_json, revision, created_at, updated_at, context_json FROM bug_reports WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()
        .map_err(error)?
        .ok_or("Report not found")?;
    let fields: Fields = serde_json::from_str(&fields).map_err(error)?;
    let context: Option<Value> = context
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(error)?;
    Ok(
        json!({"id":id,"fields":fields,"revision":revision,"createdAt":created,"updatedAt":updated,
        "context":context,"evidence":report_evidence::items(db,id)?}),
    )
}

pub(crate) fn action(
    db: &Connection,
    action: &str,
    data: &Value,
    evidence: Option<report_evidence::Selection<'_>>,
) -> Result<Value> {
    match action {
        "bug-reports" => {
            let mut statement = db.prepare(
                "SELECT id, title, status, priority, updated_at FROM bug_reports ORDER BY updated_at DESC, id DESC LIMIT 101 OFFSET ?1"
            ).map_err(error)?;
            let offset = data["offset"].as_i64().unwrap_or(0).max(0);
            let rows = statement.query_map([offset], |row| Ok(json!({
                "id":row.get::<_,i64>(0)?, "title":row.get::<_,String>(1)?, "status":row.get::<_,String>(2)?,
                "priority":row.get::<_,String>(3)?, "updatedAt":row.get::<_,String>(4)?
            }))).map_err(error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
            Ok(json!({"rows":rows.iter().take(100).collect::<Vec<_>>(),"hasMore":rows.len()>100}))
        }
        "bug-report" => read(db, report_id(data)?),
        "delete-bug-report" => {
            let id = report_id(data)?;
            let revision = data["revision"]
                .as_i64()
                .filter(|revision| *revision > 0)
                .ok_or("Reload the report before deleting")?;
            let transaction = db.unchecked_transaction().map_err(error)?;
            transaction
                .execute("DELETE FROM bug_report_evidence WHERE report_id = ?1", [id])
                .map_err(error)?;
            let changed = transaction
                .execute(
                    "DELETE FROM bug_reports WHERE id = ?1 AND revision = ?2",
                    params![id, revision],
                )
                .map_err(error)?;
            if changed == 0 {
                return Err("This report changed or was deleted. Reopen the reports list.".into());
            }
            transaction.commit().map_err(error)?;
            Ok(Value::Null)
        }
        "report-attachment" => {
            let key = data["evidenceId"]
                .as_i64()
                .filter(|key| *key > 0)
                .ok_or("Choose an attachment")?;
            report_evidence::attachment(db, report_id(data)?, key)
        }
        "save-structured-report" => {
            let mut fields: Fields =
                serde_json::from_value(data["fields"].clone()).map_err(error)?;
            fields.validate()?;
            let body = serde_json::to_string(&fields).map_err(error)?;
            let transaction = db.unchecked_transaction().map_err(error)?;
            let id = if data["reportId"].is_null() {
                let context = evidence
                    .as_ref()
                    .map(|selection| selection.context.to_string());
                let id = transaction
                    .query_row(
                        "UPDATE bug_report_sequence SET last_id = last_id + 1 WHERE singleton = 1 AND last_id < ?1 RETURNING last_id",
                        [i64::MAX],
                        |row| row.get::<_, i64>(0),
                    )
                    .map_err(error)?;
                transaction.execute("INSERT INTO bug_reports(id,title,status,priority,fields_json,context_json) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![id,fields.title,fields.status,fields.priority,body,context]).map_err(error)?;
                id
            } else {
                if evidence.is_some() {
                    return Err("New evidence can only be attached when creating a report".into());
                }
                let id = report_id(data)?;
                let revision = data["revision"]
                    .as_i64()
                    .filter(|revision| *revision > 0)
                    .ok_or("Reload the report before editing")?;
                let changed = transaction.execute(
                    "UPDATE bug_reports SET title=?1,status=?2,priority=?3,fields_json=?4,revision=revision+1,updated_at=CURRENT_TIMESTAMP WHERE id=?5 AND revision=?6",
                    params![fields.title,fields.status,fields.priority,body,id,revision]
                ).map_err(error)?;
                if changed == 0 {
                    return Err("This report changed. Reopen it before saving again.".into());
                }
                id
            };
            if let Some(evidence) = evidence {
                report_evidence::add(&transaction, id, evidence)?;
            }
            report_evidence::remove(&transaction, id, data)?;
            let result = read(&transaction, id)?;
            transaction.commit().map_err(error)?;
            Ok(result)
        }
        _ => Err("Unknown report action".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    #[test]
    fn migrates_v1_and_preserves_reports_across_reopen() -> Result<()> {
        let directory = tempfile::tempdir().map_err(error)?;
        let seed = Connection::open(directory.path().join("browser.sqlite3")).map_err(error)?;
        seed.execute_batch(
            "
            CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO settings VALUES('appearance','dark');
            PRAGMA user_version = 1;
        ",
        )
        .map_err(error)?;
        drop(seed);
        let library = Library::open(directory.path())?;
        let mut fields = json!({"title":" Missing summary ","description":"Details","steps":"1. Open demo",
            "expected":"Visible","actual":"Blank","priority":"High","severity":"Major","status":"Open"});
        let report = library.action("save-structured-report", &json!({"fields":fields}))?;
        assert_eq!(report["fields"]["title"], "Missing summary");
        let id = report["id"].clone();
        drop(library);
        let library = Library::open(directory.path())?;
        assert_eq!(library.appearance()?, "dark");
        assert_eq!(
            library.action("bug-report", &json!({"reportId":id}))?,
            report
        );
        fields["status"] = json!("Resolved");
        let update = json!({"reportId":id,"revision":1,"fields":fields});
        assert_eq!(
            library.action("save-structured-report", &update)?["fields"]["status"],
            "Resolved"
        );
        assert!(library.action("save-structured-report", &update).is_err());
        assert_eq!(
            library.action("bug-reports", &json!({}))?["rows"][0]["id"],
            id
        );
        assert!(Library::temporary()?
            .action("bug-report", &json!({"reportId":id}))
            .is_err());
        Ok(())
    }

    #[test]
    fn collection_covers_every_page_and_delete_preserves_report_ids() -> Result<()> {
        let directory = tempfile::tempdir().map_err(error)?;
        let path = directory.path().join("reports.sqlite3");
        let db = Connection::open(&path).map_err(error)?;
        migrate(&db)?;
        migrate_evidence(&db)?;
        let fields = json!({"title":"Fixture","description":"","steps":"","expected":"",
            "actual":"","priority":"High","severity":"Major","status":"Open"});
        db.execute(
            "INSERT INTO bug_reports(id,title,status,priority,fields_json) VALUES(41,'Fixture','Open','High',?1)",
            [fields.to_string()],
        ).map_err(error)?;
        migrate_report_ids(&db)?;
        for _ in 0..100 {
            action(
                &db,
                "save-structured-report",
                &json!({"fields":fields}),
                None,
            )?;
        }
        assert_eq!(
            action(&db, "bug-reports", &json!({}), None)?["hasMore"],
            true
        );
        let collection = export_reports(&db)?;
        assert_eq!(collection.0.len(), 101);
        assert_eq!(collection.0[0].name, "BUG-141");
        assert_eq!(collection.0[100].name, "BUG-41");
        db.execute(
            "INSERT INTO bug_report_evidence(report_id,kind,label,png) VALUES(141,'screenshot','Fixture',X'00')",
            [],
        ).map_err(error)?;
        assert!(action(
            &db,
            "delete-bug-report",
            &json!({"reportId":141,"revision":2}),
            None
        )
        .is_err());
        assert_eq!(read(&db, 141)?["evidence"].as_array().unwrap().len(), 1);
        action(
            &db,
            "delete-bug-report",
            &json!({"reportId":141,"revision":1}),
            None,
        )?;
        drop(db);

        let db = Connection::open(path).map_err(error)?;
        assert!(read(&db, 141).is_err());
        assert_eq!(read(&db, 41)?["fields"]["title"], "Fixture");
        let attachments: i64 = db
            .query_row("SELECT COUNT(*) FROM bug_report_evidence", [], |row| {
                row.get(0)
            })
            .map_err(error)?;
        assert_eq!(attachments, 0);
        assert_eq!(export_reports(&db)?.0.len(), 100);
        assert_eq!(
            action(
                &db,
                "save-structured-report",
                &json!({"fields":fields}),
                None
            )?["id"],
            142
        );
        Ok(())
    }
}
