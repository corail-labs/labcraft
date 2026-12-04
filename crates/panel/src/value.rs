//! The value of an element as `run.panel` gives it, in the JSON of commands.md 5, read against what each widget shows.

use serde_json::Value;

/// The text of a value as a widget shows it: a number or a string as JSON writes it (a number with a unit is already the
/// text of the language, `"230.03 V"`), a complex number as `re + im i`, a value that a report cut (`$len`, `$head`)
/// as its head and `…`, anything else as compact JSON.
pub fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Object(fields) => {
            if let (Some(re), Some(im), 2) = (fields.get("re"), fields.get("im"), fields.len()) {
                return complex(&text(re), &text(im));
            }
            if let (Some(head), true) = (fields.get("$head"), fields.contains_key("$len")) {
                return format!("{}…", text(head));
            }
            value.to_string()
        }
        Value::Array(_) => value.to_string(),
    }
}

/// A complex number as the language writes it (spec 5.4): `1.0 - 2.0i`, its unit once at the end, `1.0 - 0.5i V`, from its
/// parts as JSON writes them, each with its unit (`"1.0 V"`, `"-0.5 V"`).
fn complex(re: &str, im: &str) -> String {
    let (re, unit) = split_unit(re);
    let (im, _) = split_unit(im);
    let (sign, magnitude) = match im.strip_prefix('-') {
        Some(magnitude) => ('-', magnitude),
        None => ('+', im),
    };
    match unit {
        Some(unit) => format!("{re} {sign} {magnitude}i {unit}"),
        None => format!("{re} {sign} {magnitude}i"),
    }
}

/// A number with its unit as JSON writes it (commands.md 5), `"230.03 V"`: the number, and the unit after the first space.
pub fn split_unit(written: &str) -> (&str, Option<&str>) {
    written.split_once(' ').map_or((written, None), |(number, unit)| (number, Some(unit)))
}

/// The name of the variant of an enumeration (`"Verdict.Pass"`, or `{ "Reading.Value": [...] }` for one with values),
/// without its type: `Pass`, `Value`.
pub fn variant(value: &Value) -> Option<&str> {
    let written = match value {
        Value::String(text) => text.as_str(),
        Value::Object(fields) if fields.len() == 1 => fields.keys().next()?.as_str(),
        _ => return None,
    };
    Some(written.rsplit('.').next().unwrap_or(written))
}

/// The value of a `bool`, `false` for none.
pub fn flag(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true)))
}

/// A `numeric` changed by its last digit shown (ide.md 3), up or down: `12` gives `13`, `0.25` gives `0.26`, `"230.03 V"`
/// gives `"230.04 V"`, in decimal, exactly. `None` for a value that has no such digit: a complex number, an exponent, no
/// value.
pub fn step(value: &Value, up: bool) -> Option<Value> {
    match value {
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                return Some(Value::from(if up { integer.saturating_add(1) } else { integer.saturating_sub(1) }));
            }
            if let Some(integer) = number.as_u64() {
                return Some(Value::from(if up { integer.saturating_add(1) } else { integer.saturating_sub(1) }));
            }
            let x = number.as_f64()?;
            let moved: f64 = stepped(&number.to_string(), up)?.parse().ok()?;
            // Past 17 significant digits the decimal step is below the gap between two floats: the next float, then.
            let moved = if moved == x { if up { x.next_up() } else { x.next_down() } } else { moved };
            serde_json::Number::from_f64(moved).map(Value::Number)
        }
        Value::String(written) => {
            let (number, unit) = split_unit(written);
            let text = stepped(number, up)?;
            Some(Value::String(match unit {
                Some(unit) => format!("{text} {unit}"),
                None => text,
            }))
        }
        _ => None,
    }
}

/// The decimal text of a number moved by one of its last digit, with as many decimals, computed on its digits: `-0.1` up
/// gives `0.0`, `9` up gives `10`. `None` for a text that is not a plain decimal of at most 38 digits.
fn stepped(number: &str, up: bool) -> Option<String> {
    let (negative, magnitude) = match number.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, number),
    };
    let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
    let digits = format!("{whole}{fraction}");
    if whole.is_empty() || digits.len() > 38 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let scaled: i128 = digits.parse().ok()?;
    let signed = if negative { -scaled } else { scaled };
    let moved = if up { signed.checked_add(1)? } else { signed.checked_sub(1)? };
    let text = format!("{:0width$}", moved.unsigned_abs(), width = fraction.len() + 1);
    let (whole, fraction_moved) = text.split_at_checked(text.len().checked_sub(fraction.len())?)?;
    let sign = if moved < 0 { "-" } else { "" };
    Some(if fraction.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole}.{fraction_moved}") })
}

/// What a value typed into a `numeric` sends to the run (commands.md 5, an argument): a number when it is one, written
/// alone; otherwise the text, which the run reads as a literal of the language (`230 V`, `0.23 kV`) or refuses.
pub fn typed_number(typed: &str) -> Value {
    let typed = typed.trim();
    if let Ok(integer) = typed.parse::<i64>() {
        return Value::from(integer);
    }
    match typed.parse::<f64>().ok().filter(|x| x.is_finite()).and_then(serde_json::Number::from_f64) {
        Some(number) => Value::Number(number),
        None => Value::String(typed.to_owned()),
    }
}
