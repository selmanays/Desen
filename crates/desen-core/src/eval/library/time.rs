//! `logic.functions.time` (spec 05 §15.6): UTC calendar arithmetic on the
//! proleptic Gregorian calendar, without leap seconds.
//!
//! The `local` zone and the CLDR formatting functions need tzdb and locale
//! data this engine build does not carry (`super::unimplemented_call`).

use std::rc::Rc;

use super::{Args, domain, kind_error};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::expr::Eval;
use crate::eval::ops::{self, TIME_LIMIT, time_value};
use crate::syntax::node::BinaryOp;
use crate::value::{Record, Value};

const DAY_MS: i128 = 86_400_000;

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant).
fn days_from_civil(year: i128, month: i128, day: i128) -> i128 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day number: (year, month 1–12, day 1–31).
fn civil_from_days(days: i128) -> (i128, i128, i128) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i128::from(month <= 2), month, day)
}

fn is_leap(year: i128) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i128, month: i128) -> i128 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// UTC parts of a time: (year, month, day, hour, minute, second, ms,
/// weekday with Monday 1 and Sunday 7).
fn utc_parts(ms: f64) -> [i128; 8] {
    let ms = ms as i128;
    let days = ms.div_euclid(DAY_MS);
    let in_day = ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    // 1970-01-01 was a Thursday.
    let weekday = (days + 3).rem_euclid(7) + 1;
    [year, month, day, in_day / 3_600_000, in_day / 60_000 % 60, in_day / 1000 % 60, in_day % 1000, weekday]
}

/// `YYYY-MM-DDTHH:MM:SS.sssZ` (04 §10); years outside 0–9999 use the
/// ECMAScript expanded form `±YYYYYY`.
pub(crate) fn iso_text(ms: f64) -> String {
    let [year, month, day, hour, minute, second, milli, _] = utc_parts(ms);
    let year = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:06}", -year)
    } else {
        format!("+{year:06}")
    };
    format!("{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
}

/// A time's native zero has a valid ISO spelling; the author still supplies
/// the text argument. This tuple is private construction proof metadata.
pub(crate) fn construction_witness(function: &str) -> Option<super::ConstructionWitness> {
    (function == "time").then_some(super::ConstructionWitness {
        signature: "(iso: text) → time?",
        complete: |types| match types {
            [crate::types::Type::Text] => Some(vec![Value::text(&iso_text(0.0))]),
            _ => None,
        },
    })
}

/// Reads exactly `n` ASCII digits.
fn digits(text: &str, at: usize, n: usize) -> Option<i128> {
    let part = text.get(at..at + n)?;
    part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())?
}

/// `time(iso)`: an RFC 3339 `date-time` (fractions truncated to ms) or a
/// `full-date` read as UTC midnight. A leap second (`:60`) has no time value
/// and reads as invalid.
pub(crate) fn parse_iso(text: &str) -> Option<f64> {
    let b = text.as_bytes();
    let (year, month, day) = (digits(text, 0, 4)?, digits(text, 5, 2)?, digits(text, 8, 2)?);
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if b.len() == 10 {
        return Some((days * DAY_MS) as f64);
    }
    if !matches!(b.get(10), Some(b'T' | b't')) || b.get(13) != Some(&b':') || b.get(16) != Some(&b':') {
        return None;
    }
    let (hour, minute, second) = (digits(text, 11, 2)?, digits(text, 14, 2)?, digits(text, 17, 2)?);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let mut at = 19;
    let mut milli = 0;
    if b.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while b.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == start {
            return None;
        }
        let fraction = text.get(start..at)?;
        let first3: String = fraction.chars().chain(std::iter::repeat('0')).take(3).collect();
        milli = first3.parse().ok()?;
    }
    let offset_minutes = match b.get(at) {
        Some(b'Z' | b'z') if b.len() == at + 1 => 0,
        Some(sign @ (b'+' | b'-')) if b.len() == at + 6 && b.get(at + 3) == Some(&b':') => {
            let (h, m) = (digits(text, at + 1, 2)?, digits(text, at + 4, 2)?);
            if h > 23 || m > 59 {
                return None;
            }
            let minutes = h * 60 + m;
            if *sign == b'-' { -minutes } else { minutes }
        }
        _ => return None,
    };
    let ms =
        days * DAY_MS + hour * 3_600_000 + minute * 60_000 + second * 1000 + milli - offset_minutes * 60_000;
    Some(ms as f64)
}

