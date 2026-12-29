// SPDX-License-Identifier: GPL-3.0-only
//! Header-only file and EXIF metadata extraction decoupled from full pixel decoding.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::UNIX_EPOCH;

use exif::{Exif, In, Rational, Reader as ExifReader, Tag, Value};
use rv_core::{FormatKind, ImageError, ImageMetadata, MetadataExtractor};

use crate::codecs::{CodecRegistry, HeaderInfo};

const FORMAT_SNIFF_PREFIX_BYTES: usize = 8192;
pub(crate) const MAX_EXIF_SCAN_BYTES: u64 = 16 * 1024 * 1024;

/// Hard-capped reader/writer window preventing EXIF parsers from reading past 16 MiB.
pub(crate) struct CappedSeekReader<R> {
    inner: R,
    limit: u64,
    pos: u64,
}

impl<R> CappedSeekReader<R> {
    pub(crate) fn new(inner: R, limit: u64) -> Self {
        Self {
            inner,
            limit,
            pos: 0,
        }
    }
}

impl<R: Read> Read for CappedSeekReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.limit || buf.is_empty() {
            return Ok(0);
        }
        let remaining = self.limit - self.pos;
        let max_len = usize::try_from(remaining)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let count = self.inner.read(&mut buf[..max_len])?;
        self.pos = self.pos.saturating_add(count as u64).min(self.limit);
        Ok(count)
    }
}

impl<R: Seek> Seek for CappedSeekReader<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(offset) => offset.min(self.limit),
            SeekFrom::Current(delta) => {
                if delta >= 0 {
                    let step = u64::try_from(delta).unwrap_or(u64::MAX);
                    self.pos.saturating_add(step).min(self.limit)
                } else {
                    self.pos.saturating_sub(delta.unsigned_abs())
                }
            }
            SeekFrom::End(delta) => {
                if delta >= 0 {
                    self.limit
                } else {
                    self.limit.saturating_sub(delta.unsigned_abs())
                }
            }
        };
        self.inner.seek(SeekFrom::Start(target))?;
        self.pos = target;
        Ok(target)
    }
}

/// Default [`MetadataExtractor`] backed by `kamadak-exif` and header-only dimension probes.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExifMetadataExtractor;

impl MetadataExtractor for ExifMetadataExtractor {
    fn extract(&self, path: &Path) -> Result<ImageMetadata, ImageError> {
        extract_metadata(path)
    }
}

fn extract_metadata(path: &Path) -> Result<ImageMetadata, ImageError> {
    let fs_meta = std::fs::metadata(path)?;
    let mut file = File::open(path)?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_size_bytes = fs_meta.len();
    let modified_unix_secs = fs_meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|dur| dur.as_secs());

    let format = detect_format(&mut file, file_size_bytes, path);
    let header_info = extract_header_info(&mut file, format, file_size_bytes);
    let mut width = header_info.width;
    let mut height = header_info.height;

    let mut meta = ImageMetadata {
        file_name,
        file_size_bytes,
        modified_unix_secs,
        width,
        height,
        format,
        bit_depth: header_info.bit_depth,
        pixel_format: header_info.pixel_format,
        ..ImageMetadata::default()
    };

    if let Some(exif) = read_exif_tolerant(&mut file) {
        populate_exif_fields(&exif, &mut meta);
        if width.is_none() || height.is_none() {
            let exif_w = extract_uint_tag(&exif, Tag::PixelXDimension)
                .or_else(|| extract_uint_tag(&exif, Tag::ImageWidth));
            let exif_h = extract_uint_tag(&exif, Tag::PixelYDimension)
                .or_else(|| extract_uint_tag(&exif, Tag::ImageLength));
            width = width.or(exif_w);
            height = height.or(exif_h);
            meta.width = width;
            meta.height = height;
        }
    }

    if format == Some(FormatKind::Jpeg) {
        meta.gain_map = read_jpeg_gain_map_capped(&mut file);
    }

    Ok(meta)
}

fn read_jpeg_gain_map_capped(file: &mut File) -> Option<rv_core::GainMapInfo> {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    let mut capped = CappedSeekReader::new(&*file, MAX_EXIF_SCAN_BYTES);
    let mut bytes = Vec::new();
    if capped.read_to_end(&mut bytes).is_err() {
        return None;
    }
    crate::gain_map::probe_jpeg_gain_map(&bytes)
}

fn detect_format(file: &mut File, file_size: u64, path: &Path) -> Option<FormatKind> {
    if file.seek(SeekFrom::Start(0)).is_ok() {
        let mut prefix = Vec::with_capacity(FORMAT_SNIFF_PREFIX_BYTES);
        if file
            .by_ref()
            .take(FORMAT_SNIFF_PREFIX_BYTES as u64)
            .read_to_end(&mut prefix)
            .is_ok()
        {
            let sniffed = catch_unwind(AssertUnwindSafe(|| {
                CodecRegistry::new().sniff_format(&prefix)
            }))
            .ok()
            .flatten();
            if let Some(kind) = sniffed {
                return Some(kind);
            }
        }
        if file_size >= 26 && file.seek(SeekFrom::End(-26)).is_ok() {
            let mut footer = [0u8; 26];
            if file.read_exact(&mut footer).is_ok() && &footer[8..] == b"TRUEVISION-XFILE.\0" {
                return Some(FormatKind::Tga);
            }
        }
    }
    FormatKind::from_path(path)
}

