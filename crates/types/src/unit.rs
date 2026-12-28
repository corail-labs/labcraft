//! Physical units (spec 3.3): a vector of exponents over the 7 base dimensions, and a scale.

use std::fmt;
use std::iter::Peekable;
use std::str::Chars;

use crate::code::Code;
use crate::limits::MAX_NESTING;
use crate::name::normalize;

const DIMENSIONS: usize = 7;
const DIMENSION_NAMES: [&str; DIMENSIONS] = ["m", "kg", "s", "A", "K", "mol", "cd"];

/// The scale of a unit, as exponents of 2, 3 and 5: every unit of the table is exact in these
/// (`min` is 2^2 * 3 * 5, `°F` is 5 / 3^2), so two units are equal whatever the order of the
/// operations that made them, and on every target. A floating-point factor gives neither.
const SCALE_PRIMES: usize = 3;
type Scale = [i32; SCALE_PRIMES];
const PRIMES: [f64; SCALE_PRIMES] = [2.0, 3.0, 5.0];
const PRIMES_LOG10: [f64; SCALE_PRIMES] = [std::f64::consts::LOG10_2, 0.477_121_254_719_662_4, 0.698_970_004_336_018_8];

/// Beyond this power of ten, a scale cannot be applied to a number (`LC3016`). It is checked on each
/// side of the fraction, which also bounds each exponent, and with it the work of writing a scale.
const MAX_SCALE_LOG10: f64 = 300.0;

const fn ten(power: i32) -> Scale {
    [power, 0, power]
}

/// A temperature scale: kelvins = (value + 273.15) for `°C`, (value + 459.67) * 5 / 9 for `°F`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum Offset {
    None,
    Celsius,
    Fahrenheit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Unit {
    exponents: [i8; DIMENSIONS],
    scale: Scale,
    offset: Offset,
}

const fn unit(exponents: [i8; DIMENSIONS], scale: Scale, offset: Offset) -> Unit {
    Unit { exponents, scale, offset }
}

struct NamedUnit {
    name: &'static str,
    unit: Unit,
    takes_a_prefix: bool,
}

const fn entry(name: &'static str, exponents: [i8; DIMENSIONS]) -> NamedUnit {
    NamedUnit { name, unit: unit(exponents, ten(0), Offset::None), takes_a_prefix: true }
}

const fn no_prefix(name: &'static str, exponents: [i8; DIMENSIONS], scale: Scale, offset: Offset) -> NamedUnit {
    NamedUnit { name, unit: unit(exponents, scale, offset), takes_a_prefix: false }
}

/// The table of spec 3.3, in the order that display prefers. Exponents: m, kg, s, A, K, mol, cd.
const NAMED_UNITS: &[NamedUnit] = &[
    entry("m", [1, 0, 0, 0, 0, 0, 0]),
    no_prefix("kg", [0, 1, 0, 0, 0, 0, 0], ten(0), Offset::None),
    NamedUnit { name: "g", unit: unit([0, 1, 0, 0, 0, 0, 0], ten(-3), Offset::None), takes_a_prefix: true },
    entry("s", [0, 0, 1, 0, 0, 0, 0]),
    entry("A", [0, 0, 0, 1, 0, 0, 0]),
    entry("K", [0, 0, 0, 0, 1, 0, 0]),
    entry("mol", [0, 0, 0, 0, 0, 1, 0]),
    entry("cd", [0, 0, 0, 0, 0, 0, 1]),
    entry("Hz", [0, 0, -1, 0, 0, 0, 0]),
    entry("N", [1, 1, -2, 0, 0, 0, 0]),
    entry("Pa", [-1, 1, -2, 0, 0, 0, 0]),
    entry("J", [2, 1, -2, 0, 0, 0, 0]),
    entry("W", [2, 1, -3, 0, 0, 0, 0]),
    entry("C", [0, 0, 1, 1, 0, 0, 0]),
    entry("V", [2, 1, -3, -1, 0, 0, 0]),
    entry("F", [-2, -1, 4, 2, 0, 0, 0]),
    entry("\u{03A9}", [2, 1, -3, -2, 0, 0, 0]),
    entry("S", [-2, -1, 3, 2, 0, 0, 0]),
    entry("Wb", [2, 1, -2, -1, 0, 0, 0]),
    entry("T", [0, 1, -2, -1, 0, 0, 0]),
    entry("H", [2, 1, -2, -2, 0, 0, 0]),
    no_prefix("min", [0, 0, 1, 0, 0, 0, 0], [2, 1, 1], Offset::None),
    no_prefix("h", [0, 0, 1, 0, 0, 0, 0], [4, 2, 2], Offset::None),
    no_prefix("\u{00B0}C", [0, 0, 0, 0, 1, 0, 0], ten(0), Offset::Celsius),
    no_prefix("\u{00B0}F", [0, 0, 0, 0, 1, 0, 0], [0, -2, 1], Offset::Fahrenheit),
];

const PREFIXES: [(char, i32); 7] = [('p', -12), ('n', -9), ('\u{00B5}', -6), ('m', -3), ('k', 3), ('M', 6), ('G', 9)];

/// Every unit that one name writes (spec 3.3), what a list of units offers (visual notation 2.6, 2.7): each name of the
/// table, in its order, each followed by its prefixed forms when it takes them (`V`, `pV`, `nV`, `µV`, `mV`, `kV`, `MV`,
/// `GV`). With `prefixed` false, the names of the table alone.
pub fn unit_names(prefixed: bool) -> Vec<String> {
    let mut names = Vec::new();
    for named in NAMED_UNITS {
        names.push(named.name.to_owned());
        if prefixed && named.takes_a_prefix {
            // `kg` is a name of the table already, not `g` with a prefix.
            let forms = PREFIXES.iter().map(|(prefix, _)| format!("{prefix}{}", named.name));
            names.extend(forms.filter(|form| !NAMED_UNITS.iter().any(|other| other.name == form)));
        }
    }
    names
}

impl NamedUnit {
    fn with_prefix(&self, power: i32) -> Unit {
        let [two, three, five] = self.unit.scale;
        Unit { scale: [two + power, three, five + power], ..self.unit }
    }
}

/// A whole number in base 10^9, least significant first: the side of a ratio of scales can reach 10^300, and its
/// nearest `f64` comes from its decimal text, which `parse` rounds correctly on every target.
struct Decimal(Vec<u64>);

