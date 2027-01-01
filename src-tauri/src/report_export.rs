use crate::{error, productivity, qa_capture, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use rust_xlsxwriter::{Format as CellFormat, Image, Workbook, Worksheet};
use serde_json::{json, Value};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

#[path = "report_html.rs"]
mod html;
pub(crate) use html::{choose_html_path, HtmlPreview};

fn destination_blocked(reason: &io::Error) -> bool {
    reason.kind() == io::ErrorKind::PermissionDenied
        || matches!(reason.raw_os_error(), Some(32 | 33))
}

fn staging_problem(reason: io::Error) -> String {
    if destination_blocked(&reason) {
        "This folder is not writable. Export again and choose Downloads or Documents.".into()
    } else if matches!(
        reason.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    ) || reason.raw_os_error() == Some(267)
    {
        "The export folder is unavailable. Export again and choose an existing folder.".into()
    } else {
        error(reason)
    }
}

fn destination_problem(reason: &io::Error) -> String {
    if destination_blocked(reason) {
        "Teskify could not replace this file. Close it if it is open, or choose another filename or folder.".into()
    } else {
        error(reason)
    }
}

pub(crate) struct Export {
    pub name: String,
    pub report: Value,
    pub screenshot: Option<Vec<u8>>,
}

pub(crate) struct ReportCollection(pub Vec<Export>);

const REPORT_FIELDS: [(&str, &str, u16); 8] = [
    ("title", "Summary", 36),
    ("status", "Status", 14),
    ("priority", "Priority", 12),
    ("severity", "Severity", 12),
    ("description", "Description", 48),
    ("steps", "Steps to reproduce", 48),
    ("expected", "Expected result", 36),
    ("actual", "Actual result", 36),
];

#[derive(Clone, Copy)]
pub(crate) enum Format {
    Excel,
    Json,
    Markdown,
}

impl Format {
    pub(crate) fn parse(data: &Value) -> Result<Self> {
        match data["format"].as_str() {
            Some("xlsx") => Ok(Self::Excel),
            Some("json") => Ok(Self::Json),
            Some("md") => Ok(Self::Markdown),
            _ => Err("Choose Excel, JSON, or Markdown".into()),
        }
    }

    fn file_type(self) -> (&'static str, &'static str) {
        match self {
            Self::Excel => ("Excel workbook", "xlsx"),
            Self::Json => ("JSON document", "json"),
            Self::Markdown => ("Markdown document", "md"),
        }
    }
}

fn choose_path(app: &AppHandle, format: Format, name: &str) -> Result<Option<PathBuf>> {
    let (label, extension) = format.file_type();
    choose_file(app, label, extension, name)
}

fn choose_file(
    app: &AppHandle,
    label: &str,
    extension: &str,
    name: &str,
) -> Result<Option<PathBuf>> {
    let paths = app.path();
    let directory = [paths.download_dir(), paths.document_dir(), paths.home_dir()]
        .into_iter()
        .filter_map(std::result::Result::ok)
        .find(|path| path.is_dir());
    productivity::save_path_in(
        app,
        label,
        extension,
        &format!("{name}.{extension}"),
        directory.as_deref(),
    )
}

impl ReportCollection {
    pub(crate) fn choose_destination(self, app: &AppHandle, format: Format) -> Result<Value> {
        let Some(path) = choose_path(app, format, "teskify-bug-reports")? else {
            return Ok(Value::Null);
        };
        let count = self.0.len();
        let mut file =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Choose an export folder")?)
                .map_err(staging_problem)?;
        match format {
            Format::Excel => self.excel(&mut file)?,
            Format::Json => {
                let reports = self
                    .0
                    .into_iter()
                    .map(|export| {
                        let mut report = export.report;
                        report["reportKey"] = json!(export.name);
                        report
                    })
                    .collect::<Vec<_>>();
                #[derive(serde::Serialize)]
                struct Document {
                    reports: Vec<Value>,
                }
                serde_json::to_writer_pretty(&mut file, &Document { reports }).map_err(error)?;
            }
            Format::Markdown => {
                file.write_all(b"# Bug reports\n\n").map_err(error)?;
                for export in &self.0 {
                    let mut content = format!("## {}\n\n", export.name);
                    export.markdown_body(&mut content, "###", None);
                    file.write_all(content.as_bytes()).map_err(error)?;
                }
            }
        }
        file.as_file().sync_all().map_err(error)?;
        file.persist(&path)
            .map_err(|reason| destination_problem(&reason.error))?;
        Ok(json!({"file":path,"count":count}))
    }

    fn excel(&self, file: impl Write + Send) -> Result<()> {
        let mut book = Workbook::new();
        let mut columns = vec![("Report", 14)];
        columns.extend(REPORT_FIELDS.map(|(_, label, width)| (label, width)));
        columns.extend([("Created (UTC)", 23), ("Updated (UTC)", 23)]);
        write_table(
            book.add_worksheet(),
            "Bug reports",
            &columns,
            self.0.iter().map(|export| {
                let mut row = vec![export.name.as_str()];
                row.extend(
                    REPORT_FIELDS
                        .map(|(key, _, _)| export.report["fields"][key].as_str().unwrap_or("")),
                );
                row.extend(
                    ["createdAt", "updatedAt"].map(|key| export.report[key].as_str().unwrap_or("")),
                );
                row
            }),
        )?;
        let context = self.0.iter().flat_map(|export| {
            export
                .context()
                .into_iter()
                .map(|(label, text)| [export.name.clone(), label.to_owned(), text])
        });
        let mut context = context.peekable();
        if context.peek().is_some() {
            write_table(
                book.add_worksheet(),
                "Environment",
                &[("Report", 14), ("Field", 24), ("Value", 76)],
                context,
            )?;
        }
        let evidence = self.0.iter().flat_map(|export| {
            export
                .evidence()
                .map(|(kind, label)| [export.name.as_str(), kind, label])
        });
        let mut evidence = evidence.peekable();
        if evidence.peek().is_some() {
            write_table(
                book.add_worksheet(),
                "Evidence",
                &[("Report", 14), ("Type", 16), ("Details", 86)],
                evidence,
            )?;
        }
        book.save_to_writer(file).map_err(error)
    }
}

fn write_table(
    sheet: &mut Worksheet,
    name: &str,
    columns: &[(&str, u16)],
    rows: impl IntoIterator<Item = impl IntoIterator<Item = impl AsRef<str>>>,
) -> Result<()> {
    let heading = CellFormat::new().set_bold();
    let text = CellFormat::new()
        .set_text_wrap()
        .set_align(rust_xlsxwriter::FormatAlign::Top);
    sheet.set_name(name).map_err(error)?;
    sheet.set_freeze_panes(1, 0).map_err(error)?;
    for (column, &(label, width)) in columns.iter().enumerate() {
        sheet
            .set_column_width(column as u16, width)
            .map_err(error)?;
        sheet
            .write_string_with_format(0, column as u16, label, &heading)
            .map_err(error)?;
    }
    let mut last_row = 0;
    for (index, values) in rows.into_iter().enumerate() {
        last_row = index as u32 + 1;
        let mut height = 1;
        for (column, (value, &(_, width))) in values.into_iter().zip(columns).enumerate() {
            let value = value.as_ref();
            let lines = value
                .lines()
                .map(|line| line.chars().count().max(1).div_ceil(width.into()))
                .sum::<usize>();
            height = height.max(lines);
            sheet
                .write_string_with_format(last_row, column as u16, value, &text)
                .map_err(error)?;
        }
        sheet
            .set_row_height(last_row, 15.0 * height.min(22) as f64 + 4.0)
            .map_err(error)?;
    }
    sheet
        .autofilter(0, 0, last_row, columns.len() as u16 - 1)
        .map_err(error)?;
    Ok(())
}

impl Export {
    pub(crate) fn quick_note(data: &Value, page: &str) -> Result<Self> {
        let title = data["title"].as_str().unwrap_or("").trim();
        if title.is_empty() || title.chars().count() > 160 {
            return Err("Enter a title of 1–160 characters".into());
        }
        let notes = data["notes"].as_str().unwrap_or("");
        if notes.chars().count() > 8000 {
            return Err("Notes can contain up to 8,000 characters".into());
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(error)?
            .as_millis() as u64;
        Ok(Self {
            name: format!("teskify-note-{timestamp}"),
            screenshot: None,
            report: json!({
                "fields":{"title":title,"description":notes},
                "context":{"url":qa_capture::safe_url(page),"capturedAt":timestamp},
                "evidence":[]
            }),
        })
    }

    pub(crate) fn choose_destination(self, app: &AppHandle, format: Format) -> Result<Value> {
        let Some(path) = choose_path(app, format, &self.name)? else {
            return Ok(Value::Null);
        };
        self.save(&path, format)
    }

    fn save(self, path: &Path, format: Format) -> Result<Value> {
        let parent = path.parent().ok_or("Choose an export folder")?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(staging_problem)?;
        let mut sidecar = None;
        match format {
            Format::Excel => self.excel(&mut file)?,
            Format::Json => {
                let mut document = self.report;
                document["reportKey"] = json!(self.name);
                if let Some(screenshot) = self.screenshot {
                    document["attachments"] = json!([{"name":"viewport.png","mediaType":"image/png","base64":STANDARD.encode(screenshot)}]);
                }
                serde_json::to_writer_pretty(&mut file, &document).map_err(error)?;
            }
            Format::Markdown => {
                if let Some(screenshot) = self.screenshot.as_deref() {
                    let mut image = tempfile::Builder::new()
                        .prefix("teskify-screenshot-")
                        .suffix(".png")
                        .tempfile_in(parent)
                        .map_err(staging_problem)?;
                    image.write_all(screenshot).map_err(error)?;
                    image.as_file().sync_all().map_err(error)?;
                    sidecar = Some(image);
                }
                let filename = sidecar
                    .as_ref()
                    .and_then(|image| image.path().file_name())
                    .and_then(|name| name.to_str());
                file.write_all(self.markdown(filename).as_bytes())
                    .map_err(error)?;
            }
        }
        file.as_file().sync_all().map_err(error)?;
        let attachment = sidecar
            .map(|image| image.keep().map(|(_, path)| path).map_err(error))
            .transpose()?;
        if let Err(reason) = file.persist(path) {
            if let Some(attachment) = attachment {
                let _ = std::fs::remove_file(attachment);
            }
            return Err(destination_problem(&reason.error));
        }
        Ok(json!({"file":path,"attachment":attachment}))
    }

    fn fields(&self) -> Vec<(&'static str, String)> {
        let mut rows = vec![("Report", self.name.clone())];
        for (key, label, _) in REPORT_FIELDS {
            if let Some(text) = self.report["fields"][key]
                .as_str()
                .filter(|text| !text.is_empty())
            {
                rows.push((label, text.to_owned()));
            }
        }
        for (key, label) in [
            ("createdAt", "Created (UTC)"),
            ("updatedAt", "Updated (UTC)"),
        ] {
            if let Some(text) = self.report[key].as_str() {
                rows.push((label, text.to_owned()));
            }
        }
        rows
    }

    fn context(&self) -> Vec<(&'static str, String)> {
        let context = &self.report["context"];
        let mut rows = Vec::new();
        for (key, label) in [
            ("url", "Page"),
            ("os", "OS"),
            ("appVersion", "Teskify version"),
            ("webviewVersion", "WebView2 version"),
        ] {
            if let Some(text) = context[key].as_str() {
                rows.push((label, text.to_owned()));
            }
        }
        if let Some(ms) = context["capturedAt"].as_u64() {
            rows.push(("Captured (Unix ms)", ms.to_string()));
        }
        if let (Some(width), Some(height)) = (context["width"].as_u64(), context["height"].as_u64())
        {
            rows.push(("Viewport", format!("{width} × {height} CSS px")));
        }
        rows
    }

    fn evidence(&self) -> impl Iterator<Item = (&str, &str)> {
        self.report["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| Some((row["kind"].as_str()?, row["label"].as_str()?)))
    }

    fn markdown(&self, filename: Option<&str>) -> String {
        let mut content = "# Bug report\n\n".to_string();
        self.markdown_body(&mut content, "##", filename);
        content
    }

    fn markdown_body(&self, content: &mut String, heading: &str, filename: Option<&str>) {
        fn fields(content: &mut String, heading: &str, rows: Vec<(&str, String)>) {
            for (label, text) in rows {
                content.push_str(&format!("{heading}# {label}\n\n"));
                for line in text.replace("\r\n", "\n").replace('\r', "\n").lines() {
                    content.push_str("    ");
                    content.push_str(line);
                    content.push('\n');
                }
                content.push('\n');
            }
        }
        fields(content, heading, self.fields());
        let context = self.context();
        if !context.is_empty() {
            content.push_str(&format!("{heading} Environment\n\n"));
            fields(content, heading, context);
        }
        let evidence = self
            .evidence()
            .map(|(kind, label)| match kind {
                "console" => ("Console error", label.to_owned()),
                "network" => ("Network failure", label.to_owned()),
                _ => ("Screenshot", label.to_owned()),
            })
            .collect::<Vec<_>>();
        if !evidence.is_empty() {
            content.push_str(&format!("{heading} Evidence\n\n"));
            fields(content, heading, evidence);
        }
        if let Some(filename) = filename {
            content.push_str(&format!("![Viewport screenshot]({filename})\n"));
        }
    }

    fn excel(&self, file: impl Write + Send) -> Result<()> {
        let mut book = Workbook::new();
        fn write_rows(
            sheet: &mut Worksheet,
            name: &str,
            headers: [&str; 2],
            rows: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
        ) -> Result<()> {
            let heading = CellFormat::new().set_bold();
            let text = CellFormat::new()
                .set_text_wrap()
                .set_align(rust_xlsxwriter::FormatAlign::Top);
            sheet.set_name(name).map_err(error)?;
            sheet.set_column_width(0, 24).map_err(error)?;
            sheet.set_column_width(1, 88).map_err(error)?;
            sheet.set_freeze_panes(1, 0).map_err(error)?;
            sheet
                .write_string_with_format(0, 0, headers[0], &heading)
                .map_err(error)?;
            sheet
                .write_string_with_format(0, 1, headers[1], &heading)
                .map_err(error)?;
            for (index, (label, value)) in rows.into_iter().enumerate() {
                let row = index as u32 + 1;
                let value = value.as_ref();
                let lines = value
                    .lines()
                    .map(|line| line.chars().count().max(1).div_ceil(88))
                    .sum::<usize>()
                    .clamp(1, 22);
                sheet
                    .set_row_height(row, 15.0 * lines as f64 + 4.0)
                    .map_err(error)?;
                sheet
                    .write_string_with_format(row, 0, label.as_ref(), &text)
                    .map_err(error)?;
                sheet
                    .write_string_with_format(row, 1, value, &text)
                    .map_err(error)?;
            }
            Ok(())
        }
        write_rows(
            book.add_worksheet(),
            "Report",
            ["Field", "Value"],
            self.fields(),
        )?;
        let context = self.context();
        if !context.is_empty() {
            write_rows(
                book.add_worksheet(),
                "Environment",
                ["Field", "Value"],
                context,
            )?;
        }
        if self.evidence().next().is_some() {
            write_rows(
                book.add_worksheet(),
                "Evidence",
                ["Type", "Details"],
                self.evidence(),
            )?;
        }
        if let Some(screenshot) = self.screenshot.as_deref() {
            let image = Image::new_from_buffer(screenshot)
                .map_err(error)?
                .set_scale_to_size(840, 560, true);
            let sheet = book.add_worksheet();
            sheet.set_name("Screenshot").map_err(error)?;
            sheet.insert_image(1, 0, &image).map_err(error)?;
        }
        book.save_to_writer(file).map_err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_errors_explain_denied_and_missing_destinations() -> Result<()> {
        assert_eq!(
            staging_problem(io::Error::from_raw_os_error(5)),
            "This folder is not writable. Export again and choose Downloads or Documents."
        );
        assert!(destination_problem(&io::Error::from_raw_os_error(32)).contains("Close it"));
        let root = tempfile::tempdir().map_err(error)?;
        let export = Export::quick_note(&json!({"title":"Fixture"}), "https://example.test/")?;
        let missing = root.path().join("missing");
        let result = export.save(&missing.join("note.json"), Format::Json);
        assert!(result.unwrap_err().contains("choose an existing folder"));
        assert!(!missing.exists());
        Ok(())
    }
}