fn extract_header_info(file: &mut File, format: Option<FormatKind>, file_size: u64) -> HeaderInfo {
    let Some(kind) = format else {
        return HeaderInfo::default();
    };
    if file_size > crate::MAX_FILE_BYTES {
        return HeaderInfo::default();
    }
    if file.seek(SeekFrom::Start(0)).is_err() {
        return HeaderInfo::default();
    }
    let mut bytes = Vec::with_capacity(file_size as usize);
    if file
        .by_ref()
        .take(file_size)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return HeaderInfo::default();
    }

    let probed = catch_unwind(AssertUnwindSafe(|| {
        CodecRegistry::new().probe_header_info(&bytes, kind)
    }));

    let mut info = match probed {
        Ok(Some(info)) => info,
        _ => return HeaderInfo::default(),
    };
    if let Some((width, height)) = info.dimensions()
        && crate::check_dimensions(width, height).is_err()
    {
        info.width = None;
        info.height = None;
    }
    info
}

fn read_exif_tolerant(file: &mut File) -> Option<Exif> {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    let parsed = catch_unwind(AssertUnwindSafe(|| {
        let capped = CappedSeekReader::new(&*file, MAX_EXIF_SCAN_BYTES);
        let mut buf_reader = BufReader::new(capped);
        let mut reader = ExifReader::new();
        reader.continue_on_error(true);
        match reader.read_from_container(&mut buf_reader) {
            Ok(exif) => Some(exif),
            Err(exif::Error::PartialResult(partial)) => Some(partial.into_inner().0),
            Err(_) => None,
        }
    }));
    parsed.ok().flatten()
}

fn populate_exif_fields(exif: &Exif, meta: &mut ImageMetadata) {
    meta.camera_make = extract_ascii_tag(exif, Tag::Make);
    meta.camera_model = extract_ascii_tag(exif, Tag::Model);
    meta.software = extract_ascii_tag(exif, Tag::Software);
    meta.taken_at = extract_datetime_tag(exif, Tag::DateTimeOriginal)
        .or_else(|| extract_datetime_tag(exif, Tag::DateTimeDigitized))
        .or_else(|| extract_datetime_tag(exif, Tag::DateTime));
    meta.exposure_time = extract_display_with_unit(exif, Tag::ExposureTime);
    meta.f_number = extract_f_number(exif);
    meta.iso = extract_uint_tag(exif, Tag::PhotographicSensitivity)
        .or_else(|| extract_uint_tag(exif, Tag::ISOSpeed));
    meta.focal_length = extract_display_with_unit(exif, Tag::FocalLength);
    meta.gps_lat_lon = extract_gps_lat_lon(exif);
    meta.artist = extract_ascii_tag(exif, Tag::Artist);
    meta.copyright = extract_ascii_tag(exif, Tag::Copyright);
    meta.lens_model = extract_ascii_tag(exif, Tag::LensModel);
    meta.exposure_program =
        extract_mapped_uint_tag(exif, Tag::ExposureProgram, describe_exposure_program);
    meta.metering_mode = extract_mapped_uint_tag(exif, Tag::MeteringMode, describe_metering_mode);
    meta.flash = extract_mapped_uint_tag(exif, Tag::Flash, describe_flash);
    meta.white_balance = extract_mapped_uint_tag(exif, Tag::WhiteBalance, describe_white_balance);
    meta.color_space = extract_mapped_uint_tag(exif, Tag::ColorSpace, describe_color_space);
    meta.orientation =
        extract_uint_tag(exif, Tag::Orientation).filter(|value| (1..=8).contains(value));
}

fn extract_mapped_uint_tag(
    exif: &Exif,
    tag: Tag,
    describe: fn(u32) -> Option<String>,
) -> Option<String> {
    describe(extract_uint_tag(exif, tag)?)
}

fn describe_exposure_program(value: u32) -> Option<String> {
    let label = match value {
        0 => "Not defined",
        1 => "Manual",
        2 => "Program AE",
        3 => "Aperture priority",
        4 => "Shutter priority",
        5 => "Creative program",
        6 => "Action program",
        7 => "Portrait mode",
        8 => "Landscape mode",
        _ => return None,
    };
    Some(label.to_owned())
}

fn describe_metering_mode(value: u32) -> Option<String> {
    let label = match value {
        0 => "Unknown",
        1 => "Average",
        2 => "Center-weighted average",
        3 => "Spot",
        4 => "Multi-spot",
        5 => "Multi-segment",
        6 => "Partial",
        255 => "Other",
        _ => return None,
    };
    Some(label.to_owned())
}