impl Decimal {
    const BASE: u64 = 1_000_000_000;

    fn one() -> Self {
        Decimal(vec![1])
    }

    fn multiply(&mut self, by: u32) {
        let mut carry = 0_u64;
        for limb in &mut self.0 {
            let product = *limb * u64::from(by) + carry;
            *limb = product % Self::BASE;
            carry = product / Self::BASE;
        }
        if carry > 0 {
            self.0.push(carry);
        }
    }

    fn nearest(&self) -> f64 {
        let mut limbs = self.0.iter().rev();
        let mut text = limbs.next().map_or_else(String::new, u64::to_string);
        for limb in limbs {
            text.push_str(&format!("{limb:09}"));
        }
        text.parse().unwrap_or(f64::INFINITY)
    }
}

/// An exponent stays within ±127 (`docs/cli.md`, `LC1006`), which `i8` alone does not say.
fn exponent_in_bounds(exponent: i8) -> Option<i8> {
    (exponent != i8::MIN).then_some(exponent)
}

fn scale_in_bounds(scale: Scale) -> Option<Scale> {
    let side = |sign: f64| -> f64 { scale.iter().zip(PRIMES_LOG10).map(|(exponent, log)| (f64::from(*exponent) * sign).max(0.0) * log).sum() };
    (side(1.0) <= MAX_SCALE_LOG10 && side(-1.0) <= MAX_SCALE_LOG10).then_some(scale)
}

/// `mul` and `div`: the same operation on the exponents and on the scale. The result has no offset.
fn combine(a: &Unit, b: &Unit, on_exponents: fn(i8, i8) -> Option<i8>, on_scale: fn(i32, i32) -> Option<i32>) -> Option<Unit> {
    let mut exponents = [0; DIMENSIONS];
    for ((slot, x), y) in exponents.iter_mut().zip(&a.exponents).zip(&b.exponents) {
        *slot = exponent_in_bounds(on_exponents(*x, *y)?)?;
    }
    let mut scale = ten(0);
    for ((slot, x), y) in scale.iter_mut().zip(&a.scale).zip(&b.scale) {
        *slot = on_scale(*x, *y)?;
    }
    Some(Unit { exponents, scale: scale_in_bounds(scale)?, offset: Offset::None })
}

impl Unit {
    /// A dimensionless number, the default.
    pub const ONE: Unit = unit([0; DIMENSIONS], ten(0), Offset::None);

    /// What a `duration` converts to and from (spec 3.1).
    pub const SECOND: Unit = unit([0, 0, 1, 0, 0, 0, 0], ten(0), Offset::None);

    /// The difference of two temperatures (spec 3.3).
    pub const KELVIN: Unit = unit([0, 0, 0, 0, 1, 0, 0], ten(0), Offset::None);

    /// `°C` or `°F`, a scale with an offset.
    pub fn is_temperature_scale(&self) -> bool {
        self.offset != Offset::None
    }

    /// A unit of the table of named units, with its prefix, in its one spelling (R-20): `V`, `mV`.
    pub fn from_name(name: &str) -> Option<Unit> {
        let exact = |name: &str| NAMED_UNITS.iter().find(|named| named.name == name);
        if let Some(named) = exact(name) {
            return Some(named.unit);
        }
        let mut chars = name.chars();
        let first = chars.next()?;
        let (_, power) = PREFIXES.iter().find(|(prefix, _)| *prefix == first)?;
        let named = exact(chars.as_str()).filter(|named| named.takes_a_prefix)?;
        Some(named.with_prefix(*power))
    }

    /// `mul`: adds the exponents. `None` when an exponent or the scale goes out of bounds (`LC3016`).
    /// An operation drops the offset: in `V/°C`, a temperature counts as a difference.
    #[must_use]
    pub fn mul(&self, other: &Unit) -> Option<Unit> {
        combine(self, other, i8::checked_add, i32::checked_add)
    }

    /// `div`: subtracts the exponents.
    #[must_use]
    pub fn div(&self, other: &Unit) -> Option<Unit> {
        combine(self, other, i8::checked_sub, i32::checked_sub)
    }

    /// `pow`: multiplies the exponents by a constant integer.
    #[must_use]
    pub fn pow(&self, exponent: i32) -> Option<Unit> {
        let mut exponents = [0; DIMENSIONS];
        for (slot, x) in exponents.iter_mut().zip(&self.exponents) {
            *slot = exponent_in_bounds(i8::try_from(i32::from(*x).checked_mul(exponent)?).ok()?)?;
        }
        let mut scale = ten(0);
        for (slot, x) in scale.iter_mut().zip(&self.scale) {
            *slot = x.checked_mul(exponent)?;
        }
        Some(Unit { exponents, scale: scale_in_bounds(scale)?, offset: Offset::None })
    }

    /// `sqrt`: divides the exponents by 2. `None` when an exponent is odd, or when the scale is not an
    /// exact square, as in `sqrt(kV*V)`, whose value would not be exact either (`LC3016`).
    #[must_use]
    pub fn sqrt(&self) -> Option<Unit> {
        let mut exponents = [0; DIMENSIONS];
        for (slot, x) in exponents.iter_mut().zip(&self.exponents) {
            *slot = (x % 2 == 0).then_some(x / 2)?;
        }
        let mut scale = ten(0);
        for (slot, x) in scale.iter_mut().zip(&self.scale) {
            *slot = (x % 2 == 0).then_some(x / 2)?;
        }
        Some(Unit { exponents, scale, offset: Offset::None })
    }

    /// What a temperature scale adds to a value to make it start at absolute zero, in its own unit: kelvins are
    /// (value + offset) × scale, 273.15 for `°C` and 459.67 for `°F`. `None` for every other unit (spec 3.3).
    pub fn offset(&self) -> Option<f64> {
        match self.offset {
            Offset::None => None,
            Offset::Celsius => Some(273.15),
            Offset::Fahrenheit => Some(459.67),
        }
    }