fn time_arg(a: &Args<'_, '_>, i: usize) -> EvalResult<f64> {
    match a.value(i)? {
        Value::Time(ms) => Ok(*ms),
        other => Err(kind_error(a.name, "a time", other)),
    }
}

/// The functions whose second argument is a zone, `local | utc = local`.
pub(super) const ZONED: [&str; 2] = ["time-parts", "make-time"];

pub(super) fn in_zone(name: &str, zone: &str) -> String {
    format!("`{name}` in the `{zone}` zone")
}

/// The zone argument; `local` needs tzdb, which this engine build does not
/// carry.
fn utc_zone(a: &Args<'_, '_>, i: usize) -> EvalResult<()> {
    let zone = if a.len() > i { a.symbol(i)? } else { "local" };
    match zone {
        "utc" => Ok(()),
        "local" => Err(EvalError::not_implemented(&in_zone(a.name, zone))),
        other => Err(domain(format!("`{}` has no zone `{other}`.", a.name))),
    }
}

/// A whole-number field of `make-time`'s parts; absent optional fields are 0.
fn part(parts: &Record, name: &str, required: bool) -> EvalResult<i128> {
    match parts.get(name) {
        Some(Value::Number(x)) => {
            if x.fract() != 0.0 {
                return Err(domain(format!("The `{name}` of `make-time` must be a whole number.")));
            }
            // Beyond this every combination is far out of the time range.
            if x.abs() > 1e17 {
                return Err(EvalError::new("R7004", "The time is out of range."));
            }
            Ok(*x as i128)
        }
        None | Some(Value::None) if !required => Ok(0),
        _ => Err(EvalError::new("R7006", format!("`make-time` needs a number `{name}`."))),
    }
}

pub(super) fn call(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "now" => {
            a.arity(0, 1)?;
            match a.form(|| a.len()) {
                0 => time_value(ev.env.now()?),
                _ => match a.value(0)? {
                    Value::Duration(step) => {
                        if *step < 16.0 {
                            return Err(domain("The step of `now` is at least 16ms."));
                        }
                        time_value(ev.env.now_step(*step)?)
                    }
                    other => Err(kind_error(a.name, "a duration", other)),
                },
            }
        }
        "time" => {
            a.arity(1, 1)?;
            match parse_iso(a.text(0)?) {
                Some(ms) if ms.abs() <= TIME_LIMIT => Ok(Value::Time(ms + 0.0)),
                _ => Ok(Value::None),
            }
        }
        "add-time" => {
            a.arity(2, 2)?;
            ops::arithmetic(BinaryOp::Add, &Value::Time(time_arg(a, 0)?), a.value(1)?)
        }
        "diff" => {
            a.arity(2, 2)?;
            ops::arithmetic(BinaryOp::Sub, &Value::Time(time_arg(a, 0)?), &Value::Time(time_arg(a, 1)?))
        }
        "time-parts" => {
            a.arity(1, 2)?;
            let ms = time_arg(a, 0)?;
            utc_zone(a, 1)?;
            let names = ["year", "month", "day", "hour", "minute", "second", "millisecond", "weekday"];
            let parts = utc_parts(ms);
            Ok(Value::record(
                names
                    .iter()
                    .zip(parts)
                    .map(|(name, x)| (Rc::from(*name), Value::Number(x as f64 + 0.0)))
                    .collect(),
            ))
        }
        "make-time" => {
            a.arity(1, 2)?;
            let parts = a.map(0)?;
            utc_zone(a, 1)?;
            let (year, month, day) =
                (part(parts, "year", true)?, part(parts, "month", true)?, part(parts, "day", true)?);
            let (hour, minute) = (part(parts, "hour", false)?, part(parts, "minute", false)?);
            let (second, milli) = (part(parts, "second", false)?, part(parts, "millisecond", false)?);
            // Months and days overflow into the next unit (05 §15.6).
            let months = year * 12 + (month - 1);
            let days = days_from_civil(months.div_euclid(12), months.rem_euclid(12) + 1, 1) + (day - 1);
            let ms = days * DAY_MS + hour * 3_600_000 + minute * 60_000 + second * 1000 + milli;
            if ms.abs() > TIME_LIMIT as i128 {
                return Err(EvalError::new("R7004", "The time is out of range."));
            }
            time_value(ms as f64)
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}
