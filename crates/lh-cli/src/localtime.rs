//! Timestamps the API returns in UTC, shown in the user's zone.

use jiff::tz::TimeZone;
use lh_client::Daemon;

/// The zone name in the effective settings (`time.tz`), when set.
fn settings_zone(values: &serde_json::Value) -> Option<TimeZone> {
    let name = values.get("time")?.get("tz")?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    TimeZone::get(name).ok()
}

/// The user's zone as the daemon sees it: `time.tz` in settings, else the system zone (the
/// daemon falls back to the system zone too). A failure to read settings is not an error here.
pub async fn user_zone(d: &Daemon) -> TimeZone {
    match d.settings().await {
        Ok(s) => settings_zone(&s.values).unwrap_or_else(TimeZone::system),
        Err(_) => TimeZone::system(),
    }
}

/// `ts` (an RFC 3339 timestamp) in `tz` as `YYYY-MM-DD HH:MM`; anything unparsable as is.
pub fn minutes(ts: &str, tz: &TimeZone) -> String {
    match ts.parse::<jiff::Timestamp>() {
        Ok(t) => t
            .to_zoned_datetime(tz.clone())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
        Err(_) => ts.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_timestamp_is_shown_in_the_zone() {
        let msk = TimeZone::get("Europe/Moscow").unwrap();
        assert_eq!(
            minutes("2026-12-02T05:15:42.123Z", &msk),
            "2026-12-02 08:15"
        );
        assert_eq!(minutes("2026-12-02T23:30:00Z", &msk), "2026-12-03 02:30");
        assert_eq!(minutes("not a time", &msk), "not a time");
    }

    #[test]
    fn zone_from_settings_or_none() {
        let v = serde_json::json!({ "time": { "tz": "Asia/Tokyo" } });
        assert_eq!(
            settings_zone(&v).and_then(|z| z.iana_name().map(str::to_string)),
            Some("Asia/Tokyo".into())
        );
        assert!(settings_zone(&serde_json::json!({ "time": { "tz": null } })).is_none());
        assert!(settings_zone(&serde_json::json!({ "time": { "tz": "Mars/Base" } })).is_none());
        assert!(settings_zone(&serde_json::json!({})).is_none());
    }
}
