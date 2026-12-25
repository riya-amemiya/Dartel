use std::time::{SystemTime, UNIX_EPOCH};

use dartel_control::wire::field;
use dartel_term::Command;

pub(super) fn utc(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let shifted = seconds / 86_400 + 719_468;
    let (era, day_of_era) = (shifted / 146_097, shifted % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = (shifted_month + 2) % 12 + 1;
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3_600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub(super) fn entry(command: &Command) -> String {
    format!(
        "{}\t{}\t{:.3}\t{}\t{}\t{}\n",
        command.number(),
        utc(command.started()),
        command.duration().as_secs_f64(),
        command.status().map_or_default(|status| status.to_string()),
        u8::from(command.running()),
        field(command.line().unwrap_or_default())
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use dartel_term::Term;
    use dartel_vt::Parser;

    use super::*;

    fn stamp(seconds: u64) -> String {
        utc(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    fn listed(fields: &str) -> String {
        let mut term = Term::new(2, 10, 0);
        Parser::new().advance(&mut term, format!("\x1b]133;H;{fields}\x07").as_bytes());
        term.commands().map(entry).collect()
    }

    #[test]
    fn utc_starts_with_the_first_second_of_1970() {
        assert_eq!(stamp(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn utc_keeps_the_hour_the_minute_and_the_second() {
        assert_eq!(stamp(1_798_161_045), "2026-12-25T01:10:45Z");
    }

    #[test]
    fn utc_counts_the_leap_day_of_a_year_divisible_by_400() {
        assert_eq!(stamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(stamp(951_868_800), "2000-03-01T00:00:00Z");
    }

    #[test]
    fn utc_skips_the_leap_day_of_a_century() {
        assert_eq!(stamp(4_107_542_399), "2100-02-28T23:59:59Z");
        assert_eq!(stamp(4_107_542_400), "2100-03-01T00:00:00Z");
    }

    #[test]
    fn utc_moves_from_december_to_the_january_of_the_next_year() {
        assert_eq!(stamp(1_767_225_599), "2025-12-31T23:59:59Z");
        assert_eq!(stamp(1_767_225_600), "2026-01-01T00:00:00Z");
    }

    #[test]
    fn entry_separates_the_fields_with_tabs() {
        assert_eq!(
            listed("3;1767225600500;61234;1;0;make%20test"),
            "3\t2026-01-01T00:00:00Z\t61.234\t1\t0\tmake test\n"
        );
    }

    #[test]
    fn entry_leaves_an_unknown_exit_code_and_command_line_empty() {
        assert_eq!(
            listed("1;0;5;;0;"),
            "1\t1970-01-01T00:00:00Z\t0.005\t\t0\t\n"
        );
    }

    #[test]
    fn entry_of_a_running_command_shows_the_time_so_far() {
        let line = listed("2;0;90000;;1;sleep%20100");
        let fields: Vec<&str> = line.trim_end().split('\t').collect();
        assert!(fields[2].parse::<f64>().unwrap() >= 90.0);
        assert_eq!(fields[3..], ["", "1", "sleep 100"]);
    }

    #[test]
    fn entry_replaces_the_line_breaks_of_a_command_line_with_spaces() {
        assert_eq!(
            listed("1;0;0;0;0;echo%20a%0Aecho%09b"),
            "1\t1970-01-01T00:00:00Z\t0.000\t0\t0\techo a echo b\n"
        );
    }
}