    /// The ratio of the scale of this unit to that of `to`, as a numerator and a denominator in lowest terms, each the
    /// nearest `f64` of its integer (spec 3.3): `mV` to `V` is (1, 1000), `min` to `h` is (1, 60), `°F` to `K` is (5, 9).
    pub fn scale_ratio(&self, to: &Unit) -> (f64, f64) {
        let (mut numerator, mut denominator) = (Decimal::one(), Decimal::one());
        for ((from, to), prime) in self.scale.iter().zip(&to.scale).zip([2_u32, 3, 5]) {
            let exponent = i64::from(*from) - i64::from(*to);
            let side = if exponent > 0 { &mut numerator } else { &mut denominator };
            for _ in 0..exponent.unsigned_abs() {
                side.multiply(prime);
            }
        }
        (numerator.nearest(), denominator.nearest())
    }

    /// Whether a value can go from this unit to `to`: the ratio of their scales is a scale too, and stays within the bounds
    /// of one, 1e300 on each side of its fraction (spec 3.3, `LC3016`). `GV^33` to `mV^33` is 1e396, which no `f64` holds. Each
    /// unit is within those bounds, so a `duration`, in seconds, always converts.
    pub fn scales_to(&self, to: &Unit) -> bool {
        let mut ratio = ten(0);
        for ((slot, from), to) in ratio.iter_mut().zip(&self.scale).zip(&to.scale) {
            let Some(exponent) = from.checked_sub(*to) else { return false };
            *slot = exponent;
        }
        scale_in_bounds(ratio).is_some()
    }

    /// The condition of `add`, `sub` and comparisons, and of an implicit conversion (spec 3.3).
    pub fn same_dimension(&self, other: &Unit) -> bool {
        self.exponents == other.exponents
    }

    /// The name of this unit in the table, with its prefix.
    fn name(&self) -> Option<String> {
        for named in NAMED_UNITS {
            if named.unit == *self {
                return Some(named.name.to_owned());
            }
            if named.takes_a_prefix {
                for (prefix, power) in PREFIXES {
                    if named.with_prefix(power) == *self {
                        return Some(format!("{prefix}{}", named.name));
                    }
                }
            }
        }
        None
    }

    /// The units whose product is this one, each with its exponent, 0 for one that is not in it: the base units, some with a
    /// prefix, then `h`, `min` and `°F`. Every scale is made of the 10^3 of the prefixes, the 2^2 * 3 * 5 of a `min` for a `s`
    /// (an `h` is two of them) and the 5 / 3^2 of a `°F` for a `K`, in one way.
    fn factors(&self) -> Vec<(String, i32)> {
        let [two, three, five] = self.scale;
        let fahrenheit = two - five - three;
        let minutes = 2 * (two - five) - three;
        let power = two - 2 * minutes;
        let (hours, minutes) = (minutes / 2, minutes % 2);
        let prefixed = |name: &str, power: i32| Unit { scale: ten(power), ..Unit::from_name(name)? }.name();
        let mut factors: Vec<(String, i32)> = DIMENSION_NAMES
            .iter()
            .zip(self.exponents)
            .map(|(name, exponent)| {
                let given = match *name {
                    "s" => hours + minutes,
                    "K" => fahrenheit,
                    _ => 0,
                };
                ((*name).to_owned(), i32::from(exponent) - given)
            })
            .collect();
        // The power of ten goes whole on the first base unit that a prefix can give it (`mm^2`, `mA*h`), one of the numerator
        // when there is one. Without any, it goes on metres of their own, over as many (`m*km`, `mm/m`).
        let above = factors.iter().any(|(_, exponent)| *exponent > 0);
        let carried = factors.iter_mut().filter(|(_, exponent)| if above { *exponent > 0 } else { *exponent < 0 }).any(|(name, exponent)| {
            match prefixed(name, power / *exponent) {
                Some(carrier) if power % *exponent == 0 => {
                    *name = carrier;
                    true
                }
                _ => false,
            }
        });
        if !carried {
            let mut left = power;
            for step in [9, 6, 3] {
                let count = left / step;
                left %= step;
                if count != 0
                    && let Some(metres) = prefixed("m", step * count.signum())
                {
                    if let Some((_, exponent)) = factors.first_mut() {
                        *exponent -= count.abs();
                    }
                    factors.push((metres, count.abs()));
                }
            }
        }
        factors.extend([("h", hours), ("min", minutes), ("\u{00B0}F", fahrenheit)].map(|(name, exponent)| (name.to_owned(), exponent)));
        factors
    }

    /// How many of `to` one of this unit is worth, offsets aside: what a literal holds once it is in `to` (spec 3.4).
    pub fn ratio_to(&self, to: &Unit) -> f64 {
        self.scale_value() / to.scale_value()
    }

    /// The scale as a number. The powers of ten are set apart first, since multiplying primes one at
    /// a time would round: `GV/V` cubed must be `1e27`, not `9.999999999999999e26`. They then join what
    /// is left through its decimal text, which is correctly rounded, on every target. `scale_in_bounds`
    /// keeps each side of the fraction under 1e300, and the exponents small.
    fn scale_value(&self) -> f64 {
        let [two, three, five] = self.scale;
        let ten = match (two > 0 && five > 0, two < 0 && five < 0) {
            (true, _) => two.min(five),
            (_, true) => two.max(five),
            _ => 0,
        };
        let (mut numerator, mut denominator) = (1.0_f64, 1.0_f64);
        for (exponent, prime) in [two - ten, three, five - ten].iter().zip(PRIMES) {
            for _ in 0..exponent.unsigned_abs() {
                if *exponent > 0 {
                    numerator *= prime;
                } else {
                    denominator *= prime;
                }
            }
        }
        let rest = numerator / denominator;
        let text = format!("{rest:e}");
        let Some((mantissa, power)) = text.split_once('e') else {
            return rest;
        };
        format!("{mantissa}e{}", power.parse::<i32>().unwrap_or(0) + ten).parse().unwrap_or(rest)
    }
}

impl Unit {
    /// The text written after the digits of a number of this unit, by a report, a field of `string.format` and the panel
    /// (commands.md 5, spec 5.4): its name, or its expanded form; none for a dimensionless number.
    pub fn text(&self) -> Option<String> {
        (*self != Unit::ONE).then(|| self.to_string())
    }
}

