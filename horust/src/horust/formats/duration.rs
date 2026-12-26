use jiff::fmt::friendly::SpanPrinter;
use serde::{Deserialize, Deserializer, Serializer, de};
use std::time::Duration;

pub(super) fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Duration, D::Error> {
    let input = String::deserialize(de)?;
    parse(&input)
        .ok_or_else(|| de::Error::invalid_value(de::Unexpected::Str(&input), &"a duration"))
}

pub(super) fn serialize<S: Serializer>(duration: &Duration, ser: S) -> Result<S::Ok, S::Error> {
    ser.serialize_str(&SpanPrinter::new().unsigned_duration_to_string(duration))
}

fn parse(mut input: &str) -> Option<Duration> {
    if input == "0" {
        return Some(Duration::ZERO);
    }
    let mut total = Duration::ZERO;
    loop {
        // Parse each term separately: existing configs may repeat or reorder units.
        let start = input.find(is_unit_char)?;
        let (number, rest) = input.split_at(start);
        let (unit, tail) = rest.split_at(rest.find(|c| !is_unit_char(c)).unwrap_or(rest.len()));
        total = total.checked_add(parse_term(number, unit)?)?;
        input = tail.trim_start();
        if input.is_empty() {
            return Some(total);
        }
    }
}

fn is_unit_char(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '\u{b5}'
}

fn parse_term(number: &str, unit: &str) -> Option<Duration> {
    let number: String = number.split_whitespace().collect();
    let (integer, fraction) = match number.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (number.as_str(), None),
    };
    let count = parse_digits(integer)?;
    let scale = match unit {
        "nanos" | "nsec" | "ns" => Duration::from_nanos(1),
        "usec" | "us" | "\u{b5}s" => Duration::from_micros(1),
        "millis" | "msec" | "ms" => Duration::from_millis(1),
        "seconds" | "second" | "secs" | "sec" | "s" => Duration::from_secs(1),
        "minutes" | "minute" | "min" | "mins" | "m" => Duration::from_secs(60),
        "hours" | "hour" | "hr" | "hrs" | "h" => Duration::from_secs(3_600),
        // Horust has always treated these as fixed durations, not calendar units.
        "days" | "day" | "d" => Duration::from_secs(86_400),
        "weeks" | "week" | "wk" | "wks" | "w" => Duration::from_secs(604_800),
        "months" | "month" | "M" => Duration::from_secs(2_630_016),
        "years" | "year" | "yr" | "yrs" | "y" => Duration::from_secs(31_557_600),
        _ => return None,
    };
    let duration = if scale.as_secs() > 0 {
        Duration::from_secs(count.checked_mul(scale.as_secs())?)
    } else {
        Duration::from_nanos(count.checked_mul(u64::from(scale.subsec_nanos()))?)
    };
    match fraction {
        Some(fraction) => duration.checked_add(parse_fraction(fraction, scale)?),
        None => Some(duration),
    }
}

fn parse_digits(digits: &str) -> Option<u64> {
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn parse_fraction(digits: &str, scale: Duration) -> Option<Duration> {
    if scale == Duration::from_nanos(1) {
        return None;
    }
    // The existing format requires whole seconds for fractional hours and larger units.
    let in_seconds = scale.as_secs() >= 3_600;
    let units = if in_seconds {
        scale.as_secs()
    } else {
        u64::try_from(scale.as_nanos()).ok()?
    };
    let divisor = 10u64.checked_pow(digits.len().try_into().ok()?)?;
    let numerator = parse_digits(digits)?.checked_mul(units)?;
    if numerator % divisor != 0 {
        return None;
    }
    let value = numerator / divisor;
    Some(if in_seconds {
        Duration::from_secs(value)
    } else {
        Duration::from_nanos(value)
    })
}
