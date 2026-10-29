//! One SVG path lexical grammar for D2108 and native typed geometry.
pub(crate) fn scan(data: &str, group: impl FnMut(u8, bool, &[&str])) -> Result<(), String> {
    scan_groups(data, group)
}
fn scan_groups(data: &str, mut group: impl FnMut(u8, bool, &[&str])) -> Result<(), String> {
    let bytes = data.as_bytes();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while bytes.get(*i).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> Option<&str> {
        let start = *i;
        if matches!(bytes.get(*i), Some(b'+' | b'-')) {
            *i += 1;
        }
        let mut digits = false;
        while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
            digits = true;
        }
        if bytes.get(*i) == Some(&b'.') {
            *i += 1;
            while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
                digits = true;
            }
        }
        if digits && matches!(bytes.get(*i), Some(b'e' | b'E')) {
            let save = *i;
            *i += 1;
            if matches!(bytes.get(*i), Some(b'+' | b'-')) {
                *i += 1;
            }
            let mut exp = false;
            while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
                exp = true;
            }
            if !exp {
                *i = save;
            }
        }
        if !digits {
            *i = start;
        }
        digits.then(|| &data[start..*i])
    };
    skip(&mut i);
    if i >= bytes.len() {
        return Err("path data is empty".to_string());
    }
    let mut first = true;
    while i < bytes.len() {
        let Some(&command) = bytes.get(i) else { break };
        let arity = match command.to_ascii_uppercase() {
            b'M' | b'L' | b'T' => 2,
            b'H' | b'V' => 1,
            b'C' => 6,
            b'S' | b'Q' => 4,
            b'A' => 7,
            b'Z' => 0,
            _ => return Err(format!("`{}` is not a path command", char::from(command))),
        };
        if first && !command.eq_ignore_ascii_case(&b'M') {
            return Err("path data starts with `M` or `m`".to_string());
        }
        first = false;
        i += 1;
        skip(&mut i);
        if arity == 0 {
            group(command, true, &[]);
            continue;
        }
        let mut groups = 0;
        loop {
            let mut values = [""; 7];
            let mut read = 0;
            while read < arity {
                // SVG arc flags are single digits, so `... 0110 20`
                // means flags0/1 followed by the endpoint10,20. Other
                // number groups retain the same shared lexical grammar.
                let value = if command.eq_ignore_ascii_case(&b'A') && matches!(read, 3 | 4) {
                    if matches!(bytes.get(i), Some(b'0' | b'1')) {
                        let start = i;
                        i += 1;
                        Some(&data[start..i])
                    } else {
                        None
                    }
                } else {
                    number(&mut i)
                };
                let Some(value) = value else { break };
                values[read] = value;
                read += 1;
                skip(&mut i);
            }
            if read == 0 && groups > 0 {
                break;
            }
            if read != arity {
                return Err(format!("`{}` takes {arity} numbers", char::from(command)));
            }
            group(command, groups == 0, &values[..arity]);
            groups += 1;
        }
    }
    Ok(())
}
