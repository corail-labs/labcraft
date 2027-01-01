//! The value of an element as `run.panel` gives it, in the JSON of commands.md 5, read against what each widget shows.

use kit_i18n::{Said, tf};
use serde_json::Value;

/// The text that an element shows of its value: the text the runtime wrote with its `format:` when it has one (spec 10),
/// otherwise [`text`].
pub fn shown(element: &crate::Element) -> String {
    element.text.clone().unwrap_or_else(|| element.value.as_ref().map(text).unwrap_or_default())
}

/// The text its field starts from when it is entered, to be corrected (ide.md 3, #614): the text of its `format:` when that
/// text is its value written in decimal, in its own unit or in another one, as for [`step_shown`]; otherwise its value as
/// the language writes it ([`text`]), `5` for `101` shown with `b`, so that what is corrected reads as a value; and nothing
/// for a value that a report cut, whose text is not all of it.
pub fn to_correct(element: &crate::Element) -> String {
    let Some(value) = element.value.as_ref() else { return shown(element) };
    if value.as_object().is_some_and(|fields| fields.contains_key("$len")) {
        return String::new();
    }
    match element.text.as_deref().map(|text| text.trim().trim_start_matches('+')) {
        Some(written) if decimal_of(written, value) => written.to_owned(),
        _ => text(value),
    }
}

/// Its value changed by the last digit it shows (ide.md 3), as a value typed is sent ([`typed_number`]): of the text of its
/// `format:` when that text is the value written in decimal ([`step`]), in its own unit or in another one; otherwise of its
/// value. An integer steps its value, by one: the decimals a format shows of it are not its own; and a text in another base
/// (`101` for 5, with `b`) is no decimal of it.
pub fn step_shown(element: &crate::Element, up: bool) -> Option<Value> {
    let value = element.value.as_ref();
    let text =
        element.text.as_deref().map(|text| text.trim().trim_start_matches('+')).filter(|text| value.is_some_and(|value| decimal_of(text, value)));
    let formatted = text.and_then(|text| step(&Value::String(text.to_owned()), up));
    let formatted = formatted.as_ref().and_then(Value::as_str).map(typed_number);
    formatted.or_else(|| element.value.as_ref().and_then(|value| step(value, up)))
}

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
    Some(short_name(written))
}

/// The name of a variant without its type: `Pass` for `Verdict.Pass` or `lib.Verdict.Pass`.
pub fn short_name(written: &str) -> &str {
    written.rsplit('.').next().unwrap_or(written)
}

/// Which of the variants of a `dropdown` a value is: the one written alike (`"Mode.Fast"`), or else the one of the same
/// name (`Fast`), the type being written in another way.
pub fn chosen(variants: &[String], value: Option<&Value>) -> Option<usize> {
    let value = value?;
    if let Some(index) = value.as_str().and_then(|written| variants.iter().position(|variant| variant == written)) {
        return Some(index);
    }
    let name = variant(value)?;
    variants.iter().position(|variant| short_name(variant) == name)
}

/// An `error` as `string.format` writes it (spec 5.4): `none`, or its category, its code when it is not 0, its message
/// when there is one, then each error merged into it after `; `: `io.timeout (-1073807339): no answer; dmm.overload`; the
/// merged errors that a report left out (`others_more`, commands.md 5) as `; and N more`. A value that is no error, as JSON
/// writes it.
pub fn error_text(value: &Value) -> String {
    let Value::Object(fields) = value else { return if value.is_null() { "none".to_owned() } else { text(value) } };
    let category = fields.get("category").map(text).unwrap_or_default();
    let code = code_text(fields);
    let msg = message(fields).unwrap_or_default();
    let mut written = labcraft_types::error_text(&category, &code, &msg);
    for other in others(fields) {
        written.push_str("; ");
        written.push_str(&error_text(other));
    }
    let left_out = left_out(fields);
    if left_out > 0 {
        written = tf!("{errors}; and {count} more", errors = written, count = left_out);
    }
    written
}

/// The two lines of an `error` shown: `none`, or its category and its code, then `+N` for the N errors merged into it;
/// and its message, when there is one.
pub fn error_lines(value: &Value) -> (String, Option<String>) {
    let Value::Object(fields) = value else { return (error_text(value), None) };
    let mut first = headline(fields);
    let merged = (others(fields).len() as u64).saturating_add(left_out(fields));
    if merged > 0 {
        first.push_str(&format!(" +{merged}"));
    }
    (first, message(fields))
}

