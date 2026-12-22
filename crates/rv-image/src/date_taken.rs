// SPDX-License-Identifier: GPL-3.0-only
//! EXIF capture-time provider backed by `kamadak-exif`.

use std::fs::File;
use std::io::BufReader;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use exif::{Exif, In, Reader as ExifReader, Tag, Value};
use rv_core::ports::DateTakenProvider;

use crate::metadata::{CappedSeekReader, MAX_EXIF_SCAN_BYTES};

/// [`DateTakenProvider`] reading EXIF `DateTimeOriginal`, falling back to `DateTimeDigitized`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExifDateTakenProvider;

impl DateTakenProvider for ExifDateTakenProvider {
    fn taken_key(&self, path: &Path) -> Option<i64> {
        let file = File::open(path).ok()?;
        let parsed = catch_unwind(AssertUnwindSafe(move || {
            let mut reader = ExifReader::new();
            reader.continue_on_error(true);
            let mut buf_reader = BufReader::new(CappedSeekReader::new(file, MAX_EXIF_SCAN_BYTES));
            match reader.read_from_container(&mut buf_reader) {
                Ok(exif) => Some(exif),
                Err(exif::Error::PartialResult(partial)) => Some(partial.into_inner().0),
                Err(_) => None,
            }
        }));
        let exif = parsed.ok().flatten()?;
        extract_datetime_seconds(&exif, Tag::DateTimeOriginal)
            .or_else(|| extract_datetime_seconds(&exif, Tag::DateTimeDigitized))
    }
}

fn extract_datetime_seconds(exif: &Exif, tag: Tag) -> Option<i64> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Ascii(parts) = &field.value else {
        return None;
    };
    let raw = parts.first()?;
    let text = std::str::from_utf8(raw).ok()?;
    parse_exif_datetime(text.trim_end_matches('\0').trim())
}

fn parse_exif_datetime(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 19
        || bytes[4] != b':'
        || bytes[7] != b':'
        || bytes[10] != b' '
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year = parse_ascii_digits(&bytes[0..4])?;
    let month = parse_ascii_digits(&bytes[5..7])?;
    let day = parse_ascii_digits(&bytes[8..10])?;
    let hour = parse_ascii_digits(&bytes[11..13])?;
    let minute = parse_ascii_digits(&bytes[14..16])?;
    let second = parse_ascii_digits(&bytes[17..19])?;
    unix_seconds_from_parts(year, month, day, hour, minute, second)
}

fn parse_ascii_digits(bytes: &[u8]) -> Option<i64> {
    let mut value = 0i64;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + i64::from(byte - b'0');
    }
    Some(value)
}

fn unix_seconds_from_parts(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> Option<i64> {
    if !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let days = civil_days_since_unix_epoch(year, month, day);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's civil-date algorithm).
fn civil_days_since_unix_epoch(year: i64, month: i64, day: i64) -> i64 {
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::parse_exif_datetime;

    #[test]
    fn parses_valid_exif_datetimes_to_unix_seconds() {
        assert_eq!(parse_exif_datetime("1970:01:01 00:00:00"), Some(0));
        assert_eq!(parse_exif_datetime("1969:12:31 23:59:59"), Some(-1));
        assert_eq!(
            parse_exif_datetime("2000:02:29 00:00:00"),
            Some(951_782_400)
        );
        assert_eq!(
            parse_exif_datetime("2024:02:29 12:00:00"),
            Some(1_709_208_000)
        );
        assert_eq!(
            parse_exif_datetime("2024:03:05 12:34:56"),
            Some(1_709_642_096)
        );
    }

    #[test]
    fn rejects_invalid_or_malformed_exif_datetimes() {
        for invalid in [
            "1900:02:29 00:00:00",
            "2024:02:30 12:00:00",
            "2024:13:01 00:00:00",
            "2024:00:10 00:00:00",
            "2024:01:01 24:00:00",
            "2024:01:01 23:60:00",
            "2024:01:01 23:59:60",
            "0000:01:01 00:00:00",
            "2024-01-01 00:00:00",
            "2024:01:01T00:00:00",
            "2024:1:01 00:00:00",
            "2024:01:01 00:00:0x",
            "",
        ] {
            assert_eq!(
                parse_exif_datetime(invalid),
                None,
                "expected None for {invalid:?}"
            );
        }
    }
}
