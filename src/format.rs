pub fn money(value: &str) -> String {
    decimal(value, 2)
}

pub fn percent(value: &str) -> String {
    decimal(value, 2)
}

pub fn quantity(value: &str) -> String {
    decimal(value, 0)
}

pub fn unit_price(value: &str) -> String {
    decimal(value, 2)
}

pub fn is_zero(value: &str) -> bool {
    !value.bytes().any(|b| (b'1'..=b'9').contains(&b))
}

fn decimal(value: &str, min_places: usize) -> String {
    let digits = value.strip_prefix('-').unwrap_or(value);
    let (integer, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    if (integer.is_empty() && fraction.is_empty()) || !all_digits(integer) || !all_digits(fraction) {
        return value.to_owned();
    }
    let integer = match integer.trim_start_matches('0') {
        "" => "0",
        trimmed => trimmed,
    };
    let fraction = format!("{:0<min_places$}", fraction.trim_end_matches('0'));

    let mut out = String::new();
    if value.starts_with('-') && !is_zero(digits) {
        out.push('-');
    }
    for (index, digit) in integer.chars().enumerate() {
        if index > 0 && (integer.len() - index).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push(',');
        out.push_str(&fraction);
    }
    out
}

pub fn date(value: &str) -> String {
    match date_parts(value) {
        Some((year, month, day)) => format!("{day}/{month}/{year}"),
        None => value.to_owned(),
    }
}

pub fn time(value: &str) -> String {
    clock(value).unwrap_or_default().to_owned()
}

pub fn date_time(value: &str) -> String {
    match clock(value) {
        Some(clock) => format!("{} {clock}", date(value)),
        None => date(value),
    }
}

pub fn date_time_in_zone_of(value: &str, reference: &str) -> String {
    let shift = match (offset_minutes(value), offset_minutes(reference)) {
        (Some(own), Some(other)) => other - own,
        _ => 0,
    };
    shifted(value, shift).unwrap_or_else(|| date_time(value))
}

fn offset_minutes(value: &str) -> Option<i32> {
    let zone = value.get(19..)?;
    if zone == "Z" {
        return Some(0);
    }
    let (hours, minutes) = zone.get(1..)?.split_once(':')?;
    let part = |text: &str, largest: i32| {
        let value = text.parse().ok().filter(|value| (0..=largest).contains(value));
        value.filter(|_| text.len() == 2)
    };
    let total = part(hours, 14)? * 60 + part(minutes, 59)?;
    match zone.as_bytes()[0] {
        b'+' => Some(total),
        b'-' => Some(-total),
        _ => None,
    }
}

fn shifted(value: &str, minutes: i32) -> Option<String> {
    let (year, month, day) = date_parts(value)?;
    let clock = clock(value)?;
    let number = |text: &str| text.parse::<i32>().ok();
    let (mut year, mut month) = (number(year)?, number(month)?);
    let minute_of_day = number(&clock[..2])? * 60 + number(&clock[3..5])? + minutes;
    let mut day = number(day)? + minute_of_day.div_euclid(1440);
    if day < 1 {
        (year, month) = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
        day = days_in(year, month);
    } else if day > days_in(year, month) {
        (year, month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
        day = 1;
    }
    let minute_of_day = minute_of_day.rem_euclid(1440);
    let seconds = &clock[6..];
    Some(format!("{day:02}/{month:02}/{year:04} {:02}:{:02}:{seconds}", minute_of_day / 60, minute_of_day % 60))
}

fn days_in(year: i32, month: i32) -> i32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

fn date_parts(value: &str) -> Option<(&str, &str, &str)> {
    let date = value.get(..10)?;
    let mut parts = date.split('-');
    let parts = (parts.next()?, parts.next()?, parts.next()?);
    let shaped = |s: &str, len| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    (shaped(parts.0, 4) && shaped(parts.1, 2) && shaped(parts.2, 2)).then_some(parts)
}

fn clock(value: &str) -> Option<&str> {
    let clock = value.split_once('T')?.1.get(..8)?;
    clock.bytes().enumerate().all(|(i, b)| if i % 3 == 2 { b == b':' } else { b.is_ascii_digit() }).then_some(clock)
}

pub fn tax_id(value: &str) -> String {
    let is_cnpj = value.len() == 14
        && value.bytes().enumerate().all(|(i, b)| b.is_ascii_digit() || (i < 12 && b.is_ascii_uppercase()));
    if is_cnpj {
        mask(value, "##.###.###/####-##")
    } else if value.len() == 11 && all_digits(value) {
        mask(value, "###.###.###-##")
    } else {
        value.to_owned()
    }
}

pub fn postal_code(value: &str) -> String {
    if value.len() == 8 && all_digits(value) { mask(value, "#####-###") } else { value.to_owned() }
}

pub fn phone(value: &str) -> String {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    match digits.len() {
        _ if digits.starts_with('0') => value.to_owned(),
        8 => mask(&digits, "####-####"),
        9 => mask(&digits, "#####-####"),
        10 => mask(&digits, "(##) ####-####"),
        11 => mask(&digits, "(##) #####-####"),
        _ => value.to_owned(),
    }
}

pub fn document_number(value: &str) -> String {
    let number = value.trim_start_matches('0');
    if value.is_empty() || number.len() > 9 || !all_digits(number) {
        return value.to_owned();
    }
    mask(&format!("{number:0>9}"), "###.###.###")
}

pub fn series(value: &str) -> String {
    match value.trim_start_matches('0') {
        "" if !value.is_empty() => "0".to_owned(),
        series => series.to_owned(),
    }
}

pub fn join<'a>(parts: impl IntoIterator<Item = &'a str>, separator: &str) -> String {
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(separator)
}

fn all_digits(value: &str) -> bool {
    value.bytes().all(|b| b.is_ascii_digit())
}

fn mask(value: &str, pattern: &str) -> String {
    let mut chars = value.chars();
    pattern.chars().filter_map(|c| if c == '#' { chars.next() } else { Some(c) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_use_brazilian_separators() {
        assert_eq!(money("1234567.891"), "1.234.567,891");
        assert_eq!(money("0"), "0,00");
        assert_eq!(money(""), "");
        assert_eq!(money("-0.00"), "0,00");
        assert_eq!(money("-1500.5"), "-1.500,50");
        assert_eq!(money("abc"), "abc");
        assert_eq!(quantity("10.0000"), "10");
        assert_eq!(quantity("1.2500"), "1,25");
        assert_eq!(unit_price("3.1234567890"), "3,123456789");
        assert_eq!(unit_price("3"), "3,00");
    }

    #[test]
    fn rates_keep_every_significant_decimal() {
        assert_eq!(percent("0.05"), "0,05");
        assert_eq!(percent("0.0500"), "0,05");
        assert_eq!(percent("0.1"), "0,10");
        assert_eq!(percent("0.8375"), "0,8375");
        assert_eq!(percent("18.0000"), "18,00");
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(date_time("2026-07-01T08:09:10-03:00"), "01/07/2026 08:09:10");
        assert_eq!(date("2026-07-01"), "01/07/2026");
        assert_eq!(time("2026-07-01"), "");
        assert_eq!(date("ontem"), "ontem");
        assert_eq!(date("çççççççç"), "çççççççç");
    }

    #[test]
    fn times_convert_to_the_zone_of_the_reference() {
        let west = "2026-12-08T10:21:48-04:00";
        assert_eq!(date_time_in_zone_of("2026-12-08T11:21:49-03:00", west), "08/12/2026 10:21:49");
        assert_eq!(date_time_in_zone_of("2027-01-01T00:30:00-03:00", west), "31/12/2026 23:30:00");
        assert_eq!(date_time_in_zone_of("2028-02-28T23:30:00-05:00", west), "29/02/2028 00:30:00");
        assert_eq!(date_time_in_zone_of("2026-12-08T11:21:49", west), "08/12/2026 11:21:49");
    }

    #[test]
    fn identifiers() {
        assert_eq!(tax_id("12345678000195"), "12.345.678/0001-95");
        assert_eq!(tax_id("12ABC34501DE35"), "12.ABC.345/01DE-35");
        assert_eq!(tax_id("12345678909"), "123.456.789-09");
        assert_eq!(tax_id("EX-99"), "EX-99");
        assert_eq!(phone("11987654321"), "(11) 98765-4321");
        assert_eq!(postal_code("01001000"), "01001-000");
        assert_eq!(document_number("1234"), "000.001.234");
        assert_eq!(series("001"), "1");
        assert_eq!(series("0"), "0");
        assert_eq!(document_number(""), "");
        assert_eq!(series(""), "");
    }

    #[test]
    fn impossible_offsets_leave_the_time_as_stated() {
        for offset in ["+36000000:00", "+99:99", "-3:00", "+-1:00"] {
            let stated = format!("2026-08-10T13:57:47{offset}");
            assert_eq!(date_time_in_zone_of(&stated, "2026-08-10T13:57:00-03:00"), "10/08/2026 13:57:47");
        }
    }
}