/// The category of an error and its code when it is not 0: `io.timeout (-1073807339)`; a code beyond ±(2^53−1) comes as a
/// string of digits (commands.md 5).
fn headline(fields: &serde_json::Map<String, Value>) -> String {
    let category = fields.get("category").map(text).unwrap_or_default();
    let code = code_text(fields);
    labcraft_types::error_text(&category, &code, "")
}

/// The code of an error as text when it is a number or a string, else empty.
fn code_text(fields: &serde_json::Map<String, Value>) -> String {
    fields.get("code").filter(|code| code.is_number() || code.is_string()).map(text).unwrap_or_default()
}

/// The message of an error, when it has one: a message that a report cut comes as its head and `…` ([`text`]).
fn message(fields: &serde_json::Map<String, Value>) -> Option<String> {
    fields.get("message").map(text).filter(|message| !message.is_empty())
}

/// How many merged errors a report left out of `others` (commands.md 5).
fn left_out(fields: &serde_json::Map<String, Value>) -> u64 {
    fields.get("others_more").and_then(Value::as_u64).unwrap_or(0)
}

fn others(fields: &serde_json::Map<String, Value>) -> &[Value] {
    fields.get("others").and_then(Value::as_array).map_or(&[], Vec::as_slice)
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

/// What a value typed into a `numeric` element sends to the run (ide.md 3): [`typed_number`], but a number written alone,
/// one that is not finite included (`inf`, `NaN`), takes the unit the element shows (`Element::unit`), `5` being `"5 V"`; a
/// number and a unit go as `types` reads them typed into a control (`6v` is `"6 V"`, `500mv` is `"500 mV"`), which the run
/// converts or refuses, and a unit that spells two is refused here, with the text that names them; anything else goes as
/// typed, for the run to judge.
pub fn typed_value(element: &crate::Element, typed: &str) -> Result<Value, Said> {
    let value = typed_number(typed);
    let unit = element.unit.as_deref();
    let text = match &value {
        Value::Number(number) => return Ok(unit.map_or_else(|| value.clone(), |unit| Value::String(format!("{number} {unit}")))),
        Value::String(text) => text,
        _ => return Ok(value),
    };
    // A number that is not finite, which JSON writes as text (commands.md 5): `inf`, `-inf`, `nan`, in any case.
    if let Some(unit) = unit.filter(|_| text.parse::<f64>().is_ok_and(|x| !x.is_finite())) {
        return Ok(Value::String(format!("{text} {unit}")));
    }
    match labcraft_types::typed_quantity(text) {
        Some(Ok(read)) => Ok(Value::String(read)),
        Some(Err(ambiguous)) => Err(Said::message(ambiguous.to_string())),
        None => Ok(value),
    }
}

/// A value of an integer type: commands.md 5 writes every float with a fraction or an exponent (`12.0`, `1e16`), so a number,
/// or the number of a text with a unit, written without either is an integer.
fn integer(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.is_i64() || number.is_u64(),
        Value::String(text) => {
            let number = text.split(' ').next().unwrap_or_default();
            !number.is_empty() && number.trim_start_matches('-').bytes().all(|byte| byte.is_ascii_digit())
        }
        _ => false,
    }
}

/// Whether `text`, a number and its unit, writes `value` in decimal: in another unit (a format converts it, `0.2 kV` for
/// `230.0 V`), or in the same one rounded to the decimals it shows. Not for an integer.
fn decimal_of(text: &str, value: &Value) -> bool {
    if integer(value) {
        return false;
    }
    let split = |written: &str| {
        let mut parts = written.splitn(2, ' ');
        (parts.next().unwrap_or_default().to_owned(), parts.next().unwrap_or_default().to_owned())
    };
    let (number, unit) = split(text);
    let (own, own_unit) = match value {
        Value::Number(number) => (number.to_string(), String::new()),
        Value::String(written) => split(written),
        _ => return false,
    };
    let (Ok(shown), Ok(own)) = (number.parse::<f64>(), own.parse::<f64>()) else { return false };
    if number.contains(['e', 'E']) || !shown.is_finite() {
        return false;
    }
    if unit != own_unit {
        return true;
    }
    let decimals = number.split_once('.').map_or(0, |(_, fraction)| fraction.len());
    let half = 0.5 * 10f64.powi(-i32::try_from(decimals).unwrap_or(i32::MAX));
    (shown - own).abs() <= half * (1.0 + 1e-9)
}
