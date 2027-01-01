use super::{
    choose_file, destination_problem, error, staging_problem, AppHandle, Path, PathBuf,
    ReportCollection, Result, Write,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::{fs::File, io::Seek};
use tempfile::TempDir;
use zip::{write::SimpleFileOptions, ZipWriter};

const HEADER: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Teskify bug reports</title>
<style>
:root { color-scheme: light dark; font-family: system-ui, sans-serif }
body { margin: 2rem auto; max-width: 65rem; padding: 0 1.25rem; line-height: 1.5; overflow-wrap: anywhere }
section { border-top: 1px solid GrayText; margin-top: 2rem }
dd { margin: 0 0 .7rem; white-space: pre-wrap }
dt { font-weight: 600 }
img { display: block; width: auto; max-width: 100%; margin-top: .5rem }
</style></head><body>
<header><h1>Teskify bug reports</h1></header>
<nav aria-label="Report index"><h2>Report index</h2><ul>
"#;

pub(crate) fn choose_html_path(app: &AppHandle) -> Result<Option<PathBuf>> {
    choose_file(app, "Offline HTML bundle", "zip", "teskify-bug-reports")
}

pub(crate) struct HtmlPreview {
    archive: Option<File>,
    directory: Option<TempDir>,
}

impl HtmlPreview {
    pub(crate) fn open(&mut self) -> Result<Value> {
        if self.directory.is_none() {
            let directory = tempfile::Builder::new()
                .prefix("teskify-html-")
                .tempdir()
                .map_err(error)?;
            let archive = self.archive.as_mut().ok_or("HTML preview is unavailable")?;
            zip::ZipArchive::new(archive)
                .map_err(error)?
                .extract(directory.path())
                .map_err(error)?;
            self.directory = Some(directory);
            self.archive = None;
        }
        let index = self
            .directory
            .as_ref()
            .ok_or("HTML preview is unavailable")?
            .path()
            .join("index.html");
        if !index.is_file() {
            return Err("The exported HTML report is unavailable".into());
        }
        if super::productivity::test_exports().is_none() {
            open_in_browser(&index)?;
        }
        Ok(json!({"file":index}))
    }
}

fn open_in_browser(path: &Path) -> Result<()> {
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let path = HSTRING::from(path.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(
            "Windows could not open the report. Check the default app for HTML files.".into(),
        );
    }
    Ok(())
}

impl ReportCollection {
    pub(crate) fn save_html(
        &self,
        path: &Path,
        include_screenshots: bool,
        attachment_bytes: impl Fn(i64, i64) -> Result<Vec<u8>>,
    ) -> Result<(Value, HtmlPreview)> {
        let parent = path.parent().ok_or("Choose an export folder")?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(staging_problem)?;
        let mut zip = ZipWriter::new(file.as_file_mut());
        let options = SimpleFileOptions::default();
        let mut attachments = BTreeMap::<i64, Vec<String>>::new();
        if include_screenshots {
            for export in &self.0 {
                let id = export.report["id"].as_i64().ok_or("Invalid report ID")?;
                for item in export.report["evidence"].as_array().into_iter().flatten() {
                    if item["kind"] == "screenshot" {
                        let key = item["key"].as_i64().ok_or("Invalid screenshot ID")?;
                        let path = format!("attachments/bug-{id}-{key}.png");
                        let bytes = attachment_bytes(id, key)?;
                        zip.start_file(&path, options).map_err(error)?;
                        zip.write_all(&bytes).map_err(error)?;
                        attachments.entry(id).or_default().push(path);
                    }
                }
            }
        }
        zip.start_file("index.html", options).map_err(error)?;
        self.write_index(&mut zip, &attachments).map_err(error)?;
        zip.finish().map_err(error)?;
        file.as_file().sync_all().map_err(error)?;
        let mut archive = tempfile::tempfile().map_err(error)?;
        file.as_file_mut().rewind().map_err(error)?;
        std::io::copy(file.as_file_mut(), &mut archive).map_err(error)?;
        file.persist(path)
            .map_err(|reason| destination_problem(&reason.error))?;
        Ok((
            json!({"file":path,"count":self.0.len()}),
            HtmlPreview {
                archive: Some(archive),
                directory: None,
            },
        ))
    }

    fn write_index(
        &self,
        html: &mut impl Write,
        attachments: &BTreeMap<i64, Vec<String>>,
    ) -> std::io::Result<()> {
        html.write_all(HEADER.as_bytes())?;
        for export in &self.0 {
            let id = export.report["id"].as_i64().unwrap_or_default();
            let summary = escape(
                export.report["fields"]["title"]
                    .as_str()
                    .unwrap_or_default(),
            );
            writeln!(
                html,
                r##"<li><a href="#bug-{id}">BUG-{id} · {summary}</a></li>"##
            )?;
        }
        html.write_all(b"</ul></nav>\n<main>\n")?;
        for export in &self.0 {
            let id = export.report["id"].as_i64().unwrap_or_default();
            writeln!(html, r#"<section id="bug-{id}"><h2>BUG-{id}</h2>"#)?;
            fields(html, "Report details", export.fields())?;
            fields(html, "Environment", export.context())?;
            fields(
                html,
                "Evidence",
                export
                    .evidence()
                    .map(|(kind, label)| (kind, label.to_owned()))
                    .collect(),
            )?;
            for path in attachments.get(&id).into_iter().flatten() {
                writeln!(
                    html,
                    r#"<p><a href="{path}">Open viewport screenshot</a><img src="{path}" alt="Viewport screenshot for BUG-{id}"></p>"#
                )?;
            }
            html.write_all(b"</section>\n")?;
        }
        html.write_all(b"</main></body></html>\n")
    }
}

fn fields(html: &mut impl Write, heading: &str, rows: Vec<(&str, String)>) -> std::io::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    writeln!(html, "<h3>{heading}</h3><dl>")?;
    for (label, text) in rows {
        writeln!(html, "<dt>{}</dt><dd>{}</dd>", escape(label), escape(&text))?;
    }
    html.write_all(b"</dl>\n")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report_export::Export;

    #[test]
    fn screenshots_are_opt_in_and_attachment_failure_preserves_existing_bundle() -> Result<()> {
        let folder = tempfile::tempdir().map_err(error)?;
        let path = folder.path().join("reports.zip");
        let collection = ReportCollection(vec![Export {
            name: "BUG-1".into(),
            report: json!({"id":1,"fields":{"title":"<script>&"},"evidence":[{"key":1,"kind":"screenshot","label":"Fixture"}]}),
            screenshot: None,
        }]);
        collection.save_html(&path, false, |_, _| {
            panic!("Screenshot read without consent")
        })?;
        let before = std::fs::read(&path).map_err(error)?;
        {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&before)).map_err(error)?;
            assert_eq!(zip.len(), 1);
            assert!(zip.by_name("index.html").is_ok());
        }
        assert!(collection
            .save_html(&path, true, |_, _| Err("Fixture read failure".into()))
            .is_err());
        assert_eq!(std::fs::read(path).map_err(error)?, before);
        assert_eq!(std::fs::read_dir(folder.path()).map_err(error)?.count(), 1);
        Ok(())
    }
}
