//! Times as they are on this computer.

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Like 2026-12-25 10:12; what isn't a time is given as it is.
pub fn local_time(iso: &str) -> String {
    in_zone(iso, TimeZone::system())
}

fn in_zone(iso: &str, zone: TimeZone) -> String {
    iso.parse::<Timestamp>().map_or_else(
        |_| iso.to_owned(),
        |time| time.to_zoned_datetime(zone).strftime("%Y-%m-%d %H:%M").to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::{TimeZone, in_zone};
    use jiff::tz::offset;

    #[test]
    fn a_time_is_that_of_the_readers_clock() {
        let tokyo = TimeZone::fixed(offset(9));

        assert_eq!(in_zone("2026-12-21T20:05Z", tokyo.clone()), "2026-12-22 05:05");
        assert_eq!(in_zone("2026-12-21T20:05:10+01:00", tokyo), "2026-12-22 04:05");
    }
}