fn describe_flash(value: u32) -> Option<String> {
    let label = match value {
        0x0000 => "No flash".to_owned(),
        0x0001 => "Fired".to_owned(),
        0x0005 => "Fired, return light not detected".to_owned(),
        0x0007 => "Fired, return light detected".to_owned(),
        0x0009 => "Fired, compulsory".to_owned(),
        0x000D => "Fired, compulsory, return light not detected".to_owned(),
        0x000F => "Fired, compulsory, return light detected".to_owned(),
        0x0010 => "Off, compulsory".to_owned(),
        0x0018 => "Auto, did not fire".to_owned(),
        0x0019 => "Auto, fired".to_owned(),
        0x001D => "Auto, fired, return light not detected".to_owned(),
        0x001F => "Auto, fired, return light detected".to_owned(),
        0x0020 => "No flash function".to_owned(),
        other => format!("Unknown (0x{other:04X})"),
    };
    Some(label)
}

fn describe_white_balance(value: u32) -> Option<String> {
    let label = match value {
        0 => "Auto",
        1 => "Manual",
        _ => return None,
    };
    Some(label.to_owned())
}

fn describe_color_space(value: u32) -> Option<String> {
    let label = match value {
        1 => "sRGB",
        2 => "Adobe RGB",
        0xFFFE => "Wide Gamut RGB",
        0xFFFF => "Uncalibrated",
        _ => return None,
    };
    Some(label.to_owned())
}

fn extract_ascii_tag(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    match field.value {
        Value::Ascii(ref parts) => {
            let first = parts.first()?;
            let s = String::from_utf8_lossy(first)
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_string();
            (!s.is_empty()).then_some(s)
        }
        _ => {
            let raw = field.display_value().to_string();
            let trimmed = raw.trim_matches(|c: char| c == '"' || c == '\0' || c.is_whitespace());
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
    }
}

fn extract_datetime_tag(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let s = field.display_value().to_string();
    let trimmed = s.trim_matches(|c: char| c == '"' || c == '\0' || c.is_whitespace());
    if trimmed.is_empty() || trimmed == "unknown" {
        return None;
    }
    Some(trimmed.to_string())
}

fn extract_display_with_unit(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let s = field.display_value().with_unit(exif).to_string();
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn extract_f_number(exif: &Exif) -> Option<String> {
    let field = exif.get_field(Tag::FNumber, In::PRIMARY)?;
    let value = field.display_value().to_string();
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(format!("f/{trimmed}"))
}

fn extract_uint_tag(exif: &Exif, tag: Tag) -> Option<u32> {
    exif.get_field(tag, In::PRIMARY)?.value.get_uint(0)
}

fn extract_gps_lat_lon(exif: &Exif) -> Option<(f64, f64)> {
    let lat_field = exif.get_field(Tag::GPSLatitude, In::PRIMARY)?;
    let lon_field = exif.get_field(Tag::GPSLongitude, In::PRIMARY)?;

    let Value::Rational(ref lat_dms) = lat_field.value else {
        return None;
    };
    let Value::Rational(ref lon_dms) = lon_field.value else {
        return None;
    };

    let lat_neg =
        extract_ascii_tag(exif, Tag::GPSLatitudeRef).is_some_and(|r| r.eq_ignore_ascii_case("S"));
    let lon_neg =
        extract_ascii_tag(exif, Tag::GPSLongitudeRef).is_some_and(|r| r.eq_ignore_ascii_case("W"));

    let lat = dms_to_decimal(lat_dms, lat_neg)?;
    let lon = dms_to_decimal(lon_dms, lon_neg)?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some((lat, lon))
}

fn dms_to_decimal(dms: &[Rational], negative: bool) -> Option<f64> {
    if dms.len() < 3 {
        return None;
    }
    if dms[0].denom == 0 || dms[1].denom == 0 || dms[2].denom == 0 {
        return None;
    }
    let deg = dms[0].to_f64();
    let min = dms[1].to_f64();
    let sec = dms[2].to_f64();
    if !deg.is_finite() || !min.is_finite() || !sec.is_finite() {
        return None;
    }
    let value = deg + min / 60.0 + sec / 3600.0;
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::{CappedSeekReader, MAX_EXIF_SCAN_BYTES};
    use std::io::{Cursor, Read, Seek, SeekFrom};

    #[test]
    fn capped_seek_reader_clamps_reads_and_seeks_to_limit() {
        let mut reader = CappedSeekReader::new(Cursor::new(vec![b'a'; 64]), 10);
        let mut all = Vec::new();
        reader.read_to_end(&mut all).expect("read capped content");
        assert_eq!(all.len(), 10);
        assert_eq!(reader.seek(SeekFrom::Start(999)).expect("seek start"), 10);
        assert_eq!(reader.seek(SeekFrom::End(-3)).expect("seek end"), 7);
        let mut tail = [0u8; 4];
        let count = reader.read(&mut tail).expect("read capped tail");
        assert_eq!(count, 3);
        assert_eq!(&tail[..count], b"aaa");
        assert_eq!(reader.read(&mut tail).expect("read at limit"), 0);
        assert_eq!(
            reader.seek(SeekFrom::Current(-100)).expect("seek current"),
            0
        );
        assert_eq!(reader.seek(SeekFrom::End(50)).expect("seek past end"), 10);
        assert_eq!(MAX_EXIF_SCAN_BYTES, 16 * 1024 * 1024);
    }
}