impl fmt::Display for Unit {
    /// The name of the unit when the table has one (`V`, `mV`), otherwise the expanded form (`m/s^2`, `km/h`). Both read back
    /// with [`parse_unit`], unless a power that the text writes is itself out of bounds, as only a unit near them needs.
    /// A dimensionless number with no scale is empty.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.name() {
            return f.write_str(&name);
        }
        let factors = self.factors();
        let mut written = false;
        for (name, exponent) in factors.iter().filter(|(_, exponent)| *exponent > 0) {
            if written {
                f.write_str("*")?;
            }
            f.write_str(name)?;
            if *exponent != 1 {
                write!(f, "^{exponent}")?;
            }
            written = true;
        }
        for (name, exponent) in factors.iter().filter(|(_, exponent)| *exponent < 0) {
            if !written {
                f.write_str("1")?;
                written = true;
            }
            write!(f, "/{name}")?;
            if *exponent != -1 {
                write!(f, "^{}", -exponent)?;
            }
        }
        // `°F` alone is the scale with its offset; a difference in it is `°F*1` (spec 3.3).
        if self.same_dimension(&Unit::KELVIN) && factors.iter().all(|(name, exponent)| (*exponent != 0) == (name == "\u{00B0}F")) {
            f.write_str("*1")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitError {
    Syntax,
    /// A name that the table of units does not have.
    Unknown(String),
    /// An exponent beyond ±127, written or computed, or a scale too large for a number.
    OutOfBounds,
    TooDeep,
}

impl UnitError {
    pub fn code(&self) -> Code {
        match self {
            UnitError::Syntax => Code::Lc1001,
            UnitError::Unknown(_) => Code::Lc2008,
            UnitError::OutOfBounds => Code::Lc1006,
            UnitError::TooDeep => Code::Lc0007,
        }
    }
}

/// Reads a compound unit (spec 14.3, `unit_expr`), as `check` does for a `UnitExpr` and for the
/// fields of a `string.format` template.
pub fn parse_unit(text: &str, max_nesting: u32) -> Result<Unit, UnitError> {
    let text = normalize(text);
    let mut parser = UnitParser { chars: text.chars().peekable(), max_nesting: max_nesting.min(MAX_NESTING) };
    let unit = parser.expression(0)?;
    parser.skip_spaces();
    if parser.chars.peek().is_some() {
        return Err(UnitError::Syntax);
    }
    Ok(unit)
}

/// A unit typed into a control that spells two units or more, the case of its symbol aside (ide.md 3): `pa`, pascals or
/// picoamperes. Its text says them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmbiguousUnit {
    /// The name as typed.
    pub typed: String,
    /// The units it may mean, each in its one spelling, in the order of the table.
    pub units: Vec<String>,
}

impl fmt::Display for AmbiguousUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let units: Vec<String> = self.units.iter().map(|unit| format!("`{unit}`")).collect();
        write!(f, "`{}` may be {}: type the unit as it is written", self.typed, units.join(" or "))
    }
}

/// A number and its unit as a user types them into a control (ide.md 3), in the text the language reads (`6 V`, `500 mV`):
/// the space between them may be left out (`6V`), and the case of a unit's symbol does not matter, its prefix being kept
/// as typed (`500 mv` is `500 mV`, `2 MV` megavolts). A name the table has wins (`6 S` siemens, `6 s` seconds); another one
/// is read as the one unit it spells, the case of its symbol aside, and two or more are [`AmbiguousUnit`]. `None` for a text
/// that is not a number followed by a unit whose names all read so: the caller sends it as typed, for the run to judge. The
/// language, `--set` and `--args` read units as written ([`parse_unit`]).
pub fn typed_quantity(text: &str) -> Option<Result<String, AmbiguousUnit>> {
    let text = normalize(text.trim());
    let (number, unit) = text.split_at_checked(number_end(&text)?)?;
    let unit = unit.trim_start();
    if unit.is_empty() {
        return None;
    }
    let mut read = String::with_capacity(unit.len());
    let mut chars = unit.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !(c.is_alphabetic() || c == '\u{00B0}') {
            read.push(c);
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some((next, c)) = chars.next_if(|(_, c)| is_name_char(*c)) {
            end = next + c.len_utf8();
        }
        let name = unit.get(at..end)?;
        match lenient_names(name).as_slice() {
            [] => return None,
            [one] => read.push_str(one),
            several => return Some(Err(AmbiguousUnit { typed: name.to_owned(), units: several.to_vec() })),
        }
    }
    parse_unit(&read, MAX_NESTING).ok()?;
    Some(Ok(format!("{number} {read}")))
}

/// Where the number at the start of `text` ends, a number as the language writes one before a unit (spec 14: `[ "-" ]`, then
/// an `INT` or a `FLOAT`, `1_000.5`, `2.5e-3`); `None` for a text that does not start so (`5.`, `.5`, `+5`), which goes as
/// typed.
fn number_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    // `INT`: a digit, then digits and `_`.
    let int = |from: usize| match bytes.get(from) {
        Some(b) if b.is_ascii_digit() => from + bytes.iter().skip(from).take_while(|b| b.is_ascii_digit() || **b == b'_').count(),
        _ => from,
    };
    let start = usize::from(bytes.first() == Some(&b'-'));
    let mut end = int(start);
    if end == start {
        return None;
    }
    if bytes.get(end) == Some(&b'.') {
        let fraction = int(end + 1);
        if fraction == end + 1 {
            return None;
        }
        end = fraction;
    }
    // An exponent only when an `INT` follows it: `6e` is 6 and the unit `e`.
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let from = end + 1 + usize::from(bytes.get(end + 1) == Some(&b'-'));
        let exponent = int(from);
        if exponent > from {
            end = exponent;
        }
    }
    Some(end)
}

/// The units a name typed may mean: itself when the table has it; otherwise each name of the table that it spells, the case
/// of the symbol aside, with no prefix or with a prefix written as typed.
fn lenient_names(name: &str) -> Vec<String> {
    if Unit::from_name(name).is_some() {
        return vec![name.to_owned()];
    }
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let mut found: Vec<String> = Vec::new();
    let mut add = |spelling: String| {
        if !found.contains(&spelling) {
            found.push(spelling);
        }
    };
    for named in NAMED_UNITS {
        if same(named.name, name) {
            add(named.name.to_owned());
        }
    }
    let mut chars = name.chars();
    if let Some(first) = chars.next().filter(|first| PREFIXES.iter().any(|(prefix, _)| prefix == first)) {
        let symbol = chars.as_str();
        for named in NAMED_UNITS.iter().filter(|named| named.takes_a_prefix && !symbol.is_empty()) {
            if same(named.name, symbol) {
                add(format!("{first}{}", named.name));
            }
        }
    }
    found
}

