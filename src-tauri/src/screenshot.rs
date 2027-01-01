use crate::{cdp, error, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io::{Cursor, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
use tauri::Webview;

const MAX_PIXELS: u64 = 20_000_000;
const MAX_BASE64_BYTES: usize = 24 * 1024 * 1024;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) struct Capture {
    pub id: u64,
    raster: Raster,
    width: u32,
    height: u32,
}

enum Raster {
    Page(Vec<u8>),
    Desktop(crate::screen::Desktop),
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Area {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

fn dimensions(png: &[u8]) -> Result<(u32, u32)> {
    if png.len() < 24 || !png.starts_with(b"\x89PNG\r\n\x1a\n") || &png[12..16] != b"IHDR" {
        return Err("Invalid screenshot PNG".into());
    }
    let width = u32::from_be_bytes(png[16..20].try_into().map_err(error)?);
    let height = u32::from_be_bytes(png[20..24].try_into().map_err(error)?);
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("Screenshot exceeds the 20 megapixel limit".into());
    }
    Ok((width, height))
}

impl Capture {
    pub(crate) fn take_page(view: &Webview) -> Result<(Self, Value)> {
        let size = view.size().map_err(error)?;
        if size.width == 0
            || size.height == 0
            || u64::from(size.width) * u64::from(size.height) > MAX_PIXELS
        {
            return Err("Resize the window to capture a viewport up to 20 megapixels".into());
        }
        let result = cdp(
            view,
            "Page.captureScreenshot",
            json!({"format":"png","captureBeyondViewport":false}),
        )?;
        let data = result["data"]
            .as_str()
            .filter(|data| data.len() <= MAX_BASE64_BYTES)
            .ok_or("Missing screenshot or screenshot exceeds the size limit")?;
        let png = STANDARD.decode(data).map_err(error)?;
        let (width, height) = dimensions(&png)?;
        let capture = Self::new(Raster::Page(png), width, height);
        let preview = capture.preview(data, "page");
        Ok((capture, preview))
    }

    pub(crate) fn take_desktop() -> Result<(Self, Value)> {
        let screen = crate::screen::capture()?;
        let (width, height) = (screen.width, screen.height);
        let scale = (1600.0 / f64::from(width))
            .min(1000.0 / f64::from(height))
            .min(1.0);
        let preview_width = (f64::from(width) * scale).round() as u32;
        let preview_height = (f64::from(height) * scale).round() as u32;
        let mut png = Vec::new();
        write_desktop_png(
            &screen,
            Area {
                x: 0,
                y: 0,
                width,
                height,
            },
            preview_width.max(1),
            preview_height.max(1),
            &mut png,
        )?;
        let capture = Self::new(Raster::Desktop(screen), width, height);
        let preview = capture.preview(&STANDARD.encode(png), "desktop");
        Ok((capture, preview))
    }

    fn new(raster: Raster, width: u32, height: u32) -> Self {
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            raster,
            width,
            height,
        }
    }

    fn preview(&self, base64: &str, source: &str) -> Value {
        json!({"handle":self.id,"src":format!("data:image/png;base64,{base64}"),"source":source,"width":self.width,"height":self.height})
    }

    fn full_area(&self) -> Area {
        Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    pub(crate) fn is_desktop(&self) -> bool {
        matches!(self.raster, Raster::Desktop(_))
    }

    pub(crate) fn into_page_png(self, limit: usize) -> Result<Vec<u8>> {
        match self.raster {
            Raster::Page(bytes) if bytes.len() <= limit => Ok(bytes),
            _ => Err("This screenshot is too large to attach. Try a smaller viewport.".into()),
        }
    }

    pub(crate) fn validate(&self, area: Area) -> Result<()> {
        if area.width == 0
            || area.height == 0
            || area
                .x
                .checked_add(area.width)
                .is_none_or(|right| right > self.width)
            || area
                .y
                .checked_add(area.height)
                .is_none_or(|bottom| bottom > self.height)
        {
            return Err("Select an area within the screenshot".into());
        }
        Ok(())
    }

    pub(crate) fn save(&self, path: &Path, area: Option<Area>) -> Result<Value> {
        let parent = path.parent().ok_or("Choose a folder for the screenshot")?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
        let bounds = area.unwrap_or_else(|| self.full_area());
        self.validate(bounds)?;
        match &self.raster {
            Raster::Desktop(screen) => {
                write_desktop_png(screen, bounds, bounds.width, bounds.height, &mut file)?
            }
            Raster::Page(page) if area.is_some() => write_crop(page, bounds, &mut file)?,
            Raster::Page(page) => file.write_all(page).map_err(error)?,
        }
        file.as_file().sync_all().map_err(error)?;
        file.persist(path).map_err(error)?;
        Ok(json!({"file":path,"width":bounds.width,"height":bounds.height}))
    }

    pub(crate) fn clipboard_bitmap(&self, area: Option<Area>) -> Result<(Vec<u8>, u32, u32)> {
        let area = area.unwrap_or_else(|| self.full_area());
        self.validate(area)?;
        let bytes = match &self.raster {
            Raster::Desktop(screen) => dib(area, |x, y| desktop_rgb(screen, x, y)),
            Raster::Page(page) => {
                let (info, pixels) = decode(page)?;
                let channels = info.color_type.samples();
                dib(area, |x, y| {
                    let start = y as usize * info.line_size + x as usize * channels;
                    if channels < 3 {
                        [pixels[start]; 3]
                    } else {
                        pixels[start..start + 3].try_into().unwrap()
                    }
                })
            }
        };
        Ok((bytes, area.width, area.height))
    }
}

fn desktop_rgb(screen: &crate::screen::Desktop, x: u32, y: u32) -> [u8; 3] {
    let index = (y as usize * screen.width as usize + x as usize) * 4;
    [
        screen.bgrx[index + 2],
        screen.bgrx[index + 1],
        screen.bgrx[index],
    ]
}

fn write_desktop_png(
    screen: &crate::screen::Desktop,
    area: Area,
    width: u32,
    height: u32,
    target: impl Write,
) -> Result<()> {
    let mut encoder = png::Encoder::new(target, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut encoder = encoder.write_header().map_err(error)?;
    let mut writer = encoder.stream_writer().map_err(error)?;
    let mut row = vec![0; width as usize * 3];
    for out_y in 0..height {
        let y = area.y + (u64::from(out_y) * u64::from(area.height) / u64::from(height)) as u32;
        for (out_x, pixel) in row.chunks_exact_mut(3).enumerate() {
            let x = area.x + (out_x as u64 * u64::from(area.width) / u64::from(width)) as u32;
            pixel.copy_from_slice(&desktop_rgb(screen, x, y));
        }
        writer.write_all(&row).map_err(error)?;
    }
    writer.finish().map_err(error)?;
    encoder.finish().map_err(error)
}

fn dib(area: Area, pixel_at: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    const HEADER: usize = 40;
    let stride = (area.width as usize * 3).next_multiple_of(4);
    let image_size = stride * area.height as usize;
    let mut bytes = vec![0; HEADER + image_size];
    bytes[..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
    bytes[4..8].copy_from_slice(&area.width.to_le_bytes());
    bytes[8..12].copy_from_slice(&area.height.to_le_bytes());
    bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
    bytes[14..16].copy_from_slice(&24u16.to_le_bytes());
    bytes[20..24].copy_from_slice(&(image_size as u32).to_le_bytes());
    for (row, output) in bytes[HEADER..].chunks_exact_mut(stride).enumerate() {
        let y = area.y + area.height - 1 - row as u32;
        for (column, pixel) in output[..area.width as usize * 3]
            .chunks_exact_mut(3)
            .enumerate()
        {
            let [red, green, blue] = pixel_at(area.x + column as u32, y);
            pixel.copy_from_slice(&[blue, green, red]);
        }
    }
    bytes
}

fn decode(png: &[u8]) -> Result<(png::OutputInfo, Vec<u8>)> {
    dimensions(png)?;
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(error)?;
    let mut pixels = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("Screenshot raster is too large")?
    ];
    let info = reader.next_frame(&mut pixels).map_err(error)?;
    Ok((info, pixels))
}

fn write_crop(source: &[u8], area: Area, target: impl Write) -> Result<()> {
    let (info, pixels) = decode(source)?;
    let channels = info.color_type.samples();
    let start = area.x as usize * channels;
    let end = start + area.width as usize * channels;
    let mut encoder = png::Encoder::new(target, area.width, area.height);
    encoder.set_color(info.color_type);
    encoder.set_depth(info.bit_depth);
    let mut encoder = encoder.write_header().map_err(error)?;
    let mut rows = encoder.stream_writer().map_err(error)?;
    for line in pixels
        .chunks_exact(info.line_size)
        .skip(area.y as usize)
        .take(area.height as usize)
    {
        rows.write_all(&line[start..end]).map_err(error)?;
    }
    rows.finish().map_err(error)?;
    encoder.finish().map_err(error)
}

pub(crate) fn fixture_evidence(directory: &Path) -> Result<Value> {
    let mut evidence = json!({});
    for kind in ["viewport", "area"] {
        let path = directory.join(if kind == "area" {
            "selected-area.png"
        } else {
            "screenshot.png"
        });
        if !path.is_file() {
            continue;
        }
        let (info, pixels) = decode(&std::fs::read(path).map_err(error)?)?;
        let (x, y) = if kind == "viewport" {
            (info.width * 3 / 4, info.height * 3 / 4)
        } else {
            (info.width / 2, info.height / 2)
        };
        let sample = info.line_size * y as usize + x as usize * info.color_type.samples();
        evidence[kind] =
            json!({"width":info.width,"height":info.height,"sample":pixels.get(sample..sample+3)});
    }
    Ok(evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_preserves_edge_pixels_and_rejects_out_of_bounds() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 2, 2);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0])
            .unwrap();
        writer.finish().unwrap();
        let capture = Capture::new(Raster::Page(png.clone()), 2, 2);
        let area = Area {
            x: 1,
            y: 0,
            width: 1,
            height: 2,
        };
        assert!(capture
            .validate(Area {
                x: u32::MAX,
                ..area
            })
            .is_err());
        assert!(capture.validate(Area { width: 0, ..area }).is_err());
        let mut result = Vec::new();
        write_crop(&png, area, &mut result).unwrap();
        let (info, bytes) = decode(&result).unwrap();
        assert_eq!((info.width, info.height), (1, 2));
        assert_eq!(&bytes[..info.buffer_size()], &[0, 255, 0, 0, 0, 0]);
        let (clipboard, width, height) = capture.clipboard_bitmap(Some(area)).unwrap();
        assert_eq!((width, height), (1, 2));
        assert_eq!(&clipboard[40..], &[0, 0, 0, 0, 0, 255, 0, 0]);
    }

    #[test]
    fn desktop_preview_scaling_preserves_original_crop_and_clipboard_pixels() {
        let screen = crate::screen::Desktop {
            width: 3,
            height: 2,
            bgrx: vec![
                0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0, 30, 20, 10, 0, 0, 0, 0,
                0,
            ],
        };
        let area = Area {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        };
        let mut png = Vec::new();
        write_desktop_png(&screen, area, 1, 1, &mut png).unwrap();
        let (info, bytes) = decode(&png).unwrap();
        assert_eq!(&bytes[..info.buffer_size()], &[10, 20, 30]);
        let capture = Capture::new(Raster::Desktop(screen), 3, 2);
        let (clipboard, width, height) = capture.clipboard_bitmap(Some(area)).unwrap();
        assert_eq!((width, height), (2, 1));
        assert_eq!(&clipboard[40..], &[30, 20, 10, 0, 0, 0, 0, 0]);
    }
}
