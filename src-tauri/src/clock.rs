//! Shared storage and Local Link timestamps. SQLite sorts the fixed-width UTC
//! strings lexically. Parse legacy offsets before doing arithmetic or formatting.
use time::{format_description::well_known::Rfc3339, OffsetDateTime, UtcDateTime};

pub(crate) fn parse_utc(value: &str) -> Option<UtcDateTime> {
    // The time parser also accepts arbitrary one-byte separators. Retain only
    // the RFC 3339 forms and the space separator used in SQLite timestamps.
    if !matches!(value.as_bytes().get(10), Some(b'T' | b't' | b' ')) {
        return None;
    }
    let instant = OffsetDateTime::parse(value, &Rfc3339).ok()?;
    UtcDateTime::from_unix_timestamp_nanos(instant.unix_timestamp_nanos()).ok()
}

pub(crate) fn format_utc(value: UtcDateTime) -> String {
    format!(
        "{}T{:02}:{:02}:{:02}.{:03}Z",
        value.date(),
        value.hour(),
        value.minute(),
        value.second(),
        value.millisecond()
    )
}

#[cfg(any(not(windows), test))]
pub(crate) fn unix_millis(value: UtcDateTime) -> i64 {
    // unix_timestamp is the preceding whole second, including before 1970.
    value.unix_timestamp() * 1_000 + i64::from(value.millisecond())
}

#[cfg(not(windows))]
pub(crate) fn now_millis() -> i64 {
    unix_millis(UtcDateTime::now())
}

#[cfg(any(not(windows), test))]
pub(crate) fn from_millis(value: i64) -> Option<UtcDateTime> {
    UtcDateTime::from_unix_timestamp_nanos(i128::from(value) * 1_000_000).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_storage_normalizes_offsets_and_truncates_submilliseconds() {
        for (input, expected) in [
            ("2026-01-01T00:00:00Z", "2026-01-01T00:00:00.000Z"),
            ("2026-01-01t00:00:00.07z", "2026-01-01T00:00:00.070Z"),
            ("2026-01-01 00:00:00.001+00:00", "2026-01-01T00:00:00.001Z"),
            (
                "2024-03-01T05:29:59.999999999+05:30",
                "2024-02-29T23:59:59.999Z",
            ),
            ("2025-12-31T16:00:00.1234-08:00", "2026-01-01T00:00:00.123Z"),
        ] {
            assert_eq!(format_utc(parse_utc(input).unwrap()), expected);
        }
    }

    #[test]
    fn rejects_invalid_calendar_and_missing_or_invalid_zones() {
        for input in [
            "",
            "2026-02-29T00:00:00Z",
            "2026-01-01X00:00:00Z",
            "2026-01-01T00:00:00",
            "2026-01-01T00:00:00+24:00",
            "2026-01-01T00:00:00Zx",
        ] {
            assert!(parse_utc(input).is_none());
        }
    }

    #[test]
    fn local_link_epoch_milliseconds_round_trip_including_pre_epoch() {
        for ms in [-1001, -1, 0, 1, 1_700_000_000_123] {
            let timestamp = format_utc(from_millis(ms).unwrap());
            assert_eq!(unix_millis(parse_utc(&timestamp).unwrap()), ms);
        }
        assert_eq!(
            unix_millis(parse_utc("1969-12-31T23:59:59.9999Z").unwrap()),
            -1
        );
        assert!(from_millis(i64::MAX).is_none());
        assert!(from_millis(i64::MIN).is_none());
    }
}