struct UnitParser<'a> {
    chars: Peekable<Chars<'a>>,
    max_nesting: u32,
}

impl UnitParser<'_> {
    fn skip_spaces(&mut self) {
        while self.chars.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
    }

    /// `*`, `·` and `/` have equal precedence and apply from left to right.
    fn expression(&mut self, depth: u32) -> Result<Unit, UnitError> {
        let mut unit = self.term(depth)?;
        loop {
            self.skip_spaces();
            let divide = match self.chars.peek() {
                Some('*' | '\u{00B7}') => false,
                Some('/') => true,
                _ => return Ok(unit),
            };
            self.chars.next();
            let term = self.term(depth)?;
            unit = if divide { unit.div(&term) } else { unit.mul(&term) }.ok_or(UnitError::OutOfBounds)?;
        }
    }

    fn term(&mut self, depth: u32) -> Result<Unit, UnitError> {
        self.skip_spaces();
        if self.chars.next_if_eq(&'(').is_some() {
            if depth >= self.max_nesting {
                return Err(UnitError::TooDeep);
            }
            let unit = self.expression(depth + 1)?;
            self.skip_spaces();
            return if self.chars.next_if_eq(&')').is_some() { Ok(unit) } else { Err(UnitError::Syntax) };
        }
        let unit = self.atom()?;
        self.skip_spaces();
        if self.chars.next_if_eq(&'^').is_none() {
            return Ok(unit);
        }
        unit.pow(self.exponent()?).ok_or(UnitError::OutOfBounds)
    }

    fn atom(&mut self) -> Result<Unit, UnitError> {
        if self.chars.next_if_eq(&'1').is_some() {
            return if self.chars.peek().is_some_and(|c| is_name_char(*c)) { Err(UnitError::Syntax) } else { Ok(Unit::ONE) };
        }
        // `UNIT_NAME` and `IDENT` start with a letter or `°` (spec 14.1).
        if !self.chars.peek().is_some_and(|c| c.is_alphabetic() || *c == '\u{00B0}') {
            return Err(UnitError::Syntax);
        }
        let mut name = String::new();
        while let Some(c) = self.chars.next_if(|c| is_name_char(*c)) {
            name.push(c);
        }
        Unit::from_name(&name).ok_or(UnitError::Unknown(name))
    }

    fn exponent(&mut self) -> Result<i32, UnitError> {
        self.skip_spaces();
        let negative = self.chars.next_if_eq(&'-').is_some();
        self.skip_spaces();
        if !self.chars.peek().is_some_and(char::is_ascii_digit) {
            return Err(UnitError::Syntax);
        }
        // Saturating: `m^99999999…` stays out of bounds, however long it is written.
        let mut value = 0_i32;
        while let Some(c) = self.chars.next_if(|c| c.is_ascii_digit() || *c == '_') {
            if let Some(digit) = c.to_digit(10) {
                value = value.saturating_mul(10).saturating_add(digit as i32);
            }
        }
        if value > i32::from(i8::MAX) {
            return Err(UnitError::OutOfBounds);
        }
        Ok(if negative { -value } else { value })
    }
}

