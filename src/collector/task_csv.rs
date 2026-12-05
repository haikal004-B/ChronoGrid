use chrono::{NaiveDate, NaiveTime, Timelike};

pub(super) fn decode_output(bytes: &[u8]) -> String {
    let (pairs, _) = bytes.as_chunks::<2>();
    let has_utf16_padding = pairs.iter().any(|pair| pair[1] == 0);
    if has_utf16_padding {
        let words = pairs
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect::<Vec<_>>();
        return String::from_utf16_lossy(words.strip_prefix(&[0xfeff]).unwrap_or(&words));
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub(super) fn parse_csv_line(line: &str) -> Option<Vec<String>> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(character) = chars.next() {
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(character),
        }
    }
    if quoted {
        return None;
    }
    fields.push(field);
    Some(fields)
}

pub(super) fn extract_hour(value: &str) -> Option<usize> {
    let time = value
        .split_whitespace()
        .skip_while(|word| !word.contains(':'))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase();
    ["%H:%M:%S", "%H:%M", "%I:%M:%S %p", "%I:%M %p"]
        .iter()
        .find_map(|format| NaiveTime::parse_from_str(&time, format).ok())
        .map(|time| time.hour() as usize)
}

pub(super) fn extract_today_hour(value: &str, today: NaiveDate) -> Option<usize> {
    let date = value.split_whitespace().next()?;
    let mut known = false;
    // shortcut: ambiguous or unsupported localized dates stay unknown; add locale-aware evidence before expanding triggers.
    for format in ["%Y-%m-%d", "%Y/%m/%d", "%m/%d/%Y", "%d/%m/%Y", "%d.%m.%Y"] {
        if let Ok(date) = NaiveDate::parse_from_str(date, format) {
            if date != today {
                return None;
            }
            known = true;
        }
    }
    if known { extract_hour(value) } else { None }
}

#[cfg(test)]
mod tests {
    use super::{decode_output, extract_hour, extract_today_hour, parse_csv_line};
    use chrono::NaiveDate;

    #[test]
    fn csv_parser_handles_quotes_and_escaped_quotes() {
        assert_eq!(
            parse_csv_line("\"Task, one\",\"says \"\"hello\"\"\""),
            Some(vec!["Task, one".to_string(), "says \"hello\"".to_string()])
        );
    }

    #[test]
    fn extracts_only_valid_hours_and_converts_ampm() {
        assert_eq!(extract_hour("6/7/2026 11:30:00 AM"), Some(11));
        assert_eq!(extract_hour("6/7/2026 12:30:00 AM"), Some(0));
        assert_eq!(extract_hour("6/7/2026 1:30:00 PM"), Some(13));
        assert_eq!(extract_hour("not scheduled"), None);
        assert_eq!(extract_hour("1:99:00 PM"), None);
        assert_eq!(extract_hour("25:30:00"), None);
        assert_eq!(extract_hour("1:30:99 PM"), None);
        assert_eq!(extract_hour("1:30 pm"), Some(13));
    }

    #[test]
    fn decodes_utf16_output() {
        let bytes = "Task\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        assert_eq!(decode_output(&bytes), "Task\n");
    }

    #[test]
    fn only_maps_unambiguous_next_runs_on_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).expect("test date");
        assert_eq!(extract_today_hour("2026-12-05 13:15:00", today), Some(13));
        assert_eq!(extract_today_hour("2026-12-06 13:15:00", today), None);
        assert_eq!(extract_today_hour("12/5/2026 1:15:00 PM", today), None);
        assert_eq!(extract_today_hour("not scheduled", today), None);
    }
}