/// Whether a name exists is for the table to say, so this only finds where a name ends: at an
/// operator, a bracket or a space.
fn is_name_char(c: char) -> bool {
    !c.is_whitespace() && c != '\u{00B7}' && (c == '_' || !c.is_ascii_punctuation())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Unit {
        parse_unit(text, 256).unwrap()
    }

    fn shown(text: &str) -> String {
        parsed(text).to_string()
    }

    /// The names of spec 3.3, copied from its text: 25 names, of which 20 take the 7 prefixes (`kg`, `min`, `h`, `°C` and
    /// `°F` take none), less `kg`, which `g` would give again; each reads as a unit.
    #[test]
    fn the_unit_names_are_those_of_the_table_and_their_prefixed_forms() {
        const SPEC: &str = "m kg s A K mol cd g Hz N Pa J W C V F \u{03A9} S Wb T H min h \u{00B0}C \u{00B0}F";
        let mut plain = unit_names(false);
        plain.sort();
        let mut spec: Vec<&str> = SPEC.split(' ').collect();
        spec.sort_unstable();
        assert_eq!(plain, spec);
        let all = unit_names(true);
        assert_eq!(all.len(), 25 + 20 * 7 - 1);
        assert_eq!(all.iter().filter(|name| *name == "kg").count(), 1);
        assert!(all.iter().all(|name| parse_unit(name, 256).is_ok()), "{all:?}");
        let volts = all.iter().position(|name| name == "V").unwrap();
        assert_eq!(all[volts..volts + 8].join(" "), "V pV nV \u{00B5}V mV kV MV GV");
        assert!(!all.contains(&"kkg".to_owned()) && !all.contains(&"m\u{00B0}C".to_owned()));
    }

    /// Worked out by hand from the scales of spec 3.3: a numerator and a denominator in lowest terms, each an integer.
    #[test]
    fn a_ratio_of_scales_is_two_integers() {
        assert_eq!(parsed("mV").scale_ratio(&parsed("V")), (1.0, 1000.0));
        assert_eq!(parsed("kV").scale_ratio(&parsed("mV")), (1_000_000.0, 1.0));
        // 1 h is 3600 s and 1 min is 60 s: 60.
        assert_eq!(parsed("h").scale_ratio(&parsed("min")), (60.0, 1.0));
        // °F is 5/9 of a kelvin.
        assert_eq!(parsed("°F").scale_ratio(&parsed("K")), (5.0, 9.0));
        assert_eq!(parsed("V").scale_ratio(&parsed("V")), (1.0, 1.0));
        // GV/mV is 10^12, cubed 10^36, which `u64` cannot hold: its nearest `f64` is that of its decimal text.
        assert_eq!(parsed("GV^3").scale_ratio(&parsed("mV^3")), ("1e36".parse::<f64>().unwrap(), 1.0));
        assert_eq!((parsed("°C").offset(), parsed("°F").offset(), parsed("K").offset()), (Some(273.15), Some(459.67), None));
    }

    /// Worked out by hand: `GV` to `mV` is 10^12, so `GV^25` to `mV^25` is 10^300, the last power within bounds, and `^26` is
    /// 10^312. `°F` to `K` is 5/9 whatever the power, below the bounds; `GV^33` alone is 10^297.
    #[test]
    fn a_ratio_of_scales_beyond_bounds_does_not_convert() {
        assert!(parsed("GV^25").scales_to(&parsed("mV^25")));
        assert!(parsed("mV^25").scales_to(&parsed("GV^25")));
        assert!(!parsed("GV^26").scales_to(&parsed("mV^26")));
        assert!(!parsed("mV^26").scales_to(&parsed("GV^26")));
        assert!(!parsed("GV^33").scales_to(&parsed("mV^33")));
        assert!(parsed("GV^33").scales_to(&parsed("V^33")));
        assert!(parsed("°F").scales_to(&parsed("K")));
        assert!(parsed("V").scales_to(&parsed("V")));
        assert_eq!(parsed("GV^25").scale_ratio(&parsed("mV^25")), ("1e300".parse::<f64>().unwrap(), 1.0));
    }

    #[test]
    fn dimensional_analysis_of_the_spec() {
        assert_eq!(parsed("V/A"), parsed("\u{03A9}"));
        assert_eq!(parsed("\u{03A9}").mul(&parsed("A")), Some(parsed("V")));
        assert_eq!(parsed("V").mul(&parsed("A")), Some(parsed("W")));
        assert_eq!(parsed("V").div(&parsed("A")), Some(parsed("\u{03A9}")));
        assert_eq!(parsed("V").pow(2).unwrap().sqrt(), Some(parsed("V")));
    }

    #[test]
    fn the_operators_have_equal_precedence() {
        assert_eq!(parsed("kg/m*s"), parsed("kg/m").mul(&parsed("s")).unwrap());
        assert_eq!(parsed("kg/(m*s)"), parsed("kg").div(&parsed("m*s")).unwrap());
        assert_ne!(parsed("kg/m*s"), parsed("kg/(m*s)"));
        assert_eq!(parsed("kg\u{00B7}m"), parsed("kg*m"));
    }

    #[test]
    fn a_caret_applies_to_the_unit_just_before_it() {
        assert_eq!(parsed("m/s^2"), parsed("m").div(&parsed("s").pow(2).unwrap()).unwrap());
        assert_eq!(parsed("s^-1"), parsed("Hz"));
        assert_eq!(parsed("1/s"), parsed("Hz"));
        assert_eq!(parsed("m^0"), Unit::ONE);
    }

    #[test]
    fn spellings_are_one_unit() {
        assert_eq!(parsed("\u{2126}"), parsed("\u{03A9}"));
        assert_eq!(parsed("\u{03BC}V"), parsed("\u{00B5}V"));
        assert_eq!(parsed("k\u{2126}").to_string(), "k\u{03A9}");
    }

    #[test]
    fn prefixes_scale_and_keep_the_dimension() {
        assert!(parsed("mV").same_dimension(&parsed("V")));
        assert!(!parsed("V").same_dimension(&parsed("A")));
        assert_ne!(parsed("mV"), parsed("V"));
        assert_eq!(parsed("kV").mul(&parsed("mV")), parsed("V").pow(2));
        assert_eq!(parsed("kg"), parsed("g").mul(&parsed("kV/V")).unwrap());
        assert_eq!(parsed("Mg"), parsed("kg").mul(&parsed("kV/V")).unwrap());
    }

    #[test]
    fn minutes_and_hours_are_exact() {
        assert_eq!(parsed("h"), parsed("min*min/s"));
        assert_eq!(parsed("min").div(&parsed("s")).unwrap().scale_value(), 60.0);
        assert_eq!(parsed("h").div(&parsed("s")).unwrap().scale_value(), 3600.0);
    }

    #[test]
    fn equality_does_not_depend_on_the_order_of_operations() {
        assert_eq!(parsed("V/\u{00B0}F/\u{00B0}F*\u{00B0}F*\u{00B0}F"), parsed("V"));
        assert_eq!(parsed("\u{00B0}F^-2"), parsed("1/\u{00B0}F/\u{00B0}F"));
        let units = ["min", "h", "\u{00B0}F", "mV", "kV", "\u{00B5}A", "g"];
        for a in units {
            for b in units {
                let (a, b) = (parsed(a), parsed(b));
                assert_eq!(a.mul(&b), b.mul(&a));
                assert_eq!(a.mul(&b).unwrap().div(&b).unwrap().div(&a), Some(Unit::ONE));
                assert_eq!(a.div(&b).unwrap().mul(&b).unwrap().div(&a), Some(Unit::ONE));
                assert_eq!(a.mul(&b).unwrap().pow(2).unwrap().sqrt(), a.mul(&b));
            }
        }
    }

    #[test]
    fn names_of_the_table_win_over_a_prefix() {
        assert_eq!(shown("min"), "min");
        assert_eq!(shown("mol"), "mol");
        assert_eq!(shown("pF"), "pF");
        assert_eq!(parsed("pF").mul(&parsed("MV/V")), Some(parsed("\u{00B5}F")));
        for refused in ["kkg", "kmin", "kh", "k\u{00B0}C", "fF", "THz", "v", "Volt", "m2", "U"] {
            assert_eq!(parse_unit(refused, 256), Err(UnitError::Unknown(refused.to_owned())));
        }
    }

    #[test]
    fn a_result_takes_its_name_from_the_table() {
        assert_eq!(parsed("\u{03A9}").mul(&parsed("A")).unwrap().to_string(), "V");
        assert_eq!(parsed("V").mul(&parsed("A")).unwrap().to_string(), "W");
        assert_eq!(parsed("mV").mul(&parsed("A")).unwrap().to_string(), "mW");
        assert_eq!(shown("N*m"), "J");
        assert_eq!(shown("1/s"), "Hz");
        assert_eq!(shown("1/ms"), "kHz");
    }

    #[test]
    fn otherwise_the_expanded_form() {
        assert_eq!(shown("m/s"), "m/s");
        assert_eq!(shown("m/s^2"), "m/s^2");
        assert_eq!(shown("kg/m"), "kg/m");
        assert_eq!(shown("1/m"), "1/m");
        assert_eq!(shown("1/(m*s^2)"), "1/m/s^2");
        assert_eq!(shown("V*V"), "m^4*kg^2/s^6/A^2");
        assert_eq!(shown("V/V"), "");
    }

    /// Worked out by hand from the table of spec 3.3: V is m^2*kg/s^3/A, J is m^2*kg/s^2, W is m^2*kg/s^3, and a kg is 10^3 g.
    #[test]
    fn a_scale_with_no_name_goes_on_a_prefix_or_on_a_time() {
        for (written, text) in [
            ("km/h", "km/h"),
            ("mm^2", "mm^2"),
            ("km^2", "km^2"),
            ("1/mm^2", "1/mm^2"),
            ("mV/s", "m^2*g/s^4/A"),
            ("mA*h", "mA*h"),
            ("kW*h", "m^2*Mg*h/s^3"),
            ("V/min", "m^2*kg/s^3/A/min"),
            ("V/\u{00B0}F", "m^2*kg/s^3/A/\u{00B0}F"),
            ("\u{00B0}F*1", "\u{00B0}F*1"),
            // No base unit takes the whole power of ten: metres of their own do.
            ("km*m", "m*km"),
            ("J/g/K", "m*km/s^2/K"),
            ("mV/V", "mm/m"),
            ("GV/mV", "Gm*km/m^2"),
            ("nV/GV", "nm^2/m^2"),
            ("mg", "mg"),
        ] {
            assert_eq!(shown(written), text, "{written}");
        }
    }

    #[test]
    fn a_scale_in_powers_of_ten_does_not_round() {
        for (prefix, power) in [("G", 9), ("M", 6), ("k", 3), ("m", -3), ("\u{00B5}", -6), ("n", -9), ("p", -12)] {
            let base = parsed(&format!("{prefix}V/V"));
            let mut exponent = 1;
            while let Some(scale) = base.pow(exponent) {
                let total = power * exponent;
                assert_eq!(scale.scale_value(), format!("1e{total}").parse::<f64>().unwrap(), "{prefix} ^ {exponent}");
                exponent += 1;
            }
            assert!(exponent > 20);
        }
    }

    #[test]
    fn every_name_reads_back() {
        for named in NAMED_UNITS {
            assert_eq!(parsed(named.name), named.unit, "{}", named.name);
            assert_eq!(shown(named.name), named.name);
            if named.takes_a_prefix {
                for (prefix, _) in PREFIXES {
                    let name = format!("{prefix}{}", named.name);
                    assert_eq!(parsed(&parsed(&name).to_string()), parsed(&name), "{name}");
                }
            }
        }
    }

    #[test]
    fn the_expanded_form_reads_back() {
        for text in ["m/s", "V*V", "1/m", "m^-3", "kg*m^2/s^3/A^2/K", "mol/cd"] {
            assert_eq!(parsed(&shown(text)), parsed(text), "{text}");
        }
    }

    /// Every product and every quotient of a name, prefixed or not, and a name without a prefix, then those with a third: more
    /// than 30,000 units, most of them with a scale that no name gives.
    #[test]
    fn a_unit_reads_back_from_its_text() {
        let units = |prefixed: bool| -> Vec<Unit> { unit_names(prefixed).iter().map(|name| parsed(name)).collect() };
        let thirds = ["s", "min", "h", "\u{00B0}F", "mV"].map(parsed);
        for a in &units(true) {
            for b in &units(false) {
                for unit in [a.mul(b).unwrap(), a.div(b).unwrap()] {
                    for unit in [unit, unit.mul(&thirds[0]).unwrap(), unit.div(&thirds[1]).unwrap(), unit.div(&thirds[2]).unwrap()] {
                        // A number without a unit writes none.
                        if unit != Unit::ONE {
                            assert_eq!(parse_unit(&unit.to_string(), 256), Ok(unit), "{unit}");
                        }
                    }
                }
            }
        }
        for third in thirds {
            for exponent in [-5, -2, 2, 5] {
                let unit = parsed("km/h").mul(&third.pow(exponent).unwrap()).unwrap();
                assert_eq!(parse_unit(&unit.to_string(), 256), Ok(unit), "{unit}");
            }
        }
    }

    #[test]
    fn temperatures_are_scales_with_an_offset() {
        assert!(parsed("\u{00B0}C").same_dimension(&parsed("K")));
        assert_ne!(parsed("\u{00B0}C"), parsed("K"));
        assert_eq!(shown("\u{00B0}C"), "\u{00B0}C");
        assert_eq!(shown("\u{00B0}F"), "\u{00B0}F");
        assert_eq!(parsed("(\u{00B0}C)"), parsed("\u{00B0}C"));
    }

    #[test]
    fn any_operator_makes_a_temperature_a_difference() {
        assert_eq!(shown("V/\u{00B0}C"), "m^2*kg/s^3/A/K");
        assert_eq!(parsed("\u{00B0}C^1"), parsed("K"));
        assert_eq!(parsed("\u{00B0}C*1"), parsed("K"));
        assert_eq!(parsed("\u{00B0}F*1"), parsed("K").mul(&parsed("\u{00B0}F/K")).unwrap());
    }

    #[test]
    fn sqrt_refuses_an_odd_exponent_or_an_inexact_scale() {
        assert_eq!(parsed("V").sqrt(), None);
        assert_eq!(parsed("mV*mV").sqrt(), Some(parsed("mV")));
        assert_eq!(parsed("km*km").sqrt(), Some(parsed("km")));
        assert_eq!(parsed("kV*V").sqrt(), None);
        assert_eq!(parsed("mV/V").sqrt(), None);
    }

    #[test]
    fn a_chain_of_mul_fails_instead_of_overflowing() {
        let mut square = parsed("m");
        let mut steps = 0;
        while let Some(next) = square.mul(&square) {
            square = next;
            steps += 1;
            assert!(steps < 16);
        }
        assert_eq!(steps, 6, "m^64 is the last power of two under 127");
        assert_eq!(parsed("m^127").mul(&parsed("m")), None);
        assert_eq!(parsed("1/m^127").div(&parsed("m")), None, "-128 fits an i8, not the bound of ±127");
        assert_eq!(parsed("m^-127").pow(1), Some(parsed("1/m^127")));
        assert_eq!(parsed("m^127").pow(-1), Some(parsed("1/m^127")));
    }

    #[test]
    fn a_scale_out_of_bounds_fails() {
        for huge in ["GV/V", "nV/V", "h/s", "\u{00B0}F/K"] {
            assert_eq!(parsed(huge).pow(i32::MAX), None, "{huge}");
            assert_eq!(parsed(huge).pow(i32::MIN), None, "{huge}");
            assert_eq!(parsed(huge).pow(100_000), None, "{huge}");
        }
        assert_eq!(parse_unit("GV^40", 256), Err(UnitError::OutOfBounds));
        assert_eq!(parse_unit("nV^40", 256), Err(UnitError::OutOfBounds));
        let mut scale = parsed("GV/V");
        let mut steps = 0;
        while let Some(next) = scale.mul(&parsed("GV/V")) {
            scale = next;
            steps += 1;
        }
        assert_eq!(steps, 32, "1e297 is the last power of 1e9 under 1e300");
        assert!(scale.scale_value().is_finite());
        assert_eq!(parsed(&scale.to_string()), scale);
    }

    #[test]
    fn bad_input_gives_its_code() {
        assert_eq!(parse_unit("m^99999999", 256).map_err(|error| error.code()), Err(Code::Lc1006));
        assert_eq!(parse_unit(&format!("m^{}", "9".repeat(100_000)), 256).map_err(|error| error.code()), Err(Code::Lc1006));
        assert_eq!(parse_unit("m^128", 256).map_err(|error| error.code()), Err(Code::Lc1006));
        assert_eq!(parse_unit("m^-128", 256).map_err(|error| error.code()), Err(Code::Lc1006));
        assert_eq!(parse_unit("V^100", 256).map_err(|error| error.code()), Err(Code::Lc1006));
        assert_eq!(parse_unit("nope", 256).map_err(|error| error.code()), Err(Code::Lc2008));
        for bad in ["", "*", "V*", "V/", "(V", "V)", "()", "V^", "V^x", "V^-", "12", "1V", "V A", "2", "V*2", "2V", "V\u{A0}*\u{A0}A", "\u{0301}"] {
            assert_eq!(parse_unit(bad, 256), Err(UnitError::Syntax), "{bad}");
        }
    }

    #[test]
    fn spaces_between_tokens_are_allowed() {
        assert_eq!(parsed(" V / A "), parsed("\u{03A9}"));
        assert_eq!(parsed("m\t^ - 2"), parsed("1/m^2"));
    }

    #[test]
    fn nesting_is_limited_before_the_stack_is() {
        let nested = |depth: usize| format!("{}V{}", "(".repeat(depth), ")".repeat(depth));
        assert_eq!(parse_unit(&nested(3), 3), Ok(parsed("V")));
        assert_eq!(parse_unit(&nested(4), 3), Err(UnitError::TooDeep));
        assert_eq!(parse_unit(&nested(100_000), u32::MAX), Err(UnitError::TooDeep));
        assert_eq!(UnitError::TooDeep.code(), Code::Lc0007);
    }

    /// Worked out by hand from the table of spec 3.3 and the rule of ide.md 3: the space may go; a name the table has wins; the
    /// case of the symbol does not matter, the prefix is kept as typed; two units spelled alike are refused, and named.
    #[test]
    fn a_quantity_typed_into_a_control_is_read_leniently() {
        let read = |text: &str| typed_quantity(text).map(|read| read.map_err(|ambiguous| ambiguous.units));
        assert_eq!(read("6 V"), Some(Ok("6 V".to_owned())));
        assert_eq!(read("6V"), Some(Ok("6 V".to_owned())));
        assert_eq!(read("500mV"), Some(Ok("500 mV".to_owned())));
        assert_eq!(read(" -2.5e-3V "), Some(Ok("-2.5e-3 V".to_owned())));
        assert_eq!(read("6v"), Some(Ok("6 V".to_owned())));
        assert_eq!(read("500 mv"), Some(Ok("500 mV".to_owned())));
        assert_eq!(read("6 HZ"), Some(Ok("6 Hz".to_owned())));
        assert_eq!(read("3 m/S^2"), Some(Ok("3 m/S^2".to_owned())), "`S` is siemens, a name of the table: it stays");
        assert_eq!(read("3 v/s"), Some(Ok("3 V/s".to_owned())));
        // The exact spelling wins: siemens and seconds; millisiemens and milliseconds; megavolts.
        assert_eq!(read("6 S"), Some(Ok("6 S".to_owned())));
        assert_eq!(read("6 s"), Some(Ok("6 s".to_owned())));
        assert_eq!(read("6 mS"), Some(Ok("6 mS".to_owned())));
        assert_eq!(read("6 ms"), Some(Ok("6 ms".to_owned())));
        assert_eq!(read("2 MV"), Some(Ok("2 MV".to_owned())));
        // The prefix is kept as typed, so its case changes the meaning: `mv` milli, `Mv` mega.
        assert_eq!(read("2 Mv"), Some(Ok("2 MV".to_owned())));
        assert_eq!(read("2 mhz"), Some(Ok("2 mHz".to_owned())));
        // `K` is no prefix: `KV` is no unit, and goes as typed.
        assert_eq!(read("2 KV"), None);
        // `pa` is pascals with no prefix, or picoamperes; `PA` only pascals, `P` being no prefix.
        assert_eq!(read("2 pa"), Some(Err(vec!["Pa".to_owned(), "pA".to_owned()])));
        assert_eq!(read("2 PA"), Some(Ok("2 Pa".to_owned())));
        assert_eq!(
            typed_quantity("2 pa").and_then(Result::err).map(|ambiguous| ambiguous.to_string()),
            Some("`pa` may be `Pa` or `pA`: type the unit as it is written".to_owned())
        );
        // No unit, no number, or a name that is no unit: as typed.
        assert_eq!(read("6"), None);
        assert_eq!(read("V"), None);
        assert_eq!(read("inf V"), None);
        assert_eq!(read("6 volts"), None);
        assert_eq!(read("6e"), None);
        // The number as the language writes it (spec 14): `1_000` and `-2.5e-3` read; `5.`, `.5` and `+5` do not, nor `1e+3`,
        // whose `e` starts no exponent, and go as typed.
        assert_eq!(read("1_000mV"), Some(Ok("1_000 mV".to_owned())));
        assert_eq!(read("5.V"), None);
        assert_eq!(read("5. V"), None);
        assert_eq!(read(".5V"), None);
        assert_eq!(read("+5V"), None);
        assert_eq!(read("1e+3V"), None);
    }
}
