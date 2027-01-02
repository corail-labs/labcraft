# Language and format specification — v0

This specification is a draft: nothing is frozen.

This document describes both the language and the file format: the text syntax *is* the format
(D-08). Keywords are in English, since the public repository will be too (D-21). Open questions are
gathered at the end and numbered Q-1, Q-2…

Scope of v0: the language (types, functions, nodes, errors, loops, `match` and `handle`, queues and
notifiers, events, the panel; section 9 lists what is implemented and what is still to come) and the place
reserved for what follows (timed loops, PLC mode).

## 1. Model

- A **project** contains **libraries**. A library is a folder with a `labcraft.toml` manifest (name,
  version, dependencies: the basis of the package, D-25), read whole (4.2); see `libs/visa`.
- A library contains **functions** and **types**, **one per file** (D-07).
- A **function** = a signature (inputs, outputs) + a **diagram**. A **panel** can be attached to it
  (D-06).
- A diagram is a graph: **nodes** connected by **wires**. In the text, a wire is a **named value**,
  defined once and usable several times.
- **The language knows nothing about instruments or tests.** As in LabVIEW, where an instrument
  driver is a library of VIs on top of VISA, instruments, VISA, SCPI, simulation and the PASS/FAIL
  verdict are **libraries**. The language provides only what is needed to write them: opaque types,
  references, errors, units.

## 2. Files

| Element | Choice |
|---|---|
| Extension | `.lcf` for a function, `.lct` for a type (Q-1) |
| Name | The file bears the name of what it declares, exactly: `fn scale` in `scale.lcf`, `type Verdict` in `Verdict.lct` (R-22) |
| Encoding | UTF-8, LF line endings; the file ends with a single line feed. On reading, CR LF and a byte order mark at the start are accepted, and `fmt` removes them. A CR not followed by a line feed and the other control characters (Unicode category Cc), tab and line feed apart, are refused. A bidirectional control character in a string or a comment gives a warning: the text does not read as it runs |
| Header | `labcraft 1`: format version, on the first line (14.2); older versions are migrated, a newer version is refused with a clear message |
| Section order | header, `use`, documentation comment, `fn` (or `extern` then `fn`, 4.1), `panel` (optional), `layout` (optional), `terminals` (optional), `outline` (optional), `icon` (optional); a `.lct` file has the header, `use`, documentation comment and `type`, nothing else (R-19) |

Skeleton of a function file:

```text
labcraft 1

use scpi
use visa

/// Documentation of the function (read by the IDE, the CLI and agents).
fn name(inputs) -> (outputs) {
    diagram
}

panel { … } // optional: attached panel (section 10)

layout { … } // optional: layout on screen (section 11)

terminals { … } // optional: terminals of the compact block (section 11.2)

outline { … } // optional: outline of the compact block (section 11.4)

icon 32 { … } // optional: icon of the compact view (section 11.1)
```

## 3. Types

### 3.1 Base types

| Type | Notes |
|---|---|
| `bool` | |
| `i8` `i16` `i32` `i64`, `u8` `u16` `u32` `u64` | |
| `f32` `f64` | `f64` by default for decimal literals |
| `c64` `c128` | complex |
| `string` | UTF-8 |
| `bytes` | binary data (instrument responses, frames) |
| `timestamp`, `duration` | absolute timestamp; duration: a distinct type, implicitly converted to and from `f64[s]` (Q-2). A `duration` is a whole number of nanoseconds, as the clock of a run is: from an `f64[s]`, the value is multiplied by 10^9 as an `f64`, then rounded to the nearest integer, ties to even (as `libs/visa/simulation.md` does for its times), and a value that is not finite or does not fit is a fault (8.2). To a number, its nanoseconds are taken as an `f64` and divided by 10^9, then converted as a wire is (3.3) |
| `error` | see section 7 |

### 3.2 Composite types

```text
[f64]                 // 1-dimensional array
[f64; 2]              // 2-dimensional array
struct { voltage: f64[V], ok: bool }           // struct (LabVIEW's cluster)
enum { Pass, Fail }                            // enumeration
enum { Value(f64[V]), Overload }               // tagged union
waveform<f64[V]>      // t0, dt, samples
queue<T>, notifier<T> // channels between loops (8.3)
ref<T>                // explicit reference (D-04), never implicit, M2 (Q-19)
map<K, V>, set<T>     // dictionary and set, M2 (Q-28)
```

`[f64; 2]` is a 2-dimensional array: the number after `;` counts dimensions, not elements (unlike
Rust). The size of an array is a property of the value, not of its type. An `[f64; 2]` is rectangular: its
rows have the same length, and an `[f64; 3]` has one length at each of its levels. An `[[f64]]` is an array of `[f64]`, whose rows are free. They are two types, and
neither converts to the other on a wire: `array.from_rows` and `array.to_rows` do it (appendix A). Only a constant
becomes an `[f64; 2]` where one is expected, and its rows have one length, or it is rejected. An array that holds a
wire keeps the type of its wires (3.4), so `[row, row]` needs `array.from_rows`, whose `err` says when rows differ.

A `waveform<T>` has three fields, `t0: timestamp`, `dt: duration` and `samples: [T]`, which read like those of
a struct (`w.samples`). It is built like one, with all three: `waveform { t0: t, dt: 1 ms, samples: s }`. `T`
comes from `samples`; a literal there, such as `[]`, takes it from what the waveform goes to, and if nothing says
it, it is an error. `T` is a number with any unit, not a `duration`: `waveform<string>` and `samples` of
`[[f64]]` are rejected. As for any array (3.4), nothing converts between `waveform<f64[V]>` and
`waveform<f64[mV]>`. With `type Trace = waveform<f64[V]>`, `Trace { … }` builds that type, so its `samples` are
judged against `[f64[V]]`.

A named type is defined in its own `.lct` file (`type Verdict = enum { Pass, Fail }`). A type cannot
contain itself, directly or through other types: any mention counts, in an array or a function type too.
A type cannot bear a name that the language gives to a type: the base types (3.1), `waveform`, `queue` and
`notifier`; `ref`, `event`, `map` and `set`, kept for M2 (6.4); and `opaque`.

**A queue and a notifier** are handles that the language gives, made by a node (`queue.new`,
`notifier.new`, appendix A.5) and passed on wires, never found by a name (8.3). `T` is the type of what they carry,
any type of a value, unit included: a `queue<f64[A]>` takes no `f64[mA]` without its conversion on the wire (3.3), as an
array does not (3.4). Copies of a handle designate the same queue or notifier, as two copies of a session designate one
connection; what goes through them is a value, copied by meaning (D-11). Neither has fields, variants or text
(5.4), and neither is a resource of 8.1: they are made to be shared.

**An alias is another name.** With `type Volts = f64[V]`, `type Readings = [f64[V]]` or `type A = Verdict`,
the two names are one type everywhere, and conversions (3.3, 3.4) apply through the name: an `f64[mV]` is
accepted where a `Volts` is expected. An alias of an enumeration names its variants: `A.Pass` is
`Verdict.Pass`. Only a declared `struct` or `enum` makes a new type, known by its library and its name:
`type Verdict = enum { Pass, Fail }` and `type Grade = enum { Pass, Fail }` are two types, and a declared
struct is not a struct written in place with the same fields. A number that must not mix with other
numbers is a `struct` with one field.

**Opaque types**: a library can declare a type whose content is hidden, handled only by its
functions: `type connection = opaque`. This is the case for the connection `net.connection` and the port
`serial.port` ([io.md](io.md)): each designates an open connection, not the device. Having
neither fields nor variants, its name never appears among operands, so a value can bear it (R-1):
`fn close(connection: connection, …)` in `libs/net`. A type that shows what it holds is not opaque: the
session `visa.Session` (the equivalent of LabVIEW's *VISA resource name*) is an enumeration of the connections of its
transports (A.3), so that `visa`, written in LabCraft, chooses the transport of a session with a `match`; its values
bear another name than its type (`session: Session`).

**Alias of another library's type.** A driver library can declare its type as an alias of another
library's type: `type Bank = visa.Session` in the `relays` library. `relays.Bank` and
`visa.Session` are then two names of the same type, and a resource (8.1) if the type is one: a
`relays.Bank` is accepted wherever a
`visa.Session` is expected, and the reverse. This is how the functions of a generic library apply
to a driver's session (`scpi.query_f64(bench.relays, …)`, section 13), while the driver's own
signatures still say what the session designates. An alias of an opaque type is opaque, so a value can bear its name
(R-1: `type link = net.connection`, and `link: link`); an alias of an enumeration is not.

### 3.3 Physical units (D-05)

- A number can carry a unit: `f64[V]`, `f64[mA]`, `f64[V/s]`. Without a unit it is dimensionless:
  this is the default.
- The named units of v0 are the base units `m` `kg` `s` `A` `K` `mol` `cd`, then `g`, the derived
  units `Hz` `N` `Pa` `J` `W` `C` `V` `F` `Ω` `S` `Wb` `T` `H`, the times `min` `h`, and the scales
  `°C` `°F`. The prefixes are `p` `n` `µ` `m` `k` `M` `G`, on every name but `kg`, `min`, `h`, `°C`
  and `°F`. `V/A` and `Ω` are the same unit.
- **Same dimension, different units**: implicit conversion, shown on the wire (`mV` to `V`, notation 4.2). It
  is lossless in dimension; the scale factor is applied in floating point, by one operation where it can, so
  that every implementation gives the same bits. A value is held in the unit of its type. It goes to a unit
  whose scale is *n* times larger by one division by *n* (`9 mV` to `V` is 9 ÷ 1000, so 0.009), and to one *n*
  times smaller by one multiplication by *n*, *n* an integer; otherwise it is multiplied by the numerator of
  the ratio of the two scales, then divided by its denominator. Each integer is taken as the nearest `f64`, which
  is exact up to 2^53 and for every power of ten up to 10^22. The scale of a unit has a numerator and a denominator of
  at most 10^300 (`LC1006` when it is written so, `LC3016` when an operation makes it so), and so has the ratio of a conversion,
  or it is rejected (`LC3016`): `f64[GV^26]` to `f64[mV^26]` is 10^312, which no `f64` holds. These operations are in `f64`: an `f32`, or each part of a
  `c64`, is widened to `f64`, which is exact, and the result is rounded to the nearest `f32` once, ties to even. A temperature with an offset (`°C`, `°F`) first loses
  the offset of its unit, then changes scale as above, then gets the offset of the target, each in one operation. The result of an
  operation takes the unit of its first operand: `core.add(1 V, 200 mV)` is `1.2 V`, `core.add(200 mV, 1 V)`
  is `1200 mV`.
- **Different dimensions**: error at edit time (`core.add(voltage, current)` is rejected).
- **Temperatures**: `°C` and `°F` are scales with an offset. A value in `°C` is an absolute
  temperature; the difference of two temperatures is in `K`. In a compound unit a temperature counts
  as a difference, with no offset: `V/°C`, and even `°C^1`. Q-3.
- Literals: `230 V`, `10 ms`, `4.7 kΩ`.
- **Compound units**: `*` (or `·`), `/` and `^`. `^` applies to the unit just before it: `m/s^2`
  is m/(s²). `*`, `·` and `/` have equal precedence and apply from left to right: `kg/m*s` is
  (kg/m)·s. Use parentheses for anything else: `kg/(m*s)`.
- `core.unitless(x, [V])` removes the unit by expressing `x` in the requested unit
  (`core.unitless(230 mV, [V])` is 0.23), `core.with_unit(x, [V])` adds one: both are explicit, like any
  conversion that can hide an error. The unit of `core.unitless` is mandatory and must have the
  dimension of `x`: if the upstream type changes from `V` to `mV`, the resulting number does not
  change silently.

**Mechanism (dimensional analysis).** A unit = a vector of exponents over the 7 base dimensions
(m, kg, s, A, K, mol, cd) + an exact scale factor, so that two units are equal whatever the order of
the operations that made them. Ω = kg·m²·s⁻³·A⁻², A = A¹.

| Operation | Rule | Example |
|---|---|---|
| `core.mul` | adds the exponents | Ω × A = V; V × A = W |
| `core.div` | subtracts the exponents | V / A = Ω |
| `core.add`, `core.sub`, comparisons | identical exponents required | V + A rejected |
| `core.sqrt` | divides the exponents by 2, rejected if impossible, or if the scale is not an exact square (`kV·V`) | √(V²) = V |
| `core.pow` | constant integer exponent | V² |

Everything is computed at compile time; at run time units no longer exist (zero cost), only scale
conversions add an operation (above). A physical error is detected at edit time:
an output `power: f64[W]` bound to `core.mul(r, i)` is rejected, because R × I gives V.

**Limits in v0:**

- **Name of the result**: a table of named units (V, W, Ω, Hz…); otherwise, the expanded form: the base units, with
  the scale on a prefix, `min`, `h` or `°F` (`km/h`, `m^2*g/s^4/A` for `mV/s`, `mm/m` for `mV/V`), so that it reads back.
  Identical dimensions with different meanings (N·m and J, Hz and 1/s) are equivalent.
  The inputs and the outputs of a function show their units as their type writes them, as the formatter writes that
  text (`mV/V`): in the report of a run and its trace, on the panel, in a message on an argument, in the diagram, and
  in a diagnostic on that input or output. A unit inside the type counts too, and a declared type shows the text of
  its declaration. The text follows the name that is shown, not where the value came from: the result of an operation,
  a carry and any other name in a body keep the name of the unit, and so do `string.format`, a type variable, a unit
  too long to show and a few diagnostics, such as `LC3018` and `LC5013`. Two spellings of a unit stay one type, and
  each text reads back to the same unit.
- **Logarithmic scales** (dB, dBm, dBV): outside the type system; explicit conversion nodes
  (`to_dbm`, `from_dbv`).
- **Primitives**: built-in unit rules. **Generic user functions over units**: a type variable
  already covers a function that works in V as well as in A (`T: Number`, 3.5); a variable that
  stands for a unit alone, to relate the units of several inputs and outputs, is to be specified
  (Q-12).

### 3.4 Numeric conversions (D-05)

- **Implicit widening**, shown on the wire (notation 4.2), only where nothing can be lost, and this
  list is closed: a signed integer to a larger signed one; an unsigned integer to a larger unsigned
  one or to a strictly larger signed one (`u16` to `i32`); integers of up to 32 bits to `f64`; `f32`
  to `f64`; `c64` to `c128`.
- **Explicit narrowing** by a node: `core.to_i32(x)`, `core.round_to_i32(x)`, `core.to_f32(x)`.
- Anything else is explicit: `i64` and `u64` to `f64`, which can lose precision without changing size
  (Q-4), a signed integer to an unsigned one, an integer to `f32`, a real number to a complex one.
- **Two number types that meet** in one operation (`core.add(n, 0.5)`) give the smallest type that both
  widen to: `i32` and `f64` give `f64`, and so do `i32` and `f32`. Without one (`i64` and `f64`), the
  second is rejected.
- **A change of scale on an integer is rejected**, since it would lose what it cannot hold: `i32[mV]` to
  `i32[V]`. To a floating-point type it is accepted: `i32[mV]` to `f64[V]`.
- **`core.div`, `core.sqrt`, `core.pow` and `array.ramp` on integers give an `f64`**: `core.div(3, 2)` is `1.5`, and x/0
  is `inf` or `nan`. `core.add`, `core.sub` and `core.mul` stay integers. An `i64` or a `u64`, which does
  not widen to `f64`, is rejected there. The integer division is `core.quotient`, with its `core.remainder`, which stay
  integers (appendix A.1).
- **A conversion applies to a number on a wire**, never inside an array or a struct: `[f32]` to `[f64]` is
  rejected. In an array literal, the first element that decides gives the type of the others, as for
  branches (R-7): `[1 V, 200 mV]` is an `[f64[V]]`.
- **An array that holds a wire has the type of its wires**, at any depth, wherever it goes: two `f64[V]` wires
  for an `[f64[mV]]` are rejected, and so is an `i32` wire in `[n]` for an `[f64]`, on the wire that leaves the array.
  So a type never reaches a wire from where its array goes, and an array of wires never becomes an `[f64; 2]` (3.2).
  An array of constants alone takes the type expected.
- **Literals**: a literal takes the number type expected where it goes: an input, an output, a carry, a field, a
  value of a variant, a default value, an element of an array, a value of an arm (R-7), a `collect` whose loop gives
  its array to an output or a carry, a `last` whose loop gives its value to one (6.2). A named constant (5.1) does the same at each terminal it reaches, and an
  error is on that terminal: an array constant that does not fit is refused there as the array it is on its own line.
  On its own line nothing is expected, so `k = []`, `k = 3000000000` and `k = core.abs` are refused there, which
  differs from the same constant written on a terminal. Judging constants again has a budget proportional to their
  size, far beyond any real program; past it, a constant has the type of its own line. So `gain: f32 = 0.5`,
  `v: f32[V] = 1.5 V`, `n: i32[mV] = 5 mV` and `z: c128 = 1.5` are accepted. A decimal does not become an integer:
  `n: i32 = 1.5` and `5.0 mV` for an `i32[mV]` are rejected. A literal keeps its unit and then converts as a wire
  does: `1 V` for an `f32[mV]` is `1000 mV`, and `1 V` for an `i32[mV]` is rejected. Where nothing is expected, an
  integer is an `i32`, a decimal an `f64`, and a literal with a unit an `f64` with that unit (`0 V` is `f64[V]`). Two
  wires that meet expect nothing of each other: `core.add(x_f32, 0.5)` is an `f64`. A type argument or an array that
  fixes a variable (3.5) does: `array.push(floats, 0.5)` with an `[f32]` takes it. A literal
  without a unit has no dimension, whatever its context: `core.ge(voltage, 0)` is rejected, and
  `core.ge(voltage, 0 V)` says what it means. A unit with no dimension but a scale asks the same: `5` for an
  `f64[mV/V]` would read 5000 mV/V, so it is rejected, decimals included, and `5 mV/V` says what it means. A
  wire without a unit still converts, since its type is written where it is declared. Between two operands that do not share a type variable, an
  integer literal takes the number type of the other: `core.div(x_f32, 2)` is an `f32`. An integer literal
  keeps its value in its type or is rejected: `300` for an `i8`, `16777217` for an `f32`,
  `9007199254740993` for an `f64` or with a unit. A decimal rounds to the nearest: `9007199254740993.0` is
  accepted. A literal too large for its type is an error, by its value in the unit it goes to: `1e39` for an `f32` or
  a `c64`, `1e36 V` for an `f32[mV]`, while `1e39 mV` for an `f32[V]` is accepted. One too small to tell from zero reads
  as zero (`1e-999`, or `1e-50` for an `f32`). A literal in the unit it goes to is read once in its type; in another
  unit it is read as an `f64`, converted as a wire is (3.3), then rounded to its type once: `1e39 mV` for an `f32[V]`
  is the `f32` nearest to 1e36.
- **Hexadecimal and binary integers** (14.1): `0xFF00` and `0b1010_0001` are integer literals like any other,
  as a value or in a pattern (`0x30..=0x39`), typed by the rules above: `0xFF` for an `i8` is rejected, as `255` is,
  since a literal keeps its value, not its bits. Elsewhere (the header, the dimensions of an array, a `code` of
  `handle`, an exponent of a unit, the numbers of the sections of section 11) numbers stay decimal. They keep their
  spelling in the canonical form (5.2), so a mask reads as its datasheet writes it: `low = core.and(word, 0x00FF)`.
### 3.5 Generics

```text
fn mean<T: Number>(values: [T]) -> (result: T)
```

Generics replace what LabVIEW does with hand-written polymorphic VIs. A type variable binds the
whole type, unit included: for `mean` of a `[f64[V]]`, `T` is `f64[V]`, so the result is an
`f64[V]`.

- **The v0 bound is `Number`**: integers, floats and complex numbers, with any unit. A `duration`
  counts as an `f64[s]`: `core.add` of two durations is an `f64[s]`. A variable without a bound stands
  for any type (`core.select`, appendix A).
- **Two bounds for the bitwise primitives**: `Integer`, the integer types without a unit (`i8` to `u64`), and
  `Bits`, `bool` or an `Integer`. They serve the primitives of appendix A.1 (`core.and`, `core.shl`, `core.quotient`…):
  a function written by the user takes them with the generics of M2. Two integer types that meet in one of them give the
  smallest type that both widen to, as for `Number` (3.4): `core.and` of a `u8` and an `i32` is an `i32`; a `bool` and an
  integer do not meet, and `i32[mV]` is not an `Integer`.
- **Complex numbers have no order**: `core.lt`, `core.le`, `core.gt`, `core.ge`, `core.min`, `core.max`,
  `array.sort` and `array.ramp` reject them.
- **A type argument or an array fixes the variable**, and an input is then judged against it like any
  other: `array.push(ints, x_f64)` with an `[i32]` is rejected, since an `f64` only narrows to an `i32`.
- **A node of constants takes its type from what its line binds**: with no wire to give a variable its type, an
  output or a carry that has a type gives it, as for a constant (3.4). `x, e = array.repeat(0, 100)` with an output
  `x: [f64]` is an `[f64]`, and `y = core.select(c, 0.5, 1.5)` with an output `y: f32` an `f32`. What does not fit
  changes nothing, and the wire that leaves the node says so. A name with no type gives nothing: in
  `r, e = array.repeat(0, 100)`, `r` is an `[i32]`, whatever it goes to. Neither does an output whose type is computed
  (`core.mul`, `core.div`). In a variable of `Number`, a constant keeps its unit when that unit or the one expected is a
  scale with an offset, since adding in another scale gives another value: `core.add(20 °C, 10 °C)` for an `f64[K]` adds in
  °C, then converts, `core.add(20 K, 10 K)` for an `f64[°C]` adds in K, and so does `array.sum` on an array of them.
- **A wire comes before a constant**, whatever their order: `array.concat([1 mV], volts)` and
  `array.concat(volts, [1 mV])` are both arrays of `f64[V]`. Between an array and a value, the array decides, even a
  constant one (`array.push([1 mV], v)` is an `[f64[mV]]`).
- A variable that stands for a unit alone (`f64[U]`) is open question Q-12, which also covers how
  to tell such a variable from a type variable.

## 4. Functions

```text
/// Reads a voltage and tells whether it is within the limits.
fn check_voltage(
    resource: string = "SIM::DMM0", // optional input: default value
    low: f64[V] = 220 V,
    high: f64[V] = 240 V,
    err: error = none,
) -> (verdict: Verdict, voltage: f64[V], err: error) {
    …
}
```

- An input without a default value is **required** (`bench` of `station`, section 13): a call that does not wire it is
  rejected.
- **The default value of a parameter is a constant**, written without reading the diagram or calling
  anything (R-21): a literal, a variant with its values, a struct construction, the name of a function.
- Outputs are named. An output left unwired by the caller is allowed; an unwired `err` output
  gives a warning (7.5).
- Call: `name(arguments)`, positional then named (`check_voltage(r, high: 250 V)`).
- A parameter can be **variadic** (`parts: string...`): see 5.4.
- **A `///` before a parameter or an output describes it.** Several lines make one text. The description is for the
  reader, a person or an agent: it changes neither the type of the function nor what a call may do. It stands on lines
  of its own before what it describes, with nothing between them but `//` comments, which are no part of it. After other
  text on its line (`low: f64, /// …`), or with nothing after it to describe, it is a syntax error (`LC1001`).
- **Scope.** Functions and types of the same library are named without qualification (`settle`,
  `Verdict`), so they cannot share a name. Anything from another library, types included, needs
  `use lib` in the file and the qualified name: after `use visa`, `visa.open` and `visa.Session`,
  and for a variant `lib.Type.Variant`. The libraries of section 9 are no exception: after `use core`,
  `core.add`, `core.ge`, `core.select`. So a library can define its own `add`, and a new function in
  `core` breaks no program. The base types (3.1) and the bound `Number` (3.5) belong to the language and need no `use`. `use a.b`
  imports `b`, a sub-library of `a` (a library nested in the folder of `a`); its contents are named
  `a.b.name`.
- **The name of a library** is its path from the root of the project, the folder given to the tool:
  `use relays` in `examples/station.lcf` is `examples/relays`. A library can use another of the
  project and the libraries shipped with LabCraft, but not in a cycle, and nothing can use the root,
  which has no name: a type shared with a sub-library is declared in that sub-library
  (`results_log.StepResult`, section 13). A library shipped with LabCraft sees only the others that
  are shipped: a folder `visa` in a project does not change what `scpi` runs.
- **Function references** (Q-14): a named function, of a library or of the primitives, can be passed as
  an argument, with a signature type checked at edit time, for example
  `measure: fn(visa.Session, err: error) -> (f64[V], visa.Session, error)`. The callee runs it
  with `core.call(measure, …)`. The name of an argument says how `core.call` wires it and is not part of the
  type: `fn(x: f64[V])` and `fn(f64[V])` are the same type, and so is a function with its own names
  for its parameters. No anonymous functions or closures in v0. This is the typed equivalent
  of LabVIEW's *Call By Reference*, and what makes it possible to write `settle` or `retry` once
  for all measurements.
- **A reference matches a function type exactly**: the same inputs and outputs, in number and in type, with
  no conversion, since no node would hold it. A default value does not shorten a signature, and a
  variadic parameter counts as an array (`parts: string...` is `fn([string])`). A generic primitive takes
  its variables from the type expected (`core.abs` for `fn(f64[V]) -> (f64[V])`), and it is rejected where no
  function type is expected, `core.call(core.abs, x)` included. Beside a wire it takes the type of that wire, in any
  order: `core.select(c, core.lt, f)`. Its result follows the rules of its node:
  `core.mul` for `fn(f64[V], f64[A]) -> (f64[W])`, `core.sub` for `fn(f64[°C], f64[°C]) -> (f64[K])`. `core.pow`
  needs a number without a unit, since the unit of its result depends on a constant exponent. A parameter of kind
  unit, category or element has no function type, and neither have `core.call` and `string.format`, which take
  more than their parameters. `core.call` wires every input of the type, in order or by
  the names that the type gives, since a function type has no default values.
- **A call has a terminal for each parameter and each output** of what it calls, wired or not: an input for each
  parameter, wired or left to its default, one for each value given to a variadic parameter, one for each field of a
  `string.format` template and each argument of `core.call`, and an output for each output, a call written alone
  included. The calls of a function may have at most 1,000,000 terminals in all: 10,000 calls
  `f()` of a function of 99 parameters with a default and one output are the limit. Beyond it, `LC4008`, on the call
  with the most terminals among those counted when the limit is passed.

A function whose inputs and outputs are described:

```text
labcraft 1

use core
use scpi
use visa

/// Reads the DC voltage of a multimeter.
fn read_voltage(
    /// The name of the multimeter.
    resource: string,
    err: error = none,
) -> (
    /// The voltage between its terminals.
    voltage: f64[V],
    err: error,
) {
    dmm, e1 = visa.open(resource, err: err)
    dmm2, raw, e2 = scpi.query_f64(dmm, "MEAS:VOLT:DC?", err: e1)
    err = visa.close(dmm2, err: e2)
    voltage = core.with_unit(raw, [V])
}
```

A function with every kind of default value:

```text
labcraft 1

use core

fn sweep(
    mode: Mode = Mode.Fast,
    start: Reading = Reading.Value(0 V),
    limits: Limits = Limits { low: 220 V, high: 240 V },
    compare: fn(f64, f64) -> (bool) = core.lt,
    steps: [i32] = [1, 2, 5],
) -> () {}
```

### 4.1 External functions

A function can be declared without a body and implemented outside LabCraft (D-14). The syntax is
fixed from v0 so that libraries can plan for it. The `rust` interface runs: it is how the
libraries shipped with LabCraft implement their native functions (`visa`, roadmap, `libs/`). The
other interfaces run from M8; until then, an external function is read and checked as a
signature, and calling it returns an `error` of category `extern.unavailable` on its `err`
output.

```text
labcraft 1

/// Amplitude spectrum, computed by numpy.
extern python(module: "analysis", function: "spectrum")
fn spectrum(samples: [f64[V]], rate: f64[Hz]) -> (magnitude: [f64[V]], err: error)
```

| Interface | Arguments | Execution |
|---|---|---|
| `c` | `library`, `symbol` | C ABI, dynamic loading; in-process, or isolated in a separate process |
| `dotnet` | `assembly`, `type`, `method` | Hosted CLR (D-14) |
| `python` | `module`, `function` | The user's Python interpreter, in a separate process: LabCraft does not embed Python |
| `rust` | `crate`, `function` | A Rust crate linked into the application: the native functions of the libraries shipped with LabCraft and of the examples (`results_log`, A.4). How a project adds its own crate is for M8. For example `extern rust(crate: "labcraft-net", function: "close")` before `fn close(…)` in `libs/net` |

- **The declaration is the contract.** Types are converted and checked at the boundary, at run
  time. Units cannot be: the declaration asserts them, like `core.with_unit`. `check` reads an
  external function as a signature and does not compare it with its native body; a native
  function that does not exist, or that does not fit its declaration, is found at run time,
  when a call of it runs.
- **An `err` output is required** (R-13): missing library, exception, timeout. One exception: an `extern rust` function with no
  output at all, which cannot fail and has no `err` to give (`console.write_line`, [io.md](io.md) 5).
- An external function does not exist in the browser (D-22): error at edit time for the web
  target, except a `rust` function whose crate is built for WebAssembly (the simulator of `visa`).

### 4.2 The manifest of a library

`check` reads what follows ([cli.md](cli.md) 3), and the commands of a library write it ([commands.md](commands.md) 6.7). The
pages of the window that do are planned for release 0.10.0 ([acceptance-0.10.0.md](acceptance-0.10.0.md)).

A folder with a manifest alone is a library too, with nothing in it yet.

`labcraft.toml`, at the head of the folder of the library, is TOML. Every key is optional.

```toml
name = "meas"
version = "1.2.0"
description = "Voltage readings and limits for our benches"
license = "MIT"
private = ["to_volts"]

[dependencies]
dsp = { path = "../../shared/dsp" }

[mask]
band = "MEAS"
color = "#2F6F62"
```

| Key | What it says |
|---|---|
| `name` | The name of the library, which is that of its folder. That of a root, or of a library added from another folder, may differ from the name of the folder on the disk |
| `version` | Three numbers, `1.2.0`, for people: it is shown and reported, never compared |
| `description` | One sentence, shown on the page of the library and before it is added |
| `private` | The functions and the types that only the library uses (4.4) |
| `dependencies` | The libraries of other folders (4.3) |
| `categories` | The categories of errors of the library (7.1) |
| `always`, `atomic`, `resources` | 7.2 and 8.1 |
| `[mask]` | The look of its blocks (11.3) |
| `copied_from` | Where a copy comes from, `{ path = "../../bench_a/meas", version = "1.2.0" }`, written by the command that copies (4.3). The path is relative to the folder of the copy, as every path of a manifest; without a relative path (another drive), `path` is left out, and so is a `version` that the original does not give. Nothing reads it but the page of the library |

`license`, `authors`, `repository`, `labcraft` (the least version of LabCraft), `[build]` and `[tool.NAME]` are
reserved: they are read without a warning and change nothing. Any other key is a warning (`LC0110`), so that a typing
mistake is seen and a manifest written for a newer LabCraft still reads.

A manifest that says nothing of a function or a type changes nothing of it: one without `private` has everything
public.

- **A library knows its own name.** The `name` of its manifest is a name for its folder in all its files, those of its
  sub-libraries included, wherever the folder is: in `meas`, whose sub-folder `raw` is a library, the files write
  `use meas.raw`, whether `meas` is opened alone, is a folder of a project, or is added from another folder. Of
  several folders above a file whose manifests give the same name, the nearest is meant. The search stops at the
  folder given to the tool, or at the one that `dependencies` names: a sub-library opened or added without the library
  that holds it cannot use that library. This name comes before the folders of the project.
- **The root** has a name only when its manifest gives one: it is then a library opened alone, its sub-libraries are
  named from it (`meas.raw`, and `use raw` is `LC2004`, whose fix writes `meas.raw`), and a sub-library can use it. A
  root without a `name` is a project: nothing can use it, and a type shared with a sub-library is declared in that
  sub-library (`results_log.StepResult`, section 13). In a root that has one, a sub-folder `visa` is `meas.visa`, and
  `use visa` still takes the shipped library, or one of a `--lib-path`, with a warning (`LC2029`); so for `bytes`,
  `queue` and `notifier`.

### 4.3 A library of another folder

A project uses a library that is not one of its folders by naming it in the table `dependencies` of its manifest:
`meas = { path = "../bench_a/meas" }`. The files then write `use meas` and `meas.read_volts`, as for a folder of the
project.

- **What the table holds.** Only libraries of another folder. Those shipped with LabCraft and the folders of the
  project need no entry.
- **The path** is relative to the folder of the manifest that holds it, with `/` on every system. An absolute path, a
  drive, a `\` or a network name (`//server`) is an error (`LC0108`): the project would open on one computer alone.
- **The name** is the key. When the manifest of the library gives a `name`, it must be the same one.
- **A library that is not there** (no folder at its path, or one that holds no library, or that has another name) is
  an error (`LC0109`), once, on its line of the manifest: the files that use it say nothing more, and only a run that
  reaches one of them is refused.
- **It is read only there.** The commands of the project write nothing in it; it is edited where it lives, and a
  change made there reaches every project that uses it.
- **A library that uses others.** The manifest of a library can have its own `dependencies`. A `use` looks in the
  table of the library of the file, then in that of each library that holds it, then in that of the root of the
  project, entry by entry: a table above adds names, it hides none. So a project can give a library what it lacks. A
  project does not see the libraries that its libraries add: it names those it uses itself.
- **One name, one library.** A name of `dependencies` that is also that of a folder of the project, or that two
  manifests give to two different folders, is an error (`LC2026`); two manifests can name one folder. An entry that
  has the name of a library shipped with LabCraft takes its place in the project, as a folder does (section 4), with a
  warning (`LC0112`): the command that adds a library refuses such a name, but a library shipped later must not stop a
  project that already has one of that name. An entry named `core`, `string`, `array`, `errors`, `time` or `ui`, which
  nothing replaces (4), is never used, with a warning (`LC0110`).
- **A copy** of the library, made into the project, is a folder of the project like any other: it can be edited, and
  no longer follows the original.
- **Other sources.** An entry with `git` or `version` and no `path` is reserved for the package manager (D-25): this
  version refuses it (`LC0108`) and says that it needs a newer LabCraft. It is never ignored.

### 4.4 Private functions and types

`private = ["to_volts"]` in the manifest names functions and types of the library that only the files directly in its
folder can name. Its sub-libraries are other libraries, and cannot; each has its own list, in its own manifest.

- From anywhere else, a call, a reference (`measure: meas.to_volts`), a type written or a value of it constructed is
  an error (`LC2027`), in the same project too.
- A value of a private type can still go along a wire outside, when a public function gives it; only its name cannot
  be written. A private type in the signature of a public function, or in a public type, is a warning (`LC2028`) in
  the library.
- A name of the list that the library does not have is a warning (`LC0111`).
- **Private is not secret**: the file is there, its diagram can be read, and a run and its trace show it. What it
  promises is that changing it breaks no one else.
- A run can start at a private function.

## 5. Diagram

### 5.1 Statements

A binding creates a node and names its outputs:

```text
dmm, e1 = visa.open(resource)
```

- **The targets list every output of the node, in signature order**; `_` leaves one unwired
  (`_, e2 = …`).
- **One value = one wire.** It is defined once (no reassignment) and can feed several inputs: the
  wire splits. Semantics are by value; copies are made only when necessary (D-11).
- **No nesting in v0**: `core.add(core.mul(a, b), c)` is rejected; each node is a line with named outputs.
  This is longer but unambiguous, easy to reread, and every node has a name (Q-5).
- Constants are written directly as arguments (`visa.query(dmm, "MEAS:VOLT:DC?")`).
- **A path can be an argument**: a field access (`step.voltage` reads a field of a struct), a
  variant (`State.Init`), an error category (`io.timeout`). For example
  `relays.apply(bench.relays, step.route)`. A path is not a nesting of calls.
- **Naming a value**: `name = operand` gives an existing value a new name (`next v = x`, `err = e3`). It creates
  no node.
- **Naming a constant**: `limit = 240 V` makes a *named constant*, for a value that feeds several terminals or that
  the user wants to place. In the diagram it is a small node without a body: its name, its value and one output
  terminal, called `value` (visual notation, 3.1; its name only when it says more than the input it feeds,
  2.7). It stays a constant: each terminal it reaches gives it a type, as
  for a constant written on that terminal (3.4), so `limit` can go to an `f32[V]` and to an `f64[mV]`. A name given to
  a named constant is the same constant. An array that holds only constants is a constant; an array that holds a wire
  (`k = [s, s]`) is not: it is a node that receives its wires, which the user places too, and it has the type of its
  wires (3.4). A constant on one terminal is simply written there, without a name. Binding an output or a carry to a
  constant makes no node (R-4). A name for an enum value (`k = Verdict.Pass`) is placed the same way, and has one type
  wherever it goes.
- **Struct construction**: `r = StepResult { name: n, value: v, passed: p }`, a node. Every field is given, once.
  A field is an input of the node: a wire converts to it (3.3, 3.4), and a literal takes its type.
- **Variant construction**: `r = Reading.Value(v)`, a node, not a nested call. A variant with
  several values takes one argument per value. Its values have no default: `Reading.Value` and `Reading.Value()`
  are rejected for a variant that holds some. `Reading.Overload` and `Reading.Overload()` are the same.
- **Label**: a node can be given a label (`#close:`), useful when its outputs carry nothing of
  interest: `#close: e9 = visa.close(dmm, err: e8)`. A label is unique in its function (R-17);
  `after:` (5.3) and the `layout` section (11) designate the node by it.
- **Call statement**: a call whose outputs are all unused is written alone, with an optional
  label: `#beep: sound.beep()`. It binds no output; it is meant for a function without outputs
  (R-16). If the function has an `err` output, the warning of 7.5 applies: write
  `#close: e9 = visa.close(…)` and wire `e9`.
- **A hole**: `?` stands for a value that is missing, wherever an operand goes. Examples are the selector of a
  `match` (`match ? { … }`), an `until`, a `yield`, the duration of a `timeout` arm of `events` (`timeout ? =>`, 6.5),
  the initial value of a carry, a value of a variant or an element
  of an array (`Reading.Range(?, high)`, `[a, ?, c]`), a field of a construction, a value of a variadic parameter.
  It is how a program being drawn keeps a place that nothing feeds yet. The editor leaves out an input of a call
  when that moves no other argument, and writes a hole everywhere else: where the text cannot leave the place out,
  and before a positional argument, which would otherwise move (`g(?, 1, 2)` for `fn g(a: f64, v: f64...)`)
  ([commands.md](commands.md), 9.1).
  - **Type:** a hole has the type that its place asks for, as a constant written there would (3.4). Where nothing
    gives it one (`x = ?`, `x` not being an output of the function), it has none, and what reads it is judged once
    it is filled. A hole never gives a type to anything else: `[?, 1 V]` takes its type from `1 V`, and the arms of
    a `match` from those that yield a value (R-7).
  - **Errors:** each hole is an error (`LC2101`, as an input not wired), so a function that holds one does not
    check and does not run.
  - **Where it means nothing:** a hole belongs in a body. Elsewhere it is `LC2101` too, and the rule of the place
    may add its own error: a default value (`= ?`, `= [?]`) is also `LC3017`, and `after: ?` is also `LC2105`; in an
    argument of an element of the panel or of `extern`, it is `LC2101`.
  - **Not in a pattern:** a pattern is the condition of an arm, which the user writes, not a place that a wire
    fills, and no command writes a pattern without its text (`structure.surround` and `structure.add_arm`,
    [commands.md](commands.md), 6.7 and 9.6). So the grammar has no hole there (14.4): `?` in a pattern does not read
    (`LC1001`).
  - **Canonical form:** `fmt` keeps a hole as it is.
  - **Drawing:** a pill with `?` in it, outlined dashed in the colour of an error, where a constant would sit
    (`diagram-editing.md`, 2.5).

### 5.2 The order of lines has no meaning

This is the central rule of dataflow. A node runs when its inputs are available, wherever it is
written. Two lines with no dependency between them can run in parallel.

- A reference to a value that does not exist, or a cycle (a value can only be fed back through a
  carry, 6.2), is an error at edit time. Lines that wait for one another by the names they read, as the
  canonical form counts them (below), are a cycle too, even when one of these names is that of a unit,
  a category or a panel element: such a body has no order.

**Canonical form.** It is how the IDE and `labcraft-cli fmt` write a file: the order of the lines,
then the layout of the text. It guarantees the text → graph → text round trip, byte for byte (D-08).
The order applies to each body on its own: the function body, each arm, each loop body.

- **The inputs of a line** are the names it reads, including those read in its sub-bodies and in
  `after:`, that another line of the same body defines. A label (`#close`) counts as a name. This
  is read from the syntax alone: every operand reads its name or the first segment of its path
  (`step` in `step.low`), `[x]` reads `x` whether it turns out to be a unit or an array, the source of an arm of
  `events` reads its name whether it turns out to be an element or a notifier (6.5), and a name
  that a sub-body binds itself (a carry, a pattern, one of its lines) is not read from outside.
- **The name of a line** is its first output that is neither `_` nor `next x`, or else its label.
  A call statement without a label has the empty name.
- **Algorithm**: repeatedly emit, among the lines whose inputs are all emitted, the one that comes
  first in this order:
  1. ordinary lines, by name in code point order. A node that produces a function output is an
     ordinary line (`voltage = core.with_unit(raw, [V])` in section 12);
  2. `next` lines (whose first output that is not `_` is `next x`), by carry name;
  3. `collect` and `last` lines, in their written order (it is the order of the outputs, R-6);
  4. the `until` line;
  5. in the function body only, the lines that only bind a function output to a value
     (`err = e3`), in signature order.

  Ties keep the written order. The `yield` of an arm is last, by grammar. A body that cannot be
  ordered (a cycle, a value or a label defined twice) keeps its written order. `fmt` reads no other file
  ([cli.md](cli.md)): a name that the file does not define creates no dependency, and `check`
  reports it if it resolves nowhere.
- **Comments** move with their statement: a comment is attached to the statement that follows it,
  or to the one that ends on its line. A comment with no statement after it in its body stays at
  the end of the body, at the level of the body. A comment outside a declaration belongs to the
  section that follows it, or to the last section at the end of the file. There is none between
  two `use` lines: a comment before or between them goes above all of them, in its written order. A
  comment before the parameters of a declaration (after `fn`, in its generics, in the arguments of
  `extern`) goes on the line before the declaration. An end-of-line comment after an opening `{` (of a function, an arm, a `match`, a
  `handle`, a loop) stays attached to that line, except in the next case. A comment in an arm whose
  body is only a `yield`, even one after its `{`, goes on the line before the arm. A comment inside a
  statement written over several lines goes on the line before the statement, in its written order. Inside a split signature, struct, enum or list of loop clauses
  (below), and inside a `panel`, `layout`, `terminals`, `outline` or `icon` section, a comment is attached to the item that
  follows it, or to the one that ends on its line; with no item after it, it stays last, at the
  level of the items. A description (`///`, section 4) is a comment of the parameter or the output that
  follows it, never of the one before it, nor last. A comment inside an item, between its first and its
  last token, goes on the line before that item.
- **No comment is lost.** A line or a section that `fmt` would remove (a repeated `use`, a layout
  entry that names no node, an empty section) stays if a comment is attached to it, or inside it.

**Layout of the text.** The canonical form also fixes how each line is written, so that a program
has one text:

- **Sections**: header, `use` lines, documentation comment and declaration, `panel`, `layout`,
  `terminals`, `outline`, `icon`, separated by exactly one blank line. An `extern` line and its `fn` line form one
  declaration, with no blank line between them (4.1). The `use` lines are sorted in code point
  order, one per line, each library once. No blank line inside a body or a section.
- **Indentation**: 4 spaces per level, no tab, no space at the end of a line.
- **Spaces**:
  - one after a comma, a `;` and the `:` of a parameter, a field, a named argument or a label, none
    before them (`[f64; 2]`, `after: e2`);
  - one on each side of `=`, `=>` and `->`, and one before an opening `{`;
  - one inside braces written on one line (a struct, an enum, a struct construction:
    `struct { name: string }`); none inside parentheses, square brackets and angle brackets; empty
    ones are written `()`, `[]`, `{}`; no trailing comma in a form written on one line;
  - none between the name of a function, a type, a variant, a category, a library, a panel kind, the
    wildcard `_` or the `fn` of a function type and the `(`, `[` or `<` that follows it
    (`core.add(a, b)`, `f64[V]`, `mean<T: Number>(values: [T])`, `io.timeout(err)`, `_(err)`,
    `numeric(format: ".3")`, `fn(visa.Session)`), or the source of an arm of `events` (`voltage(x)`, 6.5); one after
    any other keyword (`timeout 1 s`), a number, or a
    word of the `layout`, `terminals`, `outline` and `icon` sections (`yield (a, b)`, `code -1073807339 (err)`,
    `at (40, 80)`, `rect (2, 4)`, `path (0, 0)`); one on each side of the `+` and `-` of an `outline` coordinate
    (`w - 8`, `x + 2`), none after the minus of a negative number (`(0, -2)`);
  - none around `..`, `..=`, `.`, after `#`, before `...` (`0..5`, `visa.*`, `#close`,
    `parts: string...`), after a unary minus (`-1`), nor inside a unit (`m/s^2`, `kg/(m*s)`);
  - one between a number and its unit (`2 s`, `9.81 m/s^2`).
- **No alignment**: `=>`, `=` and comments are never aligned with the neighboring lines
  (`true => yield …`), so that adding a line never changes the others.
- **Braces of a body** (function, arm, `match`, `handle`, `loop`, `for`, `events`): `{` ends its line and `}`
  stands alone on its line, at the level of the statement; an empty body is `{}`. An arm whose
  body is only a `yield` is written on one line, `pattern => yield …`; any other arm has a body in
  braces. A `match`, a `handle` or an `events` is never written on one line, and its arms keep their written order.
- **Line width: 100 characters**, counted in Unicode code points, indentation included and
  comments excluded (they are never rewrapped).
  - **A signature** is written on one line if it fits and has no comment between its parentheses.
    Otherwise its parameters go one per line, each followed by a comma, and `) -> (outputs) {` goes
    on its own line (`check_voltage`, section 12). If that line still does not fit, or the outputs
    contain a comment, the outputs are split the same way: `) -> (` ends the line, one output per
    line followed by a comma, then `) {`. Outputs are split only when the parameters are; a
    function without parameters keeps `fn name() -> (` on its first line. A default value is
    never split, whatever its length: a struct construction in it stays on one line.
  - **The fields of a struct and the variants of an enum** follow the same rule: one line if it fits
    and has no comment between its braces, otherwise one item per line, each followed by a comma.
    Inside `[ ]`, `( )` or `< >`, the items are indented one level from the line that holds the `{`,
    the brackets adding no level, and the `}` is at the level of that line (`type T = [struct {`,
    the items, `}]`). A line is judged as a whole: when it does not fit or has such a comment, every
    struct and enum directly on it is split, even one that would fit, and each item is then judged
    on its own line.
  - **A `loop` or a `for`** whose clauses (`in` clauses and carries) do not fit, or contain a
    comment, ends its line with the keyword (with `parallel` or `continue_on_error` if present),
    then puts one clause per line, indented one level and separated by commas, then `{` alone at the
    level of the statement (`station`, section 13).
  - **Every other statement stays on one line**, whatever its length, struct constructions
    included; for a `match`, a `handle`, a `loop`, a `for` or an `events`, that line runs up to its `{`. One node
    per line (5.1) keeps most lines short; a call with many named arguments can still go past 100
    characters (`run_step`, section 13). The patterns of an arm stay on the line of its `=>` too, in
    their written order.
- **Parentheses around a single value** are dropped: `yield (a)` becomes `yield a`, `after: (e2)`
  becomes `after: e2`.
- **Literals keep their spelling**: `4.7 kΩ` is not rewritten as `4700 Ω`, nor `1e3` as `1000`.
  Only the space before the unit and the spelling of the unit name are normalized: `2s` becomes
  `2 s` (R-20).
- **Names and units** are written in their one spelling (R-20), outside strings and comments.
- **Items of `panel`**: the `control` items, then the `indicator` items. In each group, the
  elements that have the name of an input (for `control`) or of an output (for `indicator`), in
  signature order, then the others by name in code point order. Arguments keep their written order.
- **Items of `layout`**: the `frame size` item, the `frame … size` items of the structures by name, the `input` items,
  then the `output` items, each in signature order (an entry that names no terminal after those of its kind), then the
  `input` items of the notches, by structure then by value in code point order, then the `output` items of the structures, by structure
  then by output in code point order, then the `node` items by name, then the `wire` items by source and destination, the `frame`, `node` and `wire` items in code
  point order on the text of the reference (so `#close` comes before `dmm`; an open wire, whose destination is `?`, by its
  end after that, the smaller x first, then the smaller y), then the `element` items (11.5)
  by name in code point order, then the items kept for the containers (11.5), as written and in their written order.
  Ties keep the written order, and so do the points after `via`. A coordinate that is an integer literal in
  the range (section 11) is written in plain decimal: `1_000` becomes `1000`, `-0` becomes `0`.
  Any other coordinate (`5.0`, `1e3`) is an error for `check` and keeps its spelling. The place of an input that a
  `wire` entry numbers (section 11) is written in plain decimal too: `k.02` and `k.0_2` become `k.2`.
- **Items of `terminals`**: `top`, then `left`, then the lines of the terminals in signature order, the inputs
  then the outputs (a line that names no terminal after them, in written order), then `band`, `color`, `fill` and
  `stroke`.
- **Items of `outline`**: `template` or `path`, then the pieces of the `top`, `left`, `right` and `bottom`
  sides, in that order; each item on one line, a piece with one space inside its braces
  (`right terminal { path (0, -2) (8, -2) (8, 2) (0, 2) }`).
- **The grid of `icon`**: a grid whose two sides are written alike is written with one number, `icon 32 32` becomes
  `icon 32` (11.1); each side otherwise keeps its spelling.
- **Items of `icon`** keep their written order: a shape is drawn over the ones before it.
- **An empty `panel`, `layout`, `terminals` or `outline` section**, with neither an item nor a comment, is removed.
- **Comments**: `//` and `///` are followed by at least one space, or by nothing when the comment
  is empty: `fmt` adds a missing space and never removes one, so that indented text in a comment
  is kept. An end-of-line comment is preceded by one space. Comments are never rewrapped. No line
  ends with a space, even in a comment: `//   ` becomes `//`.
- Line endings and the end of the file: section 2.

**The examples are canonical**: the complete code blocks of this document and the files of
`examples/` and `docs/rfc/`. A Rust test (`crates/format/tests/doc_blocks.rs`) checks the
layout of the blocks, and `labcraft-cli fmt --check examples docs/rfc` that of the files, and the order of
lines in them.
Reference listings, such as the types of 3.2 and the signatures of appendix A, are not files and
keep their alignment.

### 5.3 Order of side effects

It comes only from dependencies between nodes: data, the error wire, order wires.

- **A session is a value like any other**, of opaque type: a handle. Copying it does not copy the
  connection.
- **Driver convention: the session passes through** (input and output, like the *dup refnum* of
  LabVIEW drivers). This is the general case: wiring the session output to the next operation
  orders the two operations, like any data dependency.
- **Wiring the same session to several nodes** is also allowed: the order then comes only from the
  error wire. An unused session output is ignored with `_` (a state machine does not have to pass
  its sessions around). Two such nodes with no dependency between them give a concurrent access
  warning (8.1).
- **The error wire** links operations in the intended order. It is the way to order two actions
  on different equipment ("set the source, *then* measure"), since no data links them.
- **Misuse is flagged**: chaining the session from node to node without also chaining their error
  wires. The error of the first operation is then lost. The warning "`err` output wired nowhere"
  (7.5) detects it.
- **`after:`, the order input** (R-15). Every call has it, to impose a dependency without data:
  the node waits for a value (`after: e2`), for a labeled node (`after: #beep`), or for all of a
  list (`after: (#beep, e2)`). It is drawn as an order wire. Advice: when the node has an `err`
  input, use the error wire instead; it orders the node and carries the error.
- **There is no sequence structure**: order comes from data, the error wire or order wires. Three
  actions with no data between them:

  ```text
  fn signal() -> (t0: timestamp) {
      #beep: sound.beep()
      #flash: lamp.flash(after: #beep)
      t0, _ = time.now(after: #flash)
  }
  ```

### 5.4 Nodes with a variable number of inputs

Without nesting (Q-5), concatenating five strings with a two-input node would take four lines. Two
mechanisms avoid this.

**Variadic parameter.** A parameter followed by `...` receives as many positional arguments as are
wired, all of the same type. In the body of the function, it is an array.

```text
/// Sum of measurements of the same dimension.
fn total<T: Number>(values: T...) -> (sum: T) {
    sum = array.sum(values)
}
```

```text
e = errors.merge(e1, e2, e3)
label = string.concat(prefix, "-", serial, "-", suffix)
```

- One variadic parameter per function. It follows all required parameters and precedes all
  parameters with a default value (including `err`); those are wired by name only (R-11).
- Zero arguments is allowed: the array is empty.
- In the diagram, one terminal line per argument, and a handle to add one.
- An existing array is not spread into a variadic parameter in v0 (Q-17): call the function that
  takes an array (`string.join`).
- The variadic primitives of the standard library are those declared with `...` in Appendix A, for example
  `string.concat` and `errors.merge` (7.4).

**Inputs deduced from a template.** `string.format` takes a constant template; each `{name}` field
of the template becomes a named input of the node.

```text
line = string.format("U = {u:.3 mV}, I = {i:.2}", u: voltage, i: current)
```

- The template is written on the node: it has no terminal, and only its fields do. In a file it is a literal, so a
  wire or a named constant there is an error. It is checked at edit time: each field has exactly one named argument,
  and each named argument has its field (R-12). Otherwise, an error with a suggestion. A field written twice,
  `{a} and {a:.3}`, is one terminal, and each place keeps its format.
- A field is `{name}` or `{name:format}`, and `{{` and `}}` write braces. Its name is a name of the language (R-20)
  other than `template` and `after`, which the node uses: `{}` and `{0}` have no terminal to name.
- The format is `[fill align][+][#][0][width][.decimals][letter][ unit]`, each part optional:

  | Part | Meaning |
  |---|---|
  | `fill align` | `<`, `^` or `>`, after one optional character: a space, or one that shows by itself, other than a brace (`{s:*^12}`) |
  | `+` | Always a sign (`{x:+.2}`) |
  | `#` | With `x`, `X`, `o` or `b`, the prefix (`{r:#06x}` is `0x00ff`) |
  | `0` | Pads with zeros (`CH{n:02}` is `CH01`); not with an alignment |
  | `width` | Up to 1000 |
  | `.decimals` | Up to 100 |
  | `letter` | `d` integer; `x`, `X`, `o`, `b` hexadecimal, octal, binary; `f` decimals; `e`, `E` scientific (`1.234e+00`); `g` general |
  | ` unit` | The value is converted to this unit first, dimension checked (`{u:.3 mV}`), and the space may go when nothing comes before it (`{u:mV}`) |

- This is the form of C++20, with a name and a unit, so habits from `printf` carry over. **One difference:** `.3`
  with no letter counts decimals (`{x:.3}` is `1.234`, as in Rust), where C++20 and Python count significant digits;
  `.3g` counts those. A letter wins over a unit of the same spelling: `{m:g}` is the general format, `{m: g}` grams.
  **A second difference:** a letter before `^` starts a unit, so `{a:m^2}` is in square metres, and a value cannot be
  centred with a letter (`{s:x^12}` is an unknown unit); `{s:*^12}` centres.
  Refused, since they say nothing: `0` with an alignment, `#` without `x`, `X`, `o` or `b`, `+`, decimals or a unit with
  `x`, `X`, `o` or `b`, decimals or a unit with `d`. So `%.3d` of `printf` has no equivalent. A width from a wire (`{x:w$}`) is refused too.
- A value with a unit is displayed with its unit (`1.234 V`). A field shows any value that has a text: numbers, `string`,
  `bool`, `bytes` (in hexadecimal), `duration`, `timestamp`, enumerations, `error`, and arrays, structs and waveforms of those. A format applies to each value
  inside: `{values:.3 mV}` shows each element in mV, and for a waveform it applies to `samples`. An opaque type, a
  function reference, a `queue` or a `ref` have no text, even inside a struct, and are rejected on the wire. So is a format
  that does not suit the value: decimals, `+`, `0` or a letter on what holds no number, `d`, `x`, `X`, `o` or `b` on what is
  not an integer without a unit, and a unit that does not convert each number inside. `{n:.3}` on an integer is `5.000`. A
  constant on a field keeps its own type (`a: 255` is an `i32`, so `{a:x}` is accepted).
- **The text of a value** with no format is the one the reports of a run give it, so that what a run shows and what a program
  writes agree: a number with the fewest digits that read back the same, in decimal notation from 10^-5 up to below 10^16
  and with an exponent outside, between two texts as short and as near the one whose last digit is even
  (`1658206780088562.2` for `1658206780088562.25`, as Python writes it), a float with no fraction keeping
  `.0` (`12.0`, `1.5e-7`), then a space and its unit
  (`230.0712173 V`); a complex number as `1.0 - 2.0i`; `true`, `false`; a `duration` in seconds (`0.1 s`); a `timestamp` in
  RFC 3339, in UTC, to the nanosecond; `bytes` in hexadecimal (`0aff03`); a variant as `Verdict.Pass` or
  `Reading.Value(230.0 V)`; a struct as `Limits { low: 220.0 V, high: 240.0 V }`, and one written in place without its name;
  an array in brackets, `[1.0 V, 0.2 V]`, and an `[f64; 2]` row by row; an `error` as `none`, or its category, its code
  when it is not 0 and its message when there is one, then each error merged into it after `; `
  (`io.timeout (-1073807339): no answer; dmm.overload`). A `string` is its text alone, and inside an array, a struct or a
  variant it is written as a literal, between quotes and with its escapes (`["a", "b"]`); a control character, which no file
  holds (section 2), as `\u{1b}`, a form that the language does not read back yet.
- **A format** gives each number inside the value its decimals (`.3`, fixed), its letter, its sign, its zeros and its unit;
  its width and fill go to each value inside. As in C++20: `f` alone has six decimals, `e` writes `1.234500e+03`, `g`
  counts significant digits (six by default) and drops the zeros that end it, a number goes to the right of its width and
  anything else to the left, zeros never pad `nan` or `inf`, and `#o` writes a leading `0`. The width counts the unit.
- `string.format` cannot fail and has no `err` input or output. A field may be named `err`, as `"failed: {err}"`: it is
  a field like another, so the node runs and shows the error, which is when that text is useful (7.2). It does not pass the
  error on: that wire goes on separately.
- Changing the template changes the terminals of the node; the IDE keeps wires by name.
- In v0, this mechanism is reserved for standard library functions that declare it
  (`string.format`, later the inverse `string.scan`). A user function cannot declare it.

## 6. Structures

A structure is a node that contains a sub-diagram. It returns outputs like an ordinary node. Outer
values can be used directly inside (these are LabVIEW's *tunnels*).

A value read inside a structure and defined outside it is **passed in**: it enters the frame of each
structure between its line and where it is read, and in each, every region (each arm of a `match` or a
`handle`) receives it, whichever arm reads it. A new name (`e = d`), a field read (`k = step.low`) and
the binding of an output are the value they name, so `step` is passed in, not `k`; a literal, a named
constant and an `after:` pass nothing in. A function may have at most 1,000,000 values passed in,
each counted once on the frame and once in each region: a value read three
`loop` down counts 2 × 3, and one read in a `match` of 10 arms 1 + 10. Beyond it, `LC4007`.

What LabVIEW users will look for and not find:

- **There is no sequence structure**: order comes from data, the error wire or order wires
  (`after:`, 5.3).
- **There is no feedback node**: a value fed back from one iteration to the next is a carry (6.2).
- **There is no implicit iteration counter**: write it as a clause, `for x in values, i in 0..n`
  (6.2), or use a carry in a `loop`.

### 6.1 Branching: `match`

The equivalent of LabVIEW's Case structure.

**A `match` or a `handle` that gives nothing**, for nodes run only for their effects, is written with `_` as its
only target, as a loop that gives nothing (6.2), and none of its arms has a `yield`; an arm with nothing to do has
empty braces:

```text
_ = match beep_on {
    true => {
        #beep: sound.beep()
    }
    false => {
    }
}
```

A `yield` in one arm and not in another is `LC3006`.

```text
verdict = match in_range {
    true => yield Verdict.Pass
    false => yield Verdict.Fail
}
```

Selector: boolean, integer without a unit (values and ranges: `1..=5` includes 5, `0..5` excludes it; bounds can
be negative, `-5..=5`), string, enumeration. A variant with data binds one name per value:
`Reading.Value(v) => …`, `Range.Between(low, high) => …`. Each branch ends with exactly one
`yield`, last, with the same number and the same types of values (R-7), except in a `match` that gives nothing
(below). `_` stands for "all the
others", wherever it is written. Every value must have a branch (R-8): an enumeration is handled
completely, a boolean has `true` and `false`, and an integer or a string has `_`. Overlapping literal
or range patterns are an error (R-18). A range holds at least one value: `5..=1` and `0..0` are errors.
Every number written in a pattern fits the type of the selector, an excluded bound too: on a `u8`, `0..256`
is refused, and `0..=255` says it.
A `_` that can catch nothing, on a boolean or an enumeration whose values all have their pattern, gives a
warning: the program stays valid, since a library that removes a variant can leave a caller in this state.

A branch can list several patterns, separated by commas, on the line of its `=>`:

```text
voltage = match channel {
    1, _ => yield 5 V
    2 => yield 12 V
    3..=5, 8 => yield 24 V
}
```

`_` can be one of them, so any branch can be the default one and still say which values it was
written for. A `match` has one `_` and names a variant once, in one branch or in two, even by two names
of one type. A pattern that
binds names stands alone in its branch: these names would have no value when another pattern of the
branch matches. A variant that holds data binds it, so it stands alone too. An arm of a `handle` has
one pattern (7.3).

### 6.2 For loop: `for`

```text
total, scaled = for x in readings, carry acc = 0 V {
    s = core.mul(x, 2.0)
    next acc = core.add(acc, x)
    collect s
}
```

- `for x in array`: one iteration per element (LabVIEW's auto-indexing), one level at a time: `x` is an
  `[f64]` for an `[f64; 2]`. `collect` adds a level: a `collect` of `[f64]` gives an `[[f64]]`, which is not
  an `[f64; 2]`. `for i in 0..n`: `i` goes from 0 to n − 1; its bounds are integers without a unit, and `i`
  is the smallest type that both widen to.
- **Several `in` clauses** (`for x in values, i in 0..n`), of any kind, advance together and stop
  at the shortest. This is also how an iteration counter is written. The `in` clauses come before
  the carries, and a `for` has at least one.
- `carry name = initial value`: a carry (LabVIEW's shift register). `next name = …` sets the value
  for the next iteration; the final value is an output of the loop.
- **The type of a carry** is on its line alone: the type written there, or else that of its initial value.
  `carry n = 0` is an `i32`, whatever the body computes. `next` is converted to it as on any wire (3.3,
  3.4), and what cannot be converted is rejected: `next n = core.add(n, 0.5)` asks for
  `carry n: f64 = 0`. `[]` needs a written type.
- **The clauses read from outside the loop**, even a name that a carry then hides (R-3). One clause does
  not see another: `for r in rows, c in r` and `carry b = a` after `carry a = 0` are rejected.
- `collect value`: builds an array of the values of each iteration, as output. A constant takes the element type of the
  output or the carry that the array goes to (3.4); a wire keeps its type, so an `i32` wire is an `[i32]`, which an output
  `[f64]` rejects.
- `last value`: gives, as output, the value at the last iteration that ran, whatever ends the loop. It takes no
  initial value, unlike a carry, so it also takes out a value that no constant can start, such as one of an opaque
  type (3.2). A loop that runs no iteration (a `for` over an empty array or over `0..0`) gives the default value of
  the type (7.2), as a skipped node does. In a `for parallel`, the last iteration is the last by index, whatever order
  the iterations end in. The output has the type of the value; a constant takes the type of the output or the carry that
  it goes to (3.4). `last` is a word of this line only, an ordinary name elsewhere (14).
- **Where they go**: `next`, `collect`, `last` and `until` appear only directly in a loop body, not in a
  function body and not inside an arm of a `match` or `handle` of the body (R-6). Each carry has
  exactly one `next`. A `loop` has exactly one `until`; a `for` has at most one (below).
- **A `for` that stops early** (Q-22): `until cond` in the body of a `for` ends it after the iteration where
  `cond` is true, or at the end of its array, whichever comes first. It is the `until` of a `loop` (6.3): tested after
  the whole iteration, so the iteration that stops is done, and `collect`, `last` and the carries keep it.
  A `for parallel` takes none, since its iterations have no order to stop in
  (`LC4004`). An `error` carry does not stop a `for` (6.3).

  ```text
  total, kept = for x in readings, carry acc = 0 A {
      sum = core.add(acc, x)
      full = core.gt(sum, 2 A)
      next acc = sum
      collect x
      until full
  }
  ```

  `total` is the sum that passed 2 A, `kept` every reading up to the one that passed it, that one included; with no
  such reading, the whole array and its sum.
- Outputs, in order: the `carry` values, then the `collect` and `last` values, in their written order, which the
  canonical form keeps (5.2).
- **A loop that gives nothing**, with neither a carry, a `collect` nor a `last`, is written with `_` as its only
  target: `_ = for x in values { … }`. A structure always has a target (14.1).
- A node output can be bound directly to a carry: `next state, next index = match …` avoids one
  `next x = …` line per carry.
- Parallel iterations: only on explicit request (`for parallel x in …`), and rejected if there is a
  `carry` or an `until`.

### 6.3 While loop: `loop … until`

```text
count, e = loop carry n = 0, carry err = e0 {
    done = core.ge(n, 10)
    _, e5 = instrument.poll(dev, err: err)
    next err = e5
    next n = core.add(n, 1)
    until done
}
```

The body runs at least once; `until` is evaluated at each iteration. Same `carry`, `next`,
`collect` and `last` as `for`; `last` gives the value of the iteration whose `until`, or error, ended the loop.

**Stop on error, by default (Q-7).** The loop also stops when a carry of type `error` holds an
error. The test is made after the complete iteration, at the same time as `until`; carries keep
their last `next`, and the error leaves through the carry. Without this rule, an error would make
the nodes of the body skip (7.2), including the one that advances the stop condition (`time.wait`),
and the loop would run forever. For a loop that must continue despite an error (rare: log and
carry on), `loop continue_on_error` disables the rule. Only `loop` is concerned: a `for` ends by
itself.

**The carry trap** (#14). In the body, a carry holds the value it had when the iteration started, not the one
given to its `next` (glossary). So `done = core.ge(c, limit)` with `next c = core.add(c, 1)` and `until done` stops one
iteration later than its author expects, and the loop gives the `next` of that iteration. The semantics stay those of a
carry; `check` gives a warning (`LC4107`) when the value given to the `next` of a carry depends on that carry, as
`core.add(c, 1)` or `core.add(acc, x)` do, and the `until` of a `loop` or of a `for` reads the carry by a path that
shares no node with the path from that carry to that value, once per carry; its fix names the new value and reads it:
`c1 = core.add(c, 1)`, `done = core.ge(c1, limit)`, `next c = c1`. A `next` that does not depend on its carry keeps the
previous value on purpose, as `next prev = x` does to find a rising edge or a difference (`core.sub(v, prev)`), and
gives none. So `count_to` of #14 gets
it, and a loop whose `until` and `next` both come out of one node that reads the carry (a query that gives the session
and the answer that stops the loop) does not: that node already computed the next value. A structure in the body is
one node of these paths, whatever its arms yield. A carry whose `next` is the carry itself (`next c = c`) gives none,
since its two values are one. Nor does a path that passes through a value given to a `next` of any carry of the loop:
the `until` then reads a value of the next iteration, as `landed` reads `ny`, the
`next y` of `examples/projectile.lcf`, even though the old `vy` made it.

### 6.4 Planned, outside v0

| Structure | Role | Milestone |
|---|---|---|
| `ref<T>` and its access structure | a value shared by loops, modified under a lock (8.1, Q-19) | M2 |
| `map<K, V>`, `set<T>` | dictionary and set, with their primitives (Q-28) | M2 |
| `timed loop` | real-time timed loop | Horizon 2 (D-24) |
| `cyclic task` | PLC-style cyclic execution | Horizon 2 (D-26) |

### 6.5 Waiting for events: `events`

A loop that must react to the operator, or to another loop, waits in an `events` structure instead of reading its
elements at each iteration (Q-11). Each arm names a **source** and runs when an
event of that source comes; the structure runs one arm each time it runs, then gives what that arm yields, as a
`match` does (6.1).

```text
halt, e1 = events {
    voltage(x) => {
        e2 = notifier.send(setpoint, x)
        yield (false, e2)
    }
    stop => {
        e2 = notifier.send(quit, true)
        yield (true, e2)
    }
    quit(asked) => yield (asked, none)
    timeout 1 s => yield (false, none)
}
```

- **A source** is one of three:
  - **a control of the panel of the function** (section 10), or an element parameter (10.1), by its name, as the first
    parameter of `ui.get` names it (R-1). Its arm runs when the element changes by a gesture or a command (below);
  - **a notifier** (8.3), a value of type `notifier<T>` that the frame of the structure sees, by its name. Its arm runs
    when `notifier.send` gives it a value that this structure has not seen. This is how a loop wakes another that
    waits: the "user event" of other tools, with no concept of
    its own;
  - **`timeout D`**, a `duration` (a constant or a value that the frame sees). Its arm runs when the structure has
    waited `D` and no event came. Without it, the structure waits until an event comes, or the run is aborted
    (8.2). A `D` of 0 or below waits nothing: the arm runs at once when no event is waiting.
- **The value of the event.** `voltage(x)` binds the value that the event carries, of the type of its element or of
  its notifier: the value set, not a second read, which could already be another. `stop` binds nothing. An arm of
  `timeout` binds nothing.
- **Arms**: each source at most once, one `timeout` at most, and one arm at least (`LC4011`). The arms are written in
  the order of the text and are tried in no order: the event decides. Each ends with one `yield`, of the same values
  and types (R-7), or none in a structure that gives nothing, written `_ = events { … }` (6.1).
- **What is an event.** An event is born of a change that comes from outside the program: a gesture of the operator
  on the panel, a command (`--set`, `set` of `run.start`, `run.set_element`; [cli.md](cli.md) 6.4), or a `notifier.send`.
  **A `ui.set` of the program is never an event**: a loop that writes an element
  does not wake itself. Each setting is one event, its value equal to the last or not; by the kind of the element:
  - a `switch`, a `numeric`, a `text_box`, a `dropdown`: one event per value set;
  - a `button` (`mode:`, section 10): `latched` and `released`, one event per press, `true`, when the button would
    read true; `held`, two, `true` at the press and `false` at the release.

  An event is not a read: it goes to every `events` that names its source, and an
  arm leaves the state that `ui.get` reads as it is. A button that a `ui.get` reads and an arm names would see one press
  twice, so `check` warns of it (`LC4105`); two `events` on one button get no warning. The `default:` of an element is
  its state when the call starts, not an event, and a `ui.set` removes no event already kept.
- **The queue of a structure.** Each `events` keeps the events of its sources from the start of the call of its
  function to its end, whether it is waiting or not, so that an event that comes while the loop does something else is
  not lost: the next run of the structure takes the oldest. The events of one source are kept in the order they came;
  two events at one time, in the order of their settings (cli.md 6.4). A notifier holds its last value only (8.3), so
  it has at most one event waiting, that value, dated by its last `notifier.send`; a send that comes before the
  structure took the one before replaces it. The queue holds 64 events; past
  that, the oldest is dropped and counted, and the report of the run says how many each structure dropped
  ([commands.md](commands.md) 7). Two `events` that name one source each receive its events: a press of Stop reaches
  every loop that waits on it. Each event kept counts in the memory of the run (`LC8005`).
- **Where.** At most one `events` in the body of a loop, its arms and the arms of its `match` and `handle` included
  but not the loops inside it, and at most one in the body of a function outside its loops (`LC4009`), since two would
  share the events of the loop between them. None in a `for parallel`, whose
  iterations would share one queue (`LC4009`), and none in a function marked `atomic`, at any depth (8.1, `LC4010`).
- **In deterministic mode** an event comes only from a setting dated on the simulated clock or from a `notifier.send`
  of the run, so a run replays exactly; a waiting structure wakes at the time of the event, among the nodes ready at
  that time in the global order (8). In real time, the time of a gesture is the time it reached the run (8, the
  statement of determinism).
- **What the operator sees.** Only a run in real time can be operated while it goes ([ide.md](ide.md) 3): in
  deterministic mode the events of the panel are those of the settings given to the run.

The diagram draws an `events` as a `match`, one tab per arm, with its own mark ([visual-notation.md](visual-notation.md)
5.3). `events` is a word reserved since v0; `timeout` is a contextual word of an arm (14.1).

## 7. Errors (D-04)

### 7.1 The `error` type

An `error` value is either `none`, or an error with:

| Field | Example |
|---|---|
| `category` | `io.timeout`, `visa.resource_not_found`, `scpi.instrument_error`, `dmm.overload` |
| `code` | original code (VISA, `SYST:ERR?`), or 0 for an error with no original code, such as one that a primitive makes of its own |
| `message` | readable text |
| `origin` | node, function and chain of callers |
| `others` | merged errors (7.4) |

Categories are hierarchical. A library declares its own in its manifest. A category is not a name of the library, even when it
starts like one: `meas.overload` stays as it is written when the library `meas` is renamed. A program does not read these
fields as a path in v0: `e.code` is rejected, and `handle` is how an error is told apart (7.3).

### 7.2 Automatic propagation

- A node that can fail has an `err` input (default `none`) and an `err` output.
- **A native function** (a standard-library primitive, or an `extern` function, 4.1) whose `err`
  input holds an error, which excludes a field named `err` of `string.format` (5.4), is **skipped**: the node does not run, its outputs take their default value
  and the error is passed on unchanged.
- **An output that has the name and the type of an input passes it through** when the node is skipped or fails,
  instead of taking its default value. This is what lets a session pass through (5.3): after a
  failed measurement, `visa.close` still receives the session and can close it. Drivers therefore
  name their session output like their input. With the same name but another type, the output takes its default value:
  the `port` that `serial.open` gives is a session, and the `port` that it takes is a text. One difference of type
  still passes through: the `array` of `array.set` gives an `[f64; 2]` as its rows (A.2).
- Exception: a native function marked `always` (in the manifest of its library) runs anyway
  (closing a session, switching off a power supply) and passes on the error it received in
  preference to its own. `always` can only mark native functions. Three primitives behave so, with no manifest:
  `queue.close` (A.5), so that a producer that fails still closes its queue, and `time.now` and `time.elapsed` (A.2), which
  would otherwise give a default as if it were a time. The manifest can mark functions
  `atomic` too (8.1), which is the other way round: `atomic` can only mark functions written in LabCraft, since what a
  native call guarantees on its resource is up to its library (8.1).
- **To run a node after an error, two means side by side**, and the user picks one. `after: e` (5.3) makes the node
  wait for the error and run, and the error stays on its wire, for the `errors.merge` at the end. `errors.clear` (A.2),
  whose input is not named `err`, is never skipped and gives `none`: it removes the error from the chain, and the nodes
  after it run; the error is then reported only if it reaches an `err` output by another path: through an
  `errors.merge` where that path meets the chain (7.4, 7.5).
- **A native function that fails** gives its other outputs their default value, as when it is skipped: the `value` of a
  `string.to_i32` that reads no number is `0`, that of `string.to_f64` is `0.0`. Only `notifier.wait`, on its
  timeout, gives another value, the one that the notifier holds (A.5).
- **`core.call` skips as the function it runs would**, by the `err` input of that function, whatever names the
  function type gives: `fn(duration, error)` and `fn(duration, err: error)` behave alike.
- **A function written in LabCraft (`.lcf`), from any library, always runs its body**, like a
  LabVIEW subVI: only its native nodes are skipped, each according to its own `err` input, and its
  `always` nodes run. A cleanup function (`cleanup(dmm, err)` that calls `visa.close`) therefore
  closes the session even when called with an error. There is no `always fn`.
- **Default value of a type**: `false`; `0` in the unit of the type (`0 V`, `0 s` for a
  `duration`); `""`; an empty `bytes` or array; the first variant of an enumeration, with its data
  at their default values; for a struct, each field at its default value; `none` for an `error`.
  The default value of an opaque type is an invalid handle, on which the functions of its library
  fail with an error. The default value
  of a panel element is that of its type, unless the panel item gives `default: …` (section 10).
  The default value of a `timestamp` is `1970-01-01T00:00:00Z`, where the clock of a deterministic run starts (8). The
  default value of a function reference designates no function: a call of it runs nothing and fails, its outputs at
  their default values and each output of type `error` with the error it received on an input of type `error`, or else
  a new one of category `core.invalid_function`; a function type with no output of type `error` cannot say it, and the
  call is a fault (8.2). The default value of a `queue<T>` or a `notifier<T>` is an invalid handle, as for an opaque
  type: the functions of `queue` fail on it with `core.invalid_queue`, and those of `notifier` with
  `core.invalid_notifier`, but `notifier.latest`, which never fails and gives the
  default value of `T`, as a skipped node gives its defaults (appendix A.5). What `ref<T>` defaults to is Q-21.
- **Default values flow like data.** A node without an `err` input (arithmetic, `match`) runs on
  the default values of a skipped node: after a missing resource, `voltage` is `0 V`. Only the
  `err` output says whether a value was measured. **Writing rule: a verdict always depends on
  `err`**, through a `handle` (section 12, `Verdict.Error`). A number that goes where its `err` does not
  follow, into a file for example, can go through a `handle` too: an arm `_` that yields `nan W` gives `nan W` after
  an error, not `0 W`. The language has no absent value (Q-16).

### 7.3 Handling by category: `handle`

```text
reading, e7 = handle e6 {
    ok => yield (value, none)
    dmm.overload => yield (nan V, none) // handled: cleared
    io.timeout(err) => yield (nan V, err) // passed on
    visa.*(err) => yield (nan V, err)
    _(err) => yield (nan V, err)
}
```

- One branch per category (wildcards `visa.*`), per code (`code -1073807339`, the VISA code as is,
  with its sign), plus `ok` and `_`.
- **The most specific arm wins**: `code` > exact category > `a.b.*` > `a.*` > `_`. `a.*` matches
  every category under `a`, at any depth (`visa.*` matches `visa.io.timeout`); a category without
  `.*` matches only itself (R-18).
- **`_` is required**: categories are open, so exhaustiveness can only come from it. Without an
  `ok` branch, `_` also covers the absence of an error (its bound value is then `none`).
- **An arm is written once**: `ok`, `_`, a code or a category, with or without a bound name. `a.b`
  and `a.b.*` are two arms.
- An error that a branch does not return is **cleared**.
- Retrying = a loop around the operation, with `until` on success or on a number of attempts.
  `settle` (section 13) shows the pattern; a generic `retry` is Q-8.

### 7.4 Several errors

Error wires are explicit, so two errors meet only in a merge node: `e = errors.merge(e1, e2)`. The
first argument, in argument order, that holds an error becomes the main error; the other errors go
into its `others`. Nothing is lost. With no error among the arguments, the result is `none`.

### 7.5 An error never handled

- **At edit time**: warning if an `err` output is wired nowhere: `_` on it, a name that nothing reads,
  a name given to it (`e2 = e`) that nothing reads, or a call written alone (5.1). An order wire
  (`after: e`) is a wire. Only an output named `err` of a call counts, not any value of type `error`;
  what a `match`, a `handle` or a loop gives is not judged, since clearing an error there is written on purpose,
  nor is the output of `errors.clear`, since it is always `none` (A.2), nor that of `time.now` and `time.elapsed` when
  their `err` input is not given: they only pass on the error they receive (A.2).
- **At run time**: when the top-level function returns an error on its `err` output, the run ends
  with a failure status and the error is reported (CLI, MCP, IDE). Never a dialog box.
  An error that comes out of an `err` output wired nowhere, the case of the warning above, changes neither the
  status nor what runs: the report says that the run lost it, with its node and how many times.

## 8. Execution

- A node runs when all its inputs are available.
- A function call runs when all its wired inputs are available, and its outputs are available only
  at the end of the call (like a LabVIEW subVI).
- Independent branches can run in parallel; the program must not depend on an order between them.
- **Deterministic mode** (tests, agents): fixed order, simulated clock, same results at every run
  (D-12).
  - **Discrete-event clock.** Everything that takes simulated time (waits, and the latency and
    timeouts of simulated instruments) overlaps between parallel branches, as in real time: two
    branches that each wait 100 ms advance the clock by 100 ms, not 200 ms. Whether two calls on one
    resource overlap is up to its library (8.1): two calls on one TCP connection, serial port or session
    of `visa.sim` do not; a simulated instrument handles one command at a time, whichever session sends it.
  - **Global order.** The runtime repeatedly runs, among the nodes ready at the current simulated
    time, the first one in this order: the position of a node is the list of the canonical
    positions (5.2) of the statements that contain it, from the top-level function down through
    calls, loops and arms, each loop adding its iteration number, compared element by element. A
    node that becomes ready takes its place
    in this order; it does not run before a ready node that comes first.
  - **A value set at time t**, such as a panel element set by a command (Q-20), is seen by the reads
    made at t.
  - **Noise.** Each simulated quantity draws its noise from its own random sequence: two branches
    that use different instruments get the same values whatever their order. Branches that use the
    same instrument depend on the order of their calls, hence the warning of 8.1.
  - **`time.now`** gives the simulated clock, from `1970-01-01T00:00:00Z` (7.2).
- **Real time**: the same order of the nodes ready, on the real clock; waits and the latency of
  simulated instruments take that much real time. `time.now` gives the UTC time of the start of the
  run plus the time elapsed since, on a monotonic clock, so that it never goes back when the system
  sets its time.
- **What is deterministic**. Everything that happens in a run is ordered by
  its time on the clock of the run, then by the global order above: a node that a value wakes, a task that a queue, a
  notifier or an event wakes (8.3, 6.5), a setting. In deterministic mode the clock is simulated, so a run, its loops
  and what they say to each other included, gives the same outputs, the same trace and the same files at every run,
  whatever its `--schedule-seed` when the program does not depend on an order between branches (above). In real time
  four things are not: when a gesture or a `run.set_element` reaches the run, how long a real instrument takes,
  when the work of a native call ends, and how long the nodes themselves take. The order in which events reach the run is written in the trace, so that a run in
  real time can be replayed on the simulation, its events as its input ([cli.md](cli.md) 6.4, `--replay`).

### 8.1 Concurrency: values and resources

- **No races on values, by construction.** A value is produced once and never changes (5.1);
  parallel branches read it together, and a modification works on a copy (D-11).
- **Races remain possible on resources**, that is, what a value designates without containing it: a
  session (two copies of the handle designate the same connection, and the instrument has a
  state), a TCP connection or a serial port ([io.md](io.md)), a `ref<T>` reference, a panel element read or
  written live (10), a file.
- **A queue and a notifier are not resources** (8.3): each of their operations is whole, and two loops that
  share one are what they are made for, so they give no warning of concurrent access (`LC4102`), and an `atomic`
  function holds no lock for them.
- **What a call guarantees on its resource is up to its library**, which says it; the runtime adds no
  lock but that of the functions its library marks `atomic` (below). `net` and `serial` make each of their calls
  atomic on its connection or port, and `visa.sim` on its session, a simulated instrument handling one command at a
  time ([io.md](io.md) 7). A function written in LabCraft that is not marked `atomic` is atomic only per call of what
  it calls. `visa.query`, a write and then a read, is marked `atomic` (below), and so is each function of `scpi`: no
  call of another branch on that session comes between the calls of their body
  ([libs/visa/README.md](../libs/visa/README.md)).
  Two calls that the program does not order, on one resource, are still the program's concern, since which runs first
  is not said: the warning below points them out.
- **A function marked `atomic`** holds the resources it receives for its
  whole body. Its library marks it in its manifest, `atomic = ["query"]`, as it marks its `always` functions (7.2,
  section 9); only a function written in LabCraft can be marked, and one that receives a resource.
  - **What it holds.** Each resource that an input of the call is or holds, a struct, a variant or an array included: a
    `visa.Session` holds the handle of its transport. The lock is that of the handle, not of the value: two copies of a
    session are one lock, two sessions opened on one instrument are two, and a value that holds no handle, such as
    `visa.Session.Closed`, or only the invalid handle of a default (7.2), holds none. One lock per handle, held by one
    call at a time: a mutex, not a counting semaphore.
  - **Re-entrant for its branch.** The branch of a call is the call and every node its body runs, at any depth: a call
    made by the body belongs to it, and takes or uses the lock without waiting. So `scpi.query_f64`, atomic, calls
    `visa.query`, atomic, which calls `visa.write` and `visa.read` on the same session, and none waits. A lock taken
    again within its branch is released only with the call that took it first. Two nodes of one body that the body
    does not order, the iterations of a `for parallel` included, share what their call holds; a lock that one of them
    takes, of a handle its call does not hold, keeps the others out, as for any two branches.
  - **Who waits.** While a call holds a lock, every native call of another branch that runs on the resource waits, and
    so does every call of an atomic function of another branch that would take it. A native call that waits takes the
    lock at its turn, for its own length, as an atomic call takes it for its body, so that nothing comes between the
    calls of an atomic body. A native call skipped by an error (7.2) runs nothing and waits for nothing; a call of an
    atomic function always runs its body (7.2), so it takes its locks with an error on its input too; a call of a
    function written in LabCraft that is not atomic does not wait, its native calls do; a primitive or a construction
    only moves the value, and never waits. A wait is a wait on the clock of the run. **At its release the lock passes at
    once** to the call that has waited for it the longest, the first in the global order (8) among those that started to
    wait at the same time, in both modes, so that a loop that calls again at once does not keep the lock from a call
    that waited before, and a deterministic run replays exactly.
  - **Several resources.** A call takes its locks before its body starts, one after the other in a fixed order (the name
    of the library that made the handle, then its number there), keeping those it has while it waits for the next; its
    body starts when it holds them all. So two calls that receive two sessions in opposite orders take them in the same
    order.
  - **Released at the end of the body**, whatever ends it: an error on its outputs included, as an `always` node runs
    after an error (7.2). An abort or a fault releases every lock with the run (8.2).
  - **No deadlock.** A body reaches only the handles its call received, which the call holds already, and those it
    opens, which no other branch knows: nothing in the language gives a body a handle another way. So a call waits for a
    lock only to take its own, in the fixed order, before its body starts, or for a handle that a body opened and one of
    its calls took, and neither closes a cycle of waits. What would give a body such
    a handle (`ref<T>`, the access structure of Q-19) comes with its own rule for a deadlock. The wait has no other
    bound: it lasts as long as the body that holds the lock, and only the `--timeout` of the run or an abort ends it
    sooner.
  - **It waits for no other loop**. A body that holds a lock could otherwise
    wait for a loop that waits for that lock, and the promise above would fail: so `queue.enqueue`, `queue.dequeue`,
    `notifier.wait` and an `events` structure (8.3, 6.5) are refused in the body of an `atomic` function and in what it
    calls, at any depth, whatever their timeout (`LC4010`). What does not wait is allowed: `queue.new`, `queue.close`,
    `notifier.new`, `notifier.send`, `notifier.latest`. A call through a function reference (`core.call`) is not
    followed, since `check` does not know what it designates: a wait reached that way takes part in the fault of a
    deadlock (8.3) as any other.
  - **It does not order.** `atomic` makes each call whole and does not say that an order exists: the warning below
    stays. Holding a resource across several calls the program draws is the access structure of Q-19, in a later
    release of M2.
- **Warning at edit time** when two nodes receive the same resource with no dependency path between
  them (data, error wire or `after:`), for example two branches that set the same instrument:
  "concurrent access to `dmm`: order by the error wire or `after:`", once per resource. Two nodes in
  different arms of a `match`, a `handle` or an `events` never run together and do not count; `bench.dmm` and
  `bench.source` are different resources, and `bench` overlaps both. A library declares in its
  manifest which of its opaque types are resources, as it marks its `always` functions there, a user library as
  well as one shipped with LabCraft (section 9); a struct, a variant or an array that holds one is a resource too.
- **`check` assumes nothing about what a node does.** It reads signatures, so any node that calls a
  function and receives a resource counts, even one that only seems to read: `query` can change the
  state of an instrument. A primitive or a construction only moves a value, and does not count. So the
  warning says that an order is missing, and not that it matters: two independent reads get it too.
- **What continues a resource.** A new name (`e = d`), a carry (`carry c = d`) and what a structure
  gives of it are the same resource. So is an output of the type of a resource that the node received,
  whatever the name of that output: a session wire that enters a node and leaves it is one connection.
  A node that received two gives both. What a primitive gives continues what it received. A session
  that really is another one only costs a warning, which an order removes. `check` cannot see two sessions
  opened on one instrument, whose address is known at run time, and it says that an order exists, not
  that it is the right one. A construction is a new value (`Bench { dmm: d }`, `Held.One(d)`), and a
  function continues only the type it received: an output of a struct type from a session, or a session
  from a struct or an array (`s = get(bench)`), starts a new resource. A conflict through these is not
  found. What a `next` gives counts for what the loop gives, not for what the body reads of the carry.
- **Same warning for a panel element** written by two unordered nodes. A read is no write.
- **Warnings about dataflow wait for the errors of their function**, signature included, since a wire
  with a mistake in its name reads nothing, and that would look like a wire missing.
- **Same warning for a `for parallel` body** that uses a resource from outside, or writes a panel
  element, once per loop. A resource born in the body is its own, since each iteration has one, and so
  is the element of an `in` clause, for that loop only: it stays what the array holds for the other
  warnings, so two loops on one array have no order between them, and a loop around that one shares the array.
- **Deterministic mode does not show races**, since it fixes an order (D-12). Hence a check at edit
  time rather than at run time.
- **`ref<T>` is not read then written in two nodes**, which would open a race between the two: it
  is modified in an access structure that locks it during its body (syntax for M2, Q-19). Three things
  keep it possible: a wait is a task asleep in the scheduler, which a lock of that structure can be too; the
  fault of a deadlock (8.3) names every wait, whatever it waits for; and `atomic` already refuses a wait in its body
  (above), the rule that its access will need ([architecture.md](architecture.md) 14).

### 8.2 Stopping a run

Besides its normal end, a run stops in one of three ways: Stop, planned by the program; Abort,
requested from outside; a fault, found by the runtime.

- **Stop, planned by the program.** The program reads a panel element, a `switch` when several
  loops must stop (section 10), and its loops end on it: `stop = ui.get(stop_switch, after: …)`,
  then `until stop`, or `halt = core.or(done, stop)` and `until halt`. After the press, what runs is what the diagram
  says: the loops end their iteration and exit, the nodes downstream run, `visa.close` closes the
  sessions, a supply is switched off if the program does it. The run ends normally, with or
  without an error on `err`. A user presses Stop on the panel; an agent, the CLI or a test sets it
  by a command (Q-20). This is the only clean stop: a program that must leave its bench in a safe
  state does it in its diagram, on Stop. A `for` stops on Stop with an `until` (6.2, Q-22).
  A loop can also wait for the press in an `events` structure rather than read it (6.5), and tell the other
  loops by a notifier (8.3): the shutdown of several loops that talk to each other is written in the diagram as the
  rest is.
- **Abort, the last resort of the runtime.** Requested from outside: Ctrl-C on the CLI, an MCP
  command, a time limit on the run. No node starts any more, `always` nodes included: an abort has
  no exception and runs nothing of the diagram. Waits (`time.wait`, the wait for the lock of an `atomic` function,
  8.1, and the waits on a queue, a notifier or an `events`, 8.3) end at once, and the locks the run holds
  are released with it. A native call in
  progress ends or reaches its own timeout; one that has none, or still runs after a grace period
  of the runtime, is abandoned and its resource is reported as leaked. The grace period counts on the
  clock of the run, simulated in deterministic mode, so that an abort by a time limit replays exactly:
  the run ends when the last call in progress ends, or when the grace period ends if one is abandoned.
  The runtime then releases the other resources the run opened, each through its library (each transport
  of `visa`, `net`, `serial` or `visa.sim`, releases what it opened), without running a node. The run
  ends with an `aborted` status, the time of the abort and where each loop was, and no output: the
  function did not finish. The report warns that the instruments are in an unknown state: closing
  a session does not switch a supply off.
- **A fault, found by the runtime.** A fault is not an `error` value that a wire carries: it is a
  failure of the run itself, such as a limit reached (below), a value the runtime cannot represent,
  or a bug of the runtime, such as calls that wait for the lock of an `atomic` function (8.1) in deterministic mode
  with no other task ready or asleep; a deadlock of the program in deterministic mode (8.3). It stops the
  run like an abort: no node starts any more, the resources are released, no output is reported. The report gives the
  `fault` status, a code and the node where it happened.

**Limits.** The depth of calls is always limited, to protect the stack: a function may call itself
(with a warning at edit time), and a run that goes too deep ends with a fault. So is the memory that
the values of a run hold at once: a run that would pass it ends with a fault, rather than the process
running out of memory, in real time too. By default, the number of iterations of a `loop`, of nodes
executed and of the bytes of the values the nodes make, in all, is limited only in deterministic mode (a `for` ends with
its array): there it protects a test or an agent from a program that never ends, including one whose simulated clock no
longer advances, or that copies a large array at each iteration. A value changed in place makes nothing (D-11). For the
same reason a deterministic run is limited in real time, since a computation does not advance the
simulated clock; that limit alone depends on the speed of the machine. In real time a loop runs as long as
the program says, for days on a bench, unless the run is given a limit. The clock of a run has an end, far
beyond any run, and a wait that would pass it is a fault. The values of the limits are those of `run`
([cli.md](cli.md), section 6.2). **A number that its type cannot hold**, where no `err` can say it, is a fault too (Q-25):
an integer that overflows (`core.add` of two `i32` past 2^31, `core.neg` of a `u8`, `array.sum`), `core.to_i32` and
`core.round_to_i32` of `nan` or of a value beyond the `i32`, a `duration` that is not finite or does not fit
(3.1), and the empty separator of `string.split`. A silent value there would be a wrong measurement that looks right; a
program that counts past 2^31 takes an `i64`. `core.div` of integers cannot be one, since it gives an `f64` (3.4);
`core.quotient` and `core.remainder` by 0, `core.quotient` of the lowest value of a signed type by −1, and a
negative count of `core.shl` or `core.shr` are (appendix A.1).

**Status of a run**, in every report (CLI, MCP, IDE): `ok`; `error` when the `err` output of the
top-level function holds an error (7.5); `aborted`; `fault`.

Stop matches the Boolean that a LabVIEW program reads to end its loops, and Abort the Abort
Execution button of the LabVIEW toolbar, which runs no cleanup of the diagram either. In
deterministic mode, a press of Stop (Q-20) and a time limit are dated on the simulated clock, so a
test replays them exactly.

**Panel elements belong to their call** (10): a loop in a subfunction does not see the
`stop_switch` of its caller, and must receive what it needs to stop. The caller can pass its element to the
subfunction, as a parameter of kind element (10.1, Q-24); a condition that the subfunction computes is another way.

### 8.3 Communication between loops

Loops that run side by side, an acquisition, an HMI and a log, talk through two channels: a **queue** hands each value to one reader, in order, and a **notifier** gives every reader its last
value. Both are made by a node and passed on wires to each loop that uses them, never found by a name, and both live
as long as the run. A loop that must wait for the operator or for another loop does it in an `events` structure (6.5).

```text
labcraft 1

use core
use errors
use queue
use time

/// Makes `count` values in one loop and adds them up in another, through a queue.
fn two_loops(count: i32, period: duration) -> (total: f64[V], err: error) {
    readings, e0 = queue.new<f64[V]>(capacity: 100)
    e1 = for i in 0..count, carry e = e0 {
        v = core.with_unit(i, [V])
        e2 = queue.enqueue(readings, v, timeout: 1 s, err: e)
        e3 = time.wait(period, err: e2)
        next e = e3
    }
    e4 = queue.close(readings, err: e1)
    total, e5 = loop carry acc = 0 V, carry e = none {
        v, e6 = queue.dequeue(readings)
        s = core.add(acc, v)
        done, kept, e7 = handle e6 {
            ok => yield (false, s, none)
            queue.closed => yield (true, acc, none)
            _(x) => yield (true, acc, x)
        }
        next acc = kept
        next e = e7
        until done
    }
    err = errors.merge(e4, e5)
}
```

The producer closes the queue when it ends, by an error or not (`queue.close` runs anyway, A.5); the consumer takes
every value already queued, then `queue.closed`, and ends: nothing is lost, and nothing waits for ever.

**Queues.** The signatures are in appendix A.5.

- **Made with its type and its capacity.** `queue.new<f64[V]>(capacity: 100)` makes an empty queue that holds at most
  100 values of `f64[V]`. The type is a type argument (3.5), written on the block (visual notation 3.2); without it,
  what the line binds gives it (3.5), and otherwise it is `LC3019`. The capacity is required, from 1 to 2^31−1; below,
  `queue.new` fails with `queue.invalid_capacity` and gives an invalid handle. A queue is bounded so that a producer
  faster than its consumer waits rather than fills the memory.
- **`queue.enqueue`** puts a value at the end. When the queue is full it waits for room, at most its `timeout:`, then
  fails with `queue.timeout`, the value not put. **`queue.dequeue`** takes the first value. When the queue is empty it
  waits for one, at most its `timeout:`, then fails with `queue.timeout`, its value the default of `T` (7.2). A
  `timeout:` left unwired waits without bound, until the queue is closed or the run is aborted; one of 0 or below does
  not wait. No value of a `duration` says "without bound" (a wait past the end of the clock is `LC8007`), so a function
  that wraps `queue.dequeue` and must wait without bound leaves the `timeout:` of its call unwired: a known limit,
  which a default `= …` of the user's own signatures would lift later. A value put at a time is there for a `queue.dequeue` at that time: one that waited takes it at that time.
- **`queue.close`** says that nothing more comes (a clean stop). It is marked
  `always`, so it runs after an error too, as `visa.close` does (7.2): a producer that fails still closes its queue,
  and its consumer does not wait for ever. After it, `queue.enqueue` fails at once with
  `queue.closed`, and so does one that was waiting for room; `queue.dequeue` still takes each value already there, in
  order, then fails with `queue.closed`, and so does each one that was waiting. Closing a closed queue does nothing.
- **Several readers or writers.** Each value goes to one `queue.dequeue`. Among the calls that wait, the value, or the
  room, goes to the one that has waited the longest, then the first in the global order (8) among those that started to
  wait at one time: the rule of the locks of 8.1, so that a replay is exact.
- **A value in a queue** is a copy by meaning, as on a wire (D-11): changing what was put changes nothing in the
  queue. What a queue holds counts in the memory of the run (`LC8005`), and so does each queue, 256 bytes,
  as a region does; its capacity reserves nothing. When the run ends, its queues go with it; the report
  lists those that were never closed ([commands.md](commands.md) 7).
- **What is left out**: a queue that drops its oldest value rather than wait, a queue found by its name, a reply
  to a request (`reply<T>`, which a queue of capacity 1 does today), the library of actors, which needs the generics
  of the user (a later release).

**Notifiers.**

- **`notifier.new(initial: 5 V)`** makes a notifier that holds `5 V`. Its type is that of `initial:`, or a type
  argument (`notifier.new<f64[V]>(initial: 5 V)`). `initial:` is required: a notifier always holds a value.
- **`notifier.send`** replaces the value and wakes each `notifier.wait` and each `events` that waits on it. It never
  waits.
- **`notifier.latest`** gives the value it holds now, without waiting, and never fails: an acquisition reads its set
  point at each iteration this way.
- **`notifier.wait`** gives a value that this node has not seen yet. Each `notifier.wait` node remembers, in each call
  of its function and, in a `for parallel`, in each iteration, the last `notifier.send` it received from the notifier
  on its input, with no carry to draw; at its first run it has seen `initial:` and no send, and so it has when its input
  is another notifier than the last time. So it gives at once the last value sent since
  it last ran, or waits for the next send, at most its `timeout:`, then fails with `notifier.timeout` and gives the value
  the notifier holds. The values sent between two runs of the node are not seen: a notifier holds its last value, never
  a list. An arm of an `events` on a notifier remembers the same way, per structure (6.5).
- **Stopping by a notifier.** A `notifier<bool>` that starts `false` stops loops that do not share an element (Q-24):
  they read it with `notifier.latest`, or wait on it in an `events`, and stop when it is `true`.
- An invalid notifier (7.2) fails each call with `core.invalid_notifier`, but `notifier.latest`, which gives the default
  value of `T`; an arm of an `events` on one never runs.
- **A notifier in memory** counts 256 bytes, as a queue does, and the value it holds (`LC8005`).
- **Two queues, or two notifiers, compare** by what they designate, as two values of an opaque type do (`core.eq`): the
  same queue, wherever its handle went, is equal to itself; two invalid handles are equal.

**Waits and deadlocks** (point out, forbid only what the language promised).

- **A wait** on a queue, a notifier or an `events` is a task asleep in the scheduler, as a wait for a lock is (8.1):
  the other loops go on, and nothing depends on a thread, so the same runs in WASM (D-22). A timeout is a wake-up on the
  clock of the run.
- **`atomic` waits for no other loop** (8.1, `LC4010`): the one place where a wait is refused, since `atomic` promised
  no deadlock.
- **A queue read without a timeout that nothing closes** gives a warning (`LC4108`): a queue made by `queue.new` in a
  function, read there by a `queue.dequeue` with no `timeout:`, that no `queue.close` of that function receives and
  that no call of a function written in LabCraft receives (which could close it), and that no `queue.enqueue` nor
  `notifier.send` sends as a value (the queue of a reply, which who receives it can close). Once per queue, on the
  first such `queue.dequeue` in the order of the text; its fixes add a `queue.close` after the producer, or a `timeout:`.
- **A deadlock in deterministic mode is a fault** (`LC8010`): when no task is ready, none is asleep (a `time.wait`, a
  timeout, a native call in progress) and no setting of the run is still to come, while tasks wait on a queue, a
  notifier, an `events` or a lock, nothing can wake them. The fault names each loop that waits, its function and its
  node, and what it waits for: the queue and whether it is empty or full, the notifier, the sources of the `events`,
  the lock. A wait for a lock alone stays `LC8004`, a bug of the runtime (8.1).
- **In real time a deadlock is not a fault**, since a gesture can still come: only the `--timeout` of the run or an
  abort ends it, and the report of the abort names each wait ([commands.md](commands.md) 7).
- **Nothing else is refused**: a cycle of queues with timeouts, a loop that waits on a notifier that nothing sends, are
  the program's, and the trace says who waited for what.

## 9. What is implemented

This section says what of this document is implemented today and what is still to come; the [roadmap](roadmap.md) points
to it.

**Language.** Everything this document describes is implemented, except:

| Part | Milestone |
|---|---|
| Generic functions and types written by the user (3.5); the built-in primitives are generic | M2 |
| Running external functions (4.1), except `extern rust`, which runs; they are all read and checked | M8 |
| The containers of the panel (11.5), a property of an element changed by the program, the kinds of a library | M3 |
| `ref<T>` and its access structure (8.1, Q-19) | M2 |
| The commands that write a manifest (4.2, 4.3) | M2 |
| A library taken from a git address or a registry, by version, with a lock file (4.3, D-25) | M11 |
| Maps and sets (6.4) | M2 |
| Timed loops, cyclic tasks (6.4) | Horizon 2 |

**Manifests** (1, D-25): the libraries shipped with LabCraft declare their categories, `always` and `atomic`
functions (8.1), resources and dependencies (`scpi` uses `visa`); a user library its `always` and `atomic` functions and
resources ([cli.md](cli.md) 3), and its `[mask]` (11.3).

**Libraries.**

| Library | Content |
|---|---|
| `core` | arithmetic, comparisons, logic, `select`, conversions, units, `call` (function references, section 4); bitwise `and`, `or`, `xor`, `not` on integers, shifts (`shl`, `shr`), integer division (`quotient`, `remainder`) |
| `bytes` | length, slices, concatenation; from and to `[u8]` and UTF-8 text; integers and `f32` read at a position and written, in big or little endian |
| `string` | `concat` (variadic), `join`, `format` (5.4), `split`, number parsing (`to_f64`, `to_i32`) |
| `array` | size, index (`len`, `get`, `set`), subarray (`slice`), construction (`push`, `concat`, `repeat`, `ramp`), order (`sort`, `reverse`), rows (`from_rows`, `to_rows`), `sum` |
| `errors` | `merge`, error creation (`make`, `raise_if`), `clear`, which removes an error from the error wire (7.2) |
| `visa` | `open`, `close`, `write`, `read`, `query` (text). Shipped in `libs/visa`, with its simulator: the `SIM::` resources answer as the instruments described in TOML files (D-17). Real instruments over TCP (`::SOCKET`) and serial (`ASRL`), a simulated instrument by its real name; `read_bytes`, `write_bytes`, `set_serial`. Written in LabCraft over `net`, `serial` and `visa.sim` (the simulator, its part in Rust), names resolved by `visa.resolve` ([io.md](io.md), [libs/visa/README.md](../libs/visa/README.md)) |
| `scpi` | `query_f64`, `check_errors` (`SYST:ERR?`). Written in LabCraft over `visa`, shipped in `libs/scpi`. `query_i32`, `wait_complete` (`*OPC?`), `event_status` (`*ESR?`), `status_byte` (`*STB?`), `query_block` (a binary block `#…`) |
| `net`, `serial`, `file` | TCP and UDP, serial ports, files and folders: native, shipped in `libs/`, with the consent of [io.md](io.md) 4 |
| `csv` | `start`, `append_row`, `read`, `row`: a header and rows of texts in CSV files, quoted as RFC 4180 says. Written in LabCraft over `file`, shipped in `libs/csv` ([libs/csv/README.md](../libs/csv/README.md)) |
| `console` | `write_line`: the text output of a program, shown where each host shows it ([io.md](io.md) 5) |
| `time` | `now`, `wait`, `elapsed` |
| `ui` | `get`, `set`: panel elements read and written live (section 10) |
| `queue`, `notifier` | Channels between loops (8.3, A.5): `new`, `enqueue`, `dequeue`, `close`; `new`, `send`, `latest`, `wait` |

Still to come: `config`, reading a configuration file into a declared type (Q-15), in the theme Libraries, with
the generics of M2.

`visa`, `scpi`, `net`, `serial`, `file`, `csv` and `console` are not part of the language (section 1): they are libraries shipped with
LabCraft, outside the crates of the tool ([roadmap](roadmap.md)). `bytes` is a primitive, like `string`, added after
M0, so it ranks after the folders of a project ([cli.md](cli.md) 3, rule 1); so do `queue` and `notifier`, primitives
too (14.1, new words). The signatures of the functions
this document uses are in appendix A.

## 10. Panel (`panel` section)

The model is fixed from v0, because it affects semantics: a loop that reads a Stop button, a graph updated at each
iteration.

The section lists the elements and their kind: `control resource: text_box`,
`indicator verdict: led`, `indicator voltage: numeric(format: ".3")`. Their place on the panel is in the `layout`
section (11.5). The kinds are `button`, `switch`, `numeric`, `text_box`, `led`, `chart`, `graph`,
`dropdown` and `error`. Another kind gives a warning (`LC5003`): the element works, and the panel draws it as a plain box
with its name and its value; its arguments other than `default:` are not judged, since a later release or a library may
give the kind some.

**The kinds.** Each kind says the types it shows, whether it can be a control, an indicator or both, and the arguments
it takes. An element of a kind in a direction the kind does not take is an error (`LC5020`).

| Kind | Shows | Control | Indicator | Arguments, besides `default:` and `label:` |
|---|---|---|---|---|
| `numeric` | a number, with or without a unit, a complex number, a `duration` | yes | yes | `format:` |
| `text_box` | a `string` | yes | yes | |
| `button` | a `bool` | yes | no | `mode:` |
| `switch` | a `bool` | yes | yes | |
| `dropdown` | an enumeration whose variants hold no values, by the name of the variant | yes | yes | |
| `led` | a `bool` or an enumeration, by the name of the variant | no | yes | |
| `chart` | a number, which it adds to its history, an array of numbers (`[f64]`, `[f64; 2]`, not `[[f64]]`), a `waveform` | no | yes | `history:` |
| `graph` | the points of curves over one x (below) | no | yes | |
| `error` | an `error`: `none`, or its category, its code and its message (7.1) | no | yes | |

A `chart` draws values over time: each value set is added to its history, which keeps its last `history:` points (500
by default), and an array adds its values in order, one row of a `[f64; 2]` per curve. A `graph` draws curves over one
x, all set at once: a struct whose fields are arrays of numbers, the first field the x of the points and each other a
curve, the name of the first field and its unit under the curves and those of the others in a legend; or a `[f64; 2]`,
its first row the x and each other row a curve. A curve longer or shorter than the x is drawn on the points they share.

**The arguments.** `default:` (below) and `mode:` (of a `button`) change what the program reads, so `check` judges them,
and a mistake there is an error. The others say how the element looks, which is the choice of the developer, and a run
never depends on them: `label:`, the text shown with the element (its name by default); `format:` of a `numeric`, the
format of a field of `string.format` (5.4), such as `".3"` or `".2 mV"`, with no brace; `history:` of a `chart`, an integer from 1 to
100,000. An argument that the kind does not take, or a value that it cannot show (a unit of another dimension in
`format:`), gives a warning (`LC5021`), and the element is drawn as if it were not written. The kinds and their arguments
are one table, which `check`, the runtime and the panel read; a later release adds kinds and arguments without changing
what an element already written means.

**The type of an element.** An element has one type, which the first of these gives:

1. The input or the output of its name; of both, a `control` the input and an `indicator` the output.
2. Its kind, when that kind holds one type: `bool` for a `button` or a `switch`, `string` for a `text_box`, `error` for an
   `error`.
3. Its `default:`, with its own type (3.4).
4. The element parameter it is passed to (10.1): the `T` of `name: element T`; of several, the first in
   the order of the text, and the others must be the same type (`LC5024`).

A wire written to such an element converts to that type as on a terminal (3.3, 3.4): `default: 1 V` says volts, and wires of
`f64[V]` and `f64[mV]` both go there. With `default: 0.5`, a wire that has a unit is an error on the default, and `0.5 V` says what
is meant; with `default: 0`, so is a wire of `f32` or `f64`, and `0.0` says what is meant. `ui.get` and `ui.set` give the type of the
element.

**An element that the diagram reads says its type** in one of these four ways: a `ui.get` on any other is an error on the element (`LC5010`),
since a value is read before anything is written. So an accumulator, which reads an element and writes back what it computes, has a
`default:`.

An element that the diagram never reads takes its type from what its `ui.set` nodes write, and each of them gives what it was given.
The diagram has no order, so none comes first: wires of different types are an error on the element, `f64[V]` and `f64[mV]` included,
since nothing says which unit it shows. The developer converts one of them, or gives a `default:`. A constant takes the type of the
wires, as on a terminal (3.4, 3.5); with no wire, constants have their own type and must agree. With no `ui.set`, and passed to no element parameter, it is an error on
the element. A kind that the table does not hold takes any type, and with none of these its type stays unknown, with only the warning about the
kind. A type written on a call, `ui.get<T>`, is checked against a type that the element says, and does not give it one. On an element
that its wires give a type to, it is the type of that value, as on a generic primitive (3.5).

Each kind shows the types of the table above. A kind that does not show the type of the input or the output of its name is
an error on the element; a wire that it refuses is an error on that wire, and a `default:` an error on the default. A kind
that holds one type (`button`, `switch`, `text_box`, `error`) gives it to the element (rule 2).

**One element, one name.** An element holds its whole value, whatever its type: `ui.set(limits, value)` writes the struct, and
`ui.set(limits.high, x)` is refused. A field is read after `ui.get`, as on any wire. An array or a struct goes through the same rules. Two values that live apart are two
elements, and what arranges them on the panel (tabs, groups) goes in the `layout` section, with no effect on the program.

**At the call terminals.** An element that has the name of an input of the function is a control:
its value is read once, at the start of the call, like any input. An element that has the name of
an output is an indicator: it displays the output when it is produced, as soon as the node that gives it ends, or as the
call starts for an output that is an input or a constant, even though a caller receives it only when the call ends (8). From
then on, in every call of the function, a read of the element sees the output.

**Live.** During execution, the diagram reads and writes elements through two nodes of the `ui`
library:

- `value = ui.get(element, after: x)` reads the current value;
- `shown = ui.set(element, value)` writes it and returns the value, to order what follows
  (`after: shown`).

The first parameter of `ui.get` and `ui.set` is of kind *element*: it names a panel element, or an element parameter of
the function (10.1), even if an input or an output of the function has the same name (R-1).

In a loop, these nodes run at each iteration: this is how a Stop button is read or a graph is fed.
An element that is neither an input nor an output exists only live. `ui.get` has no `err` input:
when order matters, it goes through `after:` (5.3).

Two kinds of element hold a boolean that the user presses:

- a **`switch`** keeps its value until it is changed again, by the user, a command or `ui.set`. It
  is the element that stops several loops: each one reads it;
- a **`button`** says what its press is by its `mode:` (Q-30), one of three words:
  - `latched`, the default: a press stays true until its first read, then returns to false,
    so that it is not missed between two iterations;
  - `held`: true while it is held down, false once released; a read sees the button as it is at that moment, and a
    press shorter than the period of the loop can be missed;
  - `released`: a press counts when the button is released, and then stays true until its first read, as a latched
    press does; held down and not yet released, it reads false.

  A press of a `latched` or a `released` button is seen by one read only: two `ui.get` of the same button give a
  warning at edit time ("only one of these reads sees a press: use a switch"), once per button; two reads in different
  arms of a `match`, a `handle` or an `events` never run together and do not count. A `ui.get` of a button
  that an arm of `events` also names gives the same warning, since the press would be seen twice (6.5). A `mode:` that is not one of the three words, or
  `mode:` on another kind of the table, is an error (`LC5022`). A command presses and releases a button as the user
  does: `true` presses it, `false` releases it; a `latched` button has nothing to release, so `false` is refused there
  ([cli.md](cli.md) 6.4). A `ui.set` presses and releases it the same way, except that a `false` on a `latched` button
  is taken: it clears a press not read yet, so that a program can reset its button. Its `default: true` is its state
  when the call starts: held down for `held`, a press not read yet for `latched` and `released`.

These modes match three of the mechanical actions of a LabVIEW Boolean: latch when pressed (`latched`), latch when
released (`released`) and switch until released (`held`). A `switch` is the switch when pressed.

```text
labcraft 1

use core
use scpi
use time
use ui
use visa

/// Displays the voltage continuously until the operator presses Stop.
fn monitor(resource: string, period: f64[s] = 200 ms) -> (count: i32, err: error) {
    dmm, e1 = visa.open(resource, timeout: 2 s)
    count, e4 = loop carry n = 0, carry e = e1 {
        _, raw, e2 = scpi.query_f64(dmm, "MEAS:VOLT:DC?", err: e)
        e3 = time.wait(period, err: e2)
        volts = core.with_unit(raw, [V])
        shown = ui.set(live_voltage, volts)
        stop = ui.get(stop_button, after: shown)
        next e = e3
        next n = core.add(n, 1)
        until stop
    }
    #close: e5 = visa.close(dmm, err: e4)
    err = e5
}

panel {
    control resource: text_box
    control period: numeric
    control stop_button: button
    indicator count: numeric
    indicator live_voltage: chart(history: 500)
}
```

`resource` and `period` are read once; `count` is displayed at the end. `stop_button` and
`live_voltage` exist only live. To change the period along the way, it would be read with `ui.get`
in the loop.

**Without a user interface.** The panel state exists as soon as the function runs, displayed or
not: called as a subfunction, by the CLI, by MCP or by an agent. `ui.get` then returns the default
value of the element, or the one a command set during execution (an agent "presses" Stop). The
default value of an element is that of its type (7.2), unless its input has one in the signature, or the panel item gives one:
`control threshold: numeric(default: 0.5)`, a constant that an argument can hold (a number, a text, a boolean, a variant without
values, an array of those), written once. Only an element that exists
only live has a `default:`. An input has its default in its signature, or none: `default:` on one is an error, or it would be
optional on the panel and required for who calls the function. An output has none, since a value shown before it is produced
would read as a result. Writes by `ui.set` are recorded in the run trace. In
deterministic mode, values set by a command are dated on the simulated clock: a test replays
exactly the press of Stop at 5 s (command syntax: Q-20).

**Concurrency.** Reading an element is always safe; writing it from two unordered nodes gives a
warning (8.1).

**Events.** The `events` structure reacts to the changes of the same elements, without reading them in a
loop (6.5): a gesture or a command on a control is an event, a `ui.set` is not. Reading an element in a loop
stays one way among others.

### 10.1 An element passed to a subfunction

Panel elements belong to their call (8.2): a subfunction does not see the panel of its caller. A function receives an
element of its caller as a parameter of kind element, `name: element T` (Q-24): the caller names one of its own elements
there, and the subfunction reads it with `ui.get` and writes it with `ui.set`, as it would an element of its own. It is
the same element: a press that the subfunction reads is not seen again by the caller, and a value that the subfunction
sets is what the panel of the caller shows.

```text
labcraft 1

use core
use time
use ui

/// Counts the periods until the caller's `stop` is pressed, and shows the count on the caller's `shown`.
fn count_until_stop(
    period: duration,
    stop: element bool,
    shown: element i32,
    err: error = none,
) -> (count: i32, err: error) {
    count, err_out = loop carry n = 0, carry e = err {
        e1 = time.wait(period, err: e)
        m = core.add(n, 1)
        put = ui.set(shown, m, after: e1)
        halt = ui.get(stop, after: put)
        next e = e1
        next n = m
        until halt
    }
    err = err_out
}
```

The caller writes the name of its element as the argument, `n, e2 = count_until_stop(100 ms, stop: stop_button, shown:
progress, err: e1)`, where `stop_button` is a `button` of its panel and `progress` a `numeric` indicator.

- **The argument names an element** of the panel of the caller, or an element parameter of the caller, which passes it
  further down; the name designates the element even if a value has it (R-1). Anything else, a value, a literal, a
  field, is an error (`LC5023`), and a name that is neither an element nor a value `LC2010`.
- **The type is exactly `T`**, units included: the two functions read and write one value, so nothing converts between
  them. An element that says another type (rules 1 to 3 of 10) is an error (`LC5024`); one that says none takes `T`
  (rule 4).
- **Where it can be.** An element parameter has no default and is not variadic: the grammar has neither for it (14.2).
  An `extern` function has none, and a function that has one cannot be referenced as a value (section 4), since
  `core.call` has no element to give: each is an error (`LC5023`).
- **In the subfunction**, the parameter is not a value: `ui.get`, `ui.set` and the element parameters of the functions it
  calls name it, nothing else. No element of its own panel, and no value, has its name (`LC5001`, R-1).
- **The kind is that of the caller**: a `button` keeps its mode, a `chart` its history. The warnings on an element
  (`LC4103`, `LC4105`) count the nodes of one function.
- **Run directly**, by the CLI, MCP or the IDE, a function has no caller: each element parameter is then an element of its
  own that exists only live, with the default value of its type (7.2), set by `--set` and `run.set_element` as the other
  elements are; the panel draws no widget for it.
- **An element stays static**: it is not a value on a wire, so it is never put in an array or a struct,
  returned, or chosen by a `match`. Making it a value later would widen this rule without changing a program written
  under it.

On the diagram, the argument is a tag with the name of the element, wired to the terminal of the parameter (visual
notation 3.1).

An element passed down is one way among others to stop the loops of a subfunction: a condition that the subfunction
computes (a count, a time, a measure) is another; a `notifier<bool>`, a queue that its caller closes, or
an `events` on the element are others (8.3, 6.5). The
language gives these means side by side and imposes none of them.

## 11. Layout (`layout` section)

```text
fn measure(…) -> (…, err: error) { … }

layout {
    frame size (720, 240)
    output err at 120
    node #close at (580, 80)
    node dmm at (40, 80) view standard
    node reading at (220, 80)
    node verdict at (400, 80)
    wire reading -> verdict via (300, 80) (300, 120)
}
```

- **What the diagram shows, the file keeps.** Closing and reopening a function draws the same diagram:
  what the user arranges by hand (a node moved, a route, a frame resized, a terminal moved) is an entry of
  this section, and what has no entry is placed automatically, in the same way each time, with the same view state (tabs,
  folds, the views that a preference sets: visual notation 2.1). Apart from that view state, only a gesture in
  progress (a wire being drawn, a field being typed in) is not in the file: the editor never shows a placement
  or a wiring that the file cannot write.
- **Coordinates** are in canvas units: 1 unit = 1 logical pixel at 100% zoom, y pointing down (visual
  notation, section 2), from the origin of the frame that holds what they place: the frame of the
  function, of a loop, or of an arm (the place of an arm in its `match`, which has no box of its own: visual notation
  5.2). The origin is the top-left corner of the frame that the
  automatic placement draws when the section has no entry for that frame. A frame that grows up or to the
  left to hold what it holds keeps its origin, so a coordinate can be negative: moving a node above the
  frame rewrites the line of that node alone. `node x at (40, 80)` places the top-left corner of the node
  in its frame, so that a structure that moves moves what it holds, and its entries do not change; the
  points after `via` are waypoints of the route, in the frame of the wire.
- **A node with a `node … at` entry is fixed**; the others are placed automatically, around the fixed ones,
  from the file alone, and a small change of the file moves few of them (visual notation 2.1). Moving a node by hand
  writes the entry of that node alone. A node that an agent adds without a position is placed near its
  neighbours, without moving the others, and gets no entry until someone moves it.
- **`frame size (w, h)`** is the size of the frame of the function, and **`frame ys size (w, h)`** the size of
  the frame of a structure, which the entry designates as a `node` entry does (`frame #scan size (320, 200)`), set by
  hand (its right edge, its bottom edge or its corner, never its top or left edge, which would move the origin). `w`
  and `h` are measured from the origin of the frame, for a structure the corner that its `node … at` entry places:
  the frame spans from the origin to `(w, h)`, and further wherever its content needs, negative coordinates
  included, so a node moved above it leaves `frame size` as it is. The frame always holds what it holds: a size too
  small for its content is drawn as large as the content needs, and the editor never writes one. Without this
  entry, the size is automatic; surrounding the nodes selected with a structure writes none, and a structure drawn by its
  two corners (visual notation 2.7) writes the size drawn. A `match` or a `handle` unfolded
  gives the width to every arm and the height that its arms lack to its last one; in tabs, every arm takes the whole
  box. A `frame … size` entry on a node that is no structure names nothing (`LC5004`). The editor marks a frame of
  fixed size by its corner, and "Remove the fixed size" deletes the entry (visual notation 2.4).
- **`node k at (x, y) size (w, h)`** is also the size of a named constant (5.1) that is a text or an array of
  constants, enlarged by hand so that it reads whole (visual notation 2.7). `w` and `h` are above zero (`LC5005`), and a
  size needs the position before it. On another node, the size names nothing (`LC5004`). It says nothing of the value.
- **`input x at y`** and **`output x at y`** set the height of a terminal of the frame of the function, moved
  by hand along its edge: an input on the left edge, an output on the right one. `y` is where its wire
  meets the edge, in the coordinates of the frame. `input err` and `output err` name the two terminals of a
  name that is both an input and an output (R-2). The terminals without an entry keep their automatic
  place, in signature order, around those that have one; a fixed terminal can change that order. On one
  edge, the editor keeps 24 units between two terminals (visual notation 2.1); a file that places them
  closer draws them as written. A frame that grows keeps its terminals at their height.
- **`input total.k at y`** is the height of a **notch**, the square by which the outer value `k` enters the structure
  `total` (visual notation 5). `total` is designated as a `node` entry designates it (`input #calib.k at 48`), and `k`
  is a value that the frame around `total` sees. `y` is measured from the origin of the frame of `total`, as
  `frame total size` is. The notches without an entry keep their order, around those that have one; a file that places
  two closer than 24 draws them as written.
  - **When nothing in `total` reads `k`**, the entry makes the notch: a wire goes from `k` to it, and its terminal inside
    is hollow. The body does not say it and the program computes the same without it: `check` gives the warning `LC5026`,
    and the function runs.
  - **It counts as a reader for the frames around.** `input inner.k at 48`, with `inner` in the body of `total`, makes `k`
    enter `total` too, by a notch placed automatically, which `input total.k` can place.
  - **A value that is also the selector** of a `match` or a `handle`, or a notifier or a duration of an `events`, gets a
    notch of its own by this entry; what the arms read of it then comes from there.
  - **Each name of a value has its notch**, as in the body: with `m = k`, `input total.k` and `input total.m` place two, and
    a node of `total` that reads `m` leaves the notch of `k` one that nothing reads.
  - **It names an outer value only.** A carry and an `in` clause have no height of their own: `input total.sum` with
    `carry sum` is `LC5006`, also when a value `sum` exists outside, since the carry hides it (R-3).
  - `wire k -> total via …`, or `wire k -> total.k via …` when `k` enters `total` by another input too, is the route
    outside, whether or not something reads `k` inside.
  - In a `match`, a `handle` or an `events`, the height holds for the view in tabs. Unfolded, which gives the arms other
    heights, the notch is placed automatically (visual notation 5.2).
- **`output scaled.latest at y`** is the height of an **output** of a structure, the square by which `latest` leaves
  `scaled` on its right edge (visual notation 5). The structure is designated as a `node` entry designates it, and the
  output by the name that the line of the structure gives it: with `scaled, latest = for r in readings { … }`,
  `output scaled.scaled at 80` and `output scaled.latest at 152`. The name of the structure is always written, so that
  `output latest at 192`, a terminal of the function, never reads as the output of a structure. `y` is measured from the
  origin of the frame of the structure, as for a notch. The outputs without an entry keep their order, around those that
  have one; a file that places two closer than 24 draws them as written.
  - **A second name is not an output**: with `b = latest`, `output scaled.b` names nothing. Neither does an output that has no
    name, bound to `_` or to `next x`.
  - **A carry has no height of its own here**: its two squares are at one height, so `output total.sum` is `LC5006`, by the name
    of the carry as by that of the output that gives its last value. Another output that has the name of the carry is an
    output, and has its height.
  - **The error on the bottom line has none either**: in a `match`, a `handle` or an `events`, the first output of type
    `error` stays on the axis of the error chain (visual notation 2.1), and an entry for it is `LC5006`.
  - In a `match`, a `handle` or an `events`, the height holds for the view in tabs, as that of a notch does.
- Nodes are designated by their label (`#close`) if they have one, or by the name of their line
  (5.2): their first output that is neither `_` nor `next x`. A node that has no such output (all
  its outputs are `_` or `next x`, or a call statement) needs a label to be designated here. A named
  constant (5.1) is designated by its name. A line that gives a value a new name (`err = e3`, 5.1, R-4)
  designates nothing. A node or a wire has at most one entry.
- `wire a -> b` designates a wire by **the value it carries**, `a`, the name that the diagram writes on
  the wire, and **the node it goes to**, `b`, designated as above: `wire dmm2 -> #close` and
  `wire e2 -> #close` in `check_voltage` (section 12), `wire count -> mean` for
  `mean = core.div(total, count)`. A value is any name that a body binds: an input, a line, a carry, an
  `in` clause, a pattern; `x = y` gives the wire of `y` a second name. An order wire starts at its value,
  or at the label that `after:` names: `wire #settle -> second`. A node whose output has no name
  starts its wire at its label, which the IDE adds to keep a route: `wire #inc -> n.k` for
  `#inc: next k = core.add(k, 1)`. The start has no terminal: `wire raw.session -> …` names no wire.
- When `a` goes to `b` by several wires, `b.in` names the input: the name of a parameter of its
  signature (`wire x -> sq.b` for `sq = core.mul(x, x)`), a field of a construction, `after` for an order
  wire. On a structure, an input is named by its carry or its `in` clause, or by the name of the outer
  value that crosses its edge: `wire k -> total.sum` and `wire k -> total.k` for
  `total = for v in values, carry sum = k { … }` with `k` read inside. These names never meet, since a
  carry or a clause with the name of an outer value hides it (R-3). Each name of a value enters by a wire of its
  own, as it has its notch: with `m = k` and both read inside, `wire k -> total.k` and `wire k -> total.m`, which is
  `wire m -> total.m` too, have each their route, and `wire k -> total` is ambiguous. A name that nothing reads inside
  is another name of the wire that enters: `wire k -> total.k` is that of `m` when `m` alone is read, unless an entry
  names it by `m`; the entry by `k` then names no wire (`LC5006`). Some inputs have no name: the
  selector of a `match` or a `handle`, a value of a variant, an element of an array, and inside,
  `until`, `collect`, `last` and `yield`. With several wires, an entry without a terminal designates the one
  that reaches an input without a name.
- **An input without a name is numbered**, from 0, as the editing commands name it
  ([commands.md](commands.md), 9.2): after the node, by its place among the inputs without a name of that node, for
  an element of an array or a value of a variant (`wire x -> k.1` for `k = [y, x]`); after its parameter, by its
  place in it, for a value of a variadic parameter (`wire e -> e3.errs.1` for `e3 = errors.merge(e1, e)`). The selector
  of a `match` or a `handle` is input 0: `wire c -> m.0` designates its wire, even when an arm yields `c` as it is. So each
  of two wires of one value to one node has its own route: `wire x -> k.0` and `wire x -> k.1` for `k = [x, x]`. A
  number past the inputs of the node designates nothing (`LC5004`), one too large to count as well (read, and
  written by `fmt`, as 4294967295), and an entry without the number for a wire that an entry with it also designates
  makes two entries for one wire (`LC5007`). `wire stop -> n` is the
  part inside, from the notch to `until`, and `wire stop -> n.stop` the part outside, for
  `n = loop … { … until stop }`. The outputs of a structure need no name: each is a value of its own
  (`total`, `count`).
- **A value that is also the selector** enters the structure by the selector, which serves as its
  notch: `match c { … }` with `c` read in an arm draws one wire of `c` outside. `wire c -> y.c` gives
  it a notch of its own, as the developer draws it; without that entry, it goes by the selector. An
  agent, which never writes this section in its text, gets the path by the selector.
- **A wire that enters a structure has one entry per frame**, each with its own route: outside, from
  the value to the structure that holds its reader (`wire k -> flight_time` in `projectile`), and
  inside, from the notch on the edge to the node that reads it (`wire k -> ks`). Inside, the value
  keeps its name. Several readers inside share the outer part. From inside, a wire to `next`, `until`,
  `collect`, `last` or `yield` ends at the structure itself, `next x` at its input `x`.
- An input or an output of the function is a terminal of its frame, not a node (visual notation,
  section 2). An input is a value, so a `wire` entry can start there, and it can end at an output:
  `wire e3 -> err`. A name that is both a node and an output designates the one that the value goes
  to. A `node` entry cannot name an input or an output, and gets the warning below: `input` and
  `output` place them. An `input` entry names an input of the function, an `output` entry an output, and with the name of a
  structure before (`input total.k`, `output scaled.latest`) a notch or an output of that structure.
- An entry designates the wires that match it. None is a warning: `LC5004` when a name designates
  nothing (no such value, node or input), `LC5006` when both exist and no wire joins them. Several
  are a warning too (`LC5006`), and naming the input settles it, except in four cases that keep an
  automatic route in v0: the `yield` of a value that is also the selector, one value yielded by two
  arms, one value given to several of the `until`, `collect` and `last` of one loop, or twice to one
  `yield` (`check` gives no warning there yet), and `next s = s0` when `s0` also gives `s` its first
  value. One value
  that reaches a node twice through inputs without a name (`[x, x]`, a variadic parameter) counts as
  one wire for an entry that does not number its place (above). Two entries for one wire, one terminal, one notch, one output of a structure or the frame are an error (`LC5007`).
- An `input` entry of a notch is `LC5004` when the structure or the value does not exist, and `LC5006` when both exist and
  the value cannot enter: the frame around does not see it, every body of the structure hides its name, it depends on what
  the structure gives, the notches of the entries before this one included (`input a.b` and `input b.a`), or the name of the
  structure is that of nodes of several bodies.
- An `output` entry of a structure is `LC5004` when no structure has that name or its line gives no output of that name, and
  `LC5006` when the output has no height of its own (a carry, the error on the bottom line) or the name of the structure is
  that of nodes of several bodies.
- Wires without a route are routed automatically.
- **An open wire** is a wire that the user left unfinished, `?` in the place of the node it goes to and its end
  after `at`: `wire value -> ? via (110, 56) (110, 96) at (220, 96)`. It starts at a value, named without a terminal,
  never at a label; its points and its end are in the frame of the body that binds the value. It joins nothing, so the
  body does not say it and the program computes the same without it; it is an error all the same (`LC5025`), as a hole
  is (5.1), so that a function does not run half drawn. A value can have several, each with its own end: two with the
  same end are `LC5007`. A name that several bodies bind is ambiguous (`LC5006`), and the wire is the same error. `fmt`
  keeps the entry while the function binds its value.
- **View of a node**: compact by default, standard on request (visual notation, section 3).
  `view standard` or `view compact` sets the view of a node, alone or after its position. The IDE
  preference "everything in standard" is not in the file.
- Section missing or incomplete: the IDE places the missing nodes. An agent never writes this
  section in a text it writes; the editing commands write it, whoever calls them (rename, arrange:
  [commands.md](commands.md), section 9).
- **A node is known by its name**, never by an identifier hidden in the file (Q-10): the editor names
  every node it places (visual notation, N-14). Renaming a value updates the section (IDE and CLI
  command), its `node` line and its `wire` lines included. Its breakpoints and probes (M5) follow it too.
- **A rename made in the text**, by an agent or by hand, is recognized when LabCraft writes the text
  (`file.write`, the `Text` panel) or sees it written while a session follows the project (the IDE, or
  `labcraft-cli mcp`: commands.md 9.1). A name that a line of the function no longer binds, and a name that
  another line binds instead, are one node when the two lines are the same once the renames of that write are
  applied: the same function called, constant or kind of structure, the same inputs from the same values, the
  same patterns, in the same body (that of the function, or the same body of a structure that is the same
  itself). Who reads the value does not count, so a rename typed by hand, its line first and its readers after,
  keeps the node, and so does a rename written with a new reader. The entries that named the old name take the
  new one, in their place in the text, and nothing else of the file changes: the `node` line, the `wire` lines
  that start or end there, and the `wire` lines that name an input of a structure by a carry or an `in` clause
  that was renamed; a label, a carry, an `in` clause and a pattern are recognized the same way. That rewrite is
  part of the step of the write, undone with it. These renames are not
  recognized, and their entries follow the rule below: a line that changes besides its names, a name that two
  lines could have taken (nothing is guessed), a rename to a name that already has entries in the text (they
  win), an input or an output of the function (`signature.rename` renames it, with its callers), a rename made
  while no session follows the project, and names passed from line to line, where a name stays bound (`a` and `b`
  exchanged, or `a` becoming `b` and `b` becoming `c`): its entries stay with it, so the nodes exchange their places.
- An entry that names a node that does not exist, for example after a rename that was not recognized, gives a
  warning at edit time; `fmt` removes it, unless a body of the function cannot be ordered (5.2) or a comment is
  attached to the entry. `fmt` reads one file, so it keeps the name of any line whose value is more than
  one plain name: `k = Verdict.Pass` can be placed while `k = step.low` reads a field and draws no node, and `check`
  tells them apart. `fmt` keeps a `node` entry that names a node, an input or an output of the
  function, and a `wire` entry that starts at a name that the function binds or a label, with no
  terminal, and ends at a node, an input or an output; `check` judges it, whatever its kind or direction. A name defined in
  several bodies (two arms) is ambiguous for a `node` entry, and gives a warning: use a label. For a
  `wire` entry, only the bodies where a wire joins it to `b` count.
- Coordinates are integers between -1,000,000 and 1,000,000; a value outside
  is an error at edit time.

### 11.1 Icon (`icon` section)

The icon of a function is displayed in the compact view of each of its calls. It lives in the file
of the function, after `layout`: copying, renaming or moving the function carries its icon along.
File `check_voltage.lcf`, at the end:

```text
icon 32 {
    rect (2, 4) (30, 28) radius 4
    path "M7 21 A9 9 0 0 1 25 21"
    line (16, 21) (21, 13)
    text "V" at (16, 27) size 6
}
```

- **Grid**: `icon 32` gives the size of the grid, 32 × 32, origin at the top left, y pointing
  down, like the canvas. `icon 48 32` gives a grid that is not square, its width then its height, so that an icon can
  take the shape of the room that its block leaves it (#580). Each side is an integer from 8 to 256, written in decimal digits, as the
  header is written `1` (`32`, not `032`; `0x20` and `32.0` do not read). A square grid is written with one number: `icon 32 32` is
  read, and written `icon 32` (5.2). The block draws the whole grid, scaled to fit the room it has and centred (visual
  notation 3.2).
- **Shapes**: `rect` (two corners, optional radius), `circle` (center, radius), `line`, `path` (SVG
  path syntax: `M L H V C S Q T A Z`, absolute or relative), `text` (`at`: middle of the baseline), set in the font of the visual notation, Hack, at its `size`
  (notation 2.3), 10 when it is not written.
  The stroke is 1.5 units of the grid wide, with round ends and joins, unless `width` gives the shape its own, from
  0.25 to 8 units: a stroke outside them is a warning
  (`LC5019`), drawn at the nearest bound. Like every number of the icon, it scales with the icon (`width 4` is 2 on an
  icon of a grid of 32 drawn 16 units wide); on a `text`, which has no stroke, it changes nothing. `fill` fills the shape. Numbers are decimals without a unit;
  a radius or a size is above zero. The radius of a `rect` larger than half a side is reduced to it,
  as in SVG.
- **Leaving the grid** is a warning: what a shape draws, stroke aside, goes below 0, past the width of the grid
  across or past its height down (above 32 on `icon 32`, a shape at x 50 on `icon 48 32`); a grid that is not valid
  (`LC5008`) leaves no grid to judge them against. A
  curve or an arc counts by what it draws, not by its control points; a circle by its center and
  radius; a text by its box: as wide as its cells (notation 2.3) times 1233/2048 of its `size`,
  centered on `at`, from 1493/2048 of its `size` above the baseline (the top of the capitals) to
  483/2048 below it.
- **Size**: at most 256 shapes, and for all the `path` strings together 4 096 segments (`M`, each line, curve or
  arc, `Z`) and 64 KiB; past any of them, `LC5008`. A larger grid draws no more, and these bounds keep what drawing it
  costs small, whatever its grid, from whatever library it comes.
- **An icon that is not valid gives way to the label**: one with an `LC5008`, or past the bounds above, is not drawn
  at any call, which shows the short label instead. A library that is not checked (a `use` found in a `--lib-path` or
  shipped with LabCraft) is judged by the same rules when it is drawn, without a diagnostic.
- **Color**: monochrome, the ink color of the theme and of the node state (skipped, failed).
  `accent` gives a shape an accent color, designated by a theme token (`accent wire.error`), never
  by a value: a token of the visual notation, section 8, whose parts are names (`frame.fill.1` is not
  one), but `select.stroke` and `node.active`, the colours of what the viewer selects and of what runs, which would
  make the icon seem selected or running. Nor the tokens of color by type (`type.number`…, visual notation 4.3), which
  `type`, a reserved word, keeps out: they are the reader's colours of the editor, which an export does not define.
- **No script, no link, no image**: the notation can neither run nor load anything. An icon coming
  from a third-party package can be drawn safely. The IDE imports and exports SVG (commands
  `icon.import`, `icon.export`) for drawing in a drawing program.
- **Without an `icon` section**, the compact view displays a short label derived from the name.
- **Reading by an agent**: by default the CLI and the MCP server render a function without its
  `layout` and `icon` sections, which say nothing about execution; an agent asks for them if it
  needs them. An agent writes an icon only on request.

### 11.2 Terminals of the block (`terminals` section)

The author of a function chooses where the terminals of its compact block go (visual notation 3.2, N-15): a
configuration that enters from the top, an input alone in the middle, a pair kept apart. The choice lives in the file
of the function, after `layout` and before `icon`, so that every call to it looks the same on every screen and in
every export; never on one node, nor in a preference of the IDE. File `smooth.lcf`, for
`fn smooth(config: Filter, x: f64[V], err: error = none) -> (y: f64[V], err: error)`, at the end:

```text
terminals {
    top 5
    left 3
    top 3 config
    left middle x
    color "#2F6F9F"
}
```

- **Places.** The block has a grid of places, 8 apart, on every block of every library, so that two blocks in a row
  join by a straight wire. The pitch is a constant of the notation, never a value of the style, since the section
  counts in places. `top N` gives the top side `N` places and the block a width of (N + 1) × 8; `left N` gives the
  left side `N` places and the block a height of (N + 1) × 8 (`top 5`, `left 3`: 48 × 32). The right side has as
  many places as the left, and the bottom side as many as the top: there is no `bottom N` line (#254). A place is
  counted from 1, from the top on the left and right sides, from the left on the top and bottom sides. A size is
  between 1 and 64 on the top side, and between 0 and 64 on the left: `top 1` leaves the top side only
  the place of `after:`, and `left 0` gives the left and right sides no place, for a block whose terminals are all on
  its top and bottom sides (`top 5`, `left 0`: 48 × 8), which grows as any other when a terminal has no place; a block
  is 16 × 8 at the least. The center of a small block, and its band, fit
  as visual notation 3.2 says, and whether a small block still reads is the choice of its author, as for an outline
  (11.4). A size outside its range is drawn at the nearest bound. Without `top`, the top
  side has the places of the width that visual notation 3.2 gives, rounded down (4 in a block of 40); without `left`, the left and right sides have the places that their terminals need (3.2).
- **The first place of the top side is kept for `after:`** (R-15), which any call can wire and which visual notation
  3.2 draws there. The first place of the bottom side is free.
- **A line per terminal that leaves its default place**: a side, a place and the terminal (`left middle x`). The
  place is a number, `last` (the last place of the side) or `middle` (the place in the middle of the side). Any
  terminal can go on any of the four sides: an input on the right or the bottom, or an output on the left or the
  top, carries a mark of direction (visual notation 3.2). The terminal is named as in `layout` (11): by its name, or
  by `input x` or `output x` when `x` is both an input and an output (`err`, a pass-through pair, R-2). The name
  alone then means the input on `left` or `top` and the output on `right` or `bottom`, and the pair moves together,
  its other terminal to the same place of the facing side (`right 2 err` puts both on place 2), unless a line names
  each of its two terminals or the side is the top or the bottom one: `bottom 3 err` moves the output alone, and the
  input keeps its place; with `top 3 err` too, the error chain runs down the block (#254). `input` or `output` may
  name any terminal; `fmt` keeps it only where the name alone would mean the other one.
- **The author writes only what differs.** The lines are placed first. Then each terminal that no line names takes
  its default side, inputs on the left and outputs on the right, in signature order, on the first place that no line
  took, from the top: a pass-through pair on one place, the `err` pair on the last place of the left and right sides
  (a value of a variadic parameter is never its input, visual notation 3.1),
  an optional input on the top side when the left side is full. No terminal goes to the bottom side by default: only
  a line puts one there, so a section without a `bottom` line draws the block as before (#254). Without a section,
  the block is drawn as visual notation 3.2 says, unless the function gives it an outline (11.4).
- **The middle is always a place.** A side that holds a terminal on `middle` has an odd number of places: `left 4`
  then gives 5. So the middle never falls between two places, off the grid. The top and the bottom side share their
  number, as the left and the right do: `bottom middle x` with `top 4` gives both sides 5.
- **A block grows only down.** When its places do not hold its terminals, the left and right sides grow by two
  places, or by one when the call makes terminals of its own (the values of a variadic parameter, the inputs and the outputs
  of the function that `core.call` calls, whose places A.1 gives, the fields of
  `string.format`) and no line is `middle`, so that such a call is as tall as its lines (#535); the top and the bottom
  side never change. A variadic parameter takes a place per value that a call gives, from
  its own place, skipping the places that lines took, and the terminals placed by default after it move down along.
  `middle` and `last` are counted on the grown side, so they follow it: the single input of a funnel stays in the
  middle. A line that gives a number keeps its place. A side with `middle` keeps an odd number of places. The block has
  the size of the section at every call, with that exception (N-6), the place more that the category of an
  `errors.make` or an `errors.raise_if` takes when arguments that `check` refuses leave it none (visual notation 2.7),
  and the width of `core.with_unit` and `core.unitless`, which their unit gives (visual notation 3.2). A variadic
  parameter on the top or the bottom side is a warning, and goes back to the left.
- **`band hidden`, `band inside` or `band above`** sets the band of this function, when it differs from the mask of
  its library (11.3); `inside` is the default (visual notation 3.2). A block with a top side, one whose section puts a
  terminal there (an `after:` does not count), draws a band `above` inside, so that the terminals of that side stay on
  the grid; a block too low for its band (with the default style, `left 1` or `left 0`) and without a top side draws a band
  `inside` above (visual notation 3.2). The functions of `core` and of the other primitive
  libraries have no band, whatever the line says.
- **`color`, `fill` and `stroke`** colour the block of this function, each on a line of its own, each optional and
  independent of the others: a string `"#RRGGBB"`, in either case, one value for
  both themes. The author chooses; no rule ties one to another.
  - **`color "#2F6F9F"`** is the colour of its band, in place of the `color` of the mask of its library (11.3). From it
    visual notation 8 derives the fill and the text of the band, and, when no `fill` is written, the tint of the body,
    in each theme, every text keeping 4.5:1. Without a `color` here or in the mask, the band and the body are neutral
    (`band.fill`, `node.fill`).
  - **`fill "#64748B"`** is the fill of its body, as written, in both themes, in place of the tint of `color`;
    **`stroke "#…"`** is the colour of its outline, as written, in both themes, in place of `node.stroke`.
  - **The ink follows the fill.** On a body that a `fill` colours, the label and the icon are drawn in the light ink or
    the dark ink, the one with the more contrast on it; on the tint of `color`, in `node.title`, which the tint keeps at
    4.5:1 (visual notation 8). Whether a `fill` or a `stroke`
    stands out from the canvas is the choice of the author: `check` does not judge it.
  - **The developer decides on their screen**: a setting of the IDE shows every block in the neutral colours.
  - A value that is not `"#RRGGBB"` is a warning (`LC5018`), and the line does not apply.
- **Lines that cannot apply.** A line that names no terminal of the signature, a place outside its side (past the
  last), a place that another line took, or the place of `after:` (`top 1`) is a warning, and its terminal keeps
  its default place. Lines take their places in the order of the signature, the inputs then the outputs, the order
  that `fmt` writes (5.2): of two lines on one place, the second in that order does not apply, whatever their written
  order. Two sizes for one side, two `band`, `color`, `fill` or `stroke` lines, two
  lines for one terminal, or a size outside its range are an error. A line that does not apply is `LC5014`, and an error of the section `LC5015`
  ([cli.md](cli.md), section 5).
- **The standard view does not follow the section** (visual notation 3.1): it lists the terminals by name, in
  signature order. It follows its colours: the header takes `color`, or `fill` without it, and the outline `stroke`; the
  body stays neutral.
- **Reading by an agent**: like `layout` and `icon`, the section says nothing about running; the CLI and the MCP
  server leave it out by default, and an agent writes it only on request. In the editor, a terminal of a call moved
  to a place writes the line in the file of the function called (visual notation 2.4).
- `top`, `left`, `right`, `bottom`, `last`, `middle`, `input`, `output`, `band`, `hidden`, `inside`, `above`,
  `color`, `fill` and `stroke` mean something only in the section, and stay names everywhere else (14.1).

### 11.3 Library mask (`[mask]` of the manifest)

A library says once how the blocks of its functions look, in its manifest (section 1), so that two of its functions
in a row look alike. The table is read for every library, as the rest of its manifest (4.2):

```toml
[mask]
band = "DMM"
band_place = "inside"
color = "#2F6F9F"
stroke = "#1E4F73"
outline = '''
path (0, 0) (w, 0) round 4 (w, h) round 4 (0, h)
right terminal { path (0, -4) (-4, 0) (0, 4) }
'''
```

- **`band`**: the text of its band, in place of its name (`DMM` for `dmm_driver`), wherever the band of the library
  is drawn, cut as visual notation 3.2 cuts a name; the full name stays in the tooltip. One line of 64 characters at
  most, not empty: a longer one, or one that holds a line break or another control character, is refused;
  `band_place = "hidden"` hides the band.
- **`band_place`**: `inside` (the default), `above`, or `hidden`; a function sets its own with a `band` line (11.2).
  A helper hides its band; a function that talks to an instrument shows it by its session wire.
- **`color`**: a colour that the library proposes for its band, `#RRGGBB` in either case, from which the theme
  derives the fill and the text of the band in the light and the dark theme, with a contrast of 4.5:1 at least: a
  rule of visual notation 8 that gives the same colours on every platform. The
  developer can change it in the settings of the IDE: the library proposes, the developer decides. Without it, the
  band has the neutral `band.fill`.
- **`fill`** and **`stroke`**: the fill of the body and the colour of the outline of the blocks of its functions, as
  the lines `fill` and `stroke` of 11.2 give them, with the same ink.
- **`outline`**: the outline of the blocks of its functions, the items of an `outline` section (11.4), one per line,
  in a literal TOML string (`'''`, which reads no escape); here a block with its right corners rounded and a notch at
  each terminal of its right side. A function that has an `outline` section keeps its own; `template block` brings
  back the ordinary block. The items are judged as those of a section, and a diagnostic gives its line in the
  manifest.
- **The function decides, field by field.** Each field of the mask holds for a function whose own sections do not
  write it: a `band` line (11.2) in place of `band_place`, a `color`, `fill` or `stroke` line in place of that field,
  an `outline` section in place of `outline`; a `fill` of the mask counts as written, so a `color` line of the function
  colours the band and leaves the body to it. The text of `band` also names the library on the band of its types (a
  construction, a variant), which take nothing else of the mask.
- **Each library has its own mask**: a sub-library does not take the mask of the library that holds it, since its
  band names it and not its parent.
- `check` of the library judges the table: a field that the mask does not know, or a value that it refuses (a colour
  that is not `#RRGGBB`, an unknown place, a `band` refused above, an `outline` that does not read or that 11.4 refuses
  as an error), is a warning (`LC0107`) on its line of the manifest, and the field keeps its default. A manifest that is not
  TOML, or larger than `--max-file-size`, gives a warning (`LC0106`), or the error `LC0105` for a library that cli.md 3
  names, and no mask. A library without a manifest gets one, holding
  the table alone, from `library.set_mask` ([commands.md](commands.md), 9.4). Like a `terminals` section, the mask says nothing about running.

### 11.4 Outline of the block (`outline` section)

The author of a function can give its compact block an outline of its own: the D of the primitives, a comb with a pin
at each terminal, a funnel whose tip follows its single input. The outline lives in the file of the function, after
`terminals` and before `icon`, for the reasons of 11.2. File `split.lcf`, for
`fn split(x: f64[V]) -> (a: f64[V], b: f64[V], c: f64[V])`, at the end:

```text
terminals {
    top 5
    left middle x
}

outline {
    path (16, 0) (w - 8, 0) (w - 8, h) (16, h) (4, x + 2) (4, x - 2)
    right terminal { path (0, -2) (8, -2) (8, 2) (0, 2) }
}
```

- **The body.** `path` and its corners, at least three, joined in their order and closed from the last to the first.
  Each coordinate is an integer, `w` or `h` (the width and the height of the block, 11.2), or the name of a terminal
  (its place: its height on the left or right side, its distance from the left on the top or bottom side), each with an
  optional `+ N` or `- N`. There is no other arithmetic: the outline follows the block as it grows, and a middle is a
  place (`middle`, 11.2) that a terminal anchors, never `h/2`. Every integer is between 0 and 1,024,
  written in plain decimal, as in `layout` (5.2): `1_6` becomes `16`, `x + 0` becomes `x`. `round N` after a corner
  rounds that corner with an arc of radius `N`, 1 to 16, reduced to half of the shorter of its two edges, as the radius
  of a `rect` (11.1).
- **Anchors.** `w` and `h` always mean the size: a terminal named `w` or `h` is not an anchor. A terminal is named as
  in a line of `terminals` (11.2), but by its name alone, which means the input when the name is both an input and an
  output. A terminal of the left or right side anchors a second coordinate (a height), one of the top or bottom side a
  first one. A variadic parameter is not an anchor: its places change from call to call, and a piece follows them. The
  output of a pair split across two sides is not an anchor either: the input stands for the pair.
- **Pieces.** `left terminal { path … }`, and the same for `right`, `top` and `bottom`, at most one for each side: a
  piece drawn once and repeated at each terminal of that side, wherever 11.2 places it, so that a variadic parameter
  gets one per value with nothing more written. It sits on the straight edge of the body that its place crosses
  outermost on that side: a vertical edge for the left and right sides, a horizontal one for the top and the bottom. Its
  points are counted from the point where the place meets that edge: the first coordinate outward (inward below 0), from
  -8 to 8; the second along the edge, from -4 to 4, from the top on the left and right sides, from the left on the top
  and bottom sides. Its first and last
  points are on the edge (0 outward), at least three in all, and its second coordinate never decreases, so that it
  stays in the row of its place. The piece is spliced into the body: its points replace that stretch of the edge, so
  the outline is the body with its pieces. A place without a terminal keeps the straight edge. The `after:` terminal
  (11.2) never gets a piece.
- **Templates.** `template d`, `template primitive` or `template block`, alone in the section, names an outline that
  LabCraft gives: `d` is a D,
  `path (0, 0) round 2 (w - 8, 0) round 2 (w, 8) round 2 (w, h - 8) round 2 (w - 8, h) round 2 (0, h) round 2`, its 8
  being `node.chamfer` of the style (`check` judges it with that of the default style), and a corner that falls on the
  one before it counted once: 16 high, the D has one tip, `(w, 8)`; `primitive` is the D of the primitives (visual
  notation 3.2), the same D below 32 high, and from 32 high, three places, a D whose body leaves 4 of the box above
  and below,
  `path (0, 4) round 2 (w - 8, 4) round 2 (w, 12) round 2 (w, h - 12) round 2 (w - 8, h - 4) round 2 (0, h - 4) round 2`,
  the cut at most half of `h - 8` (a terminal on the top side or a band inside
  keeps to the box, so a block that has them takes `d`); `block` is
  the ordinary block of visual notation 3.2, which brings it back under the outline of a mask. A template names no
  terminal, and does not place one: `terminals` does.
- **Where a terminal starts.** On its place, at the outermost point of the outline, pieces included, on its side,
  which lies at most 4 inside the box of the block (from its left edge for a terminal on the left): a terminal never
  floats off the block. What visual notation 3.2 places from a terminal (the pill of a constant, the mark of
  direction, the end of a wire) is measured from that point. The `after:` terminal starts where the outline crosses
  its place, wherever that is, and is not judged by the guards: the outline belongs to the function, `after:` to every
  call.
- **What the outline changes**: the fill and the stroke of the block, the band inside it, cut to the outline, and the
  marks around a block (visual notation 3.2), drawn around the box of the outline with its pieces. Never the size of
  the block, its places, its position (the top-left corner of the box `w` × `h`, 11) or its label; a wire goes
  around the pieces as around the block.
- **Which outline.** The section of the function, else the `outline` of the mask of its library (11.3), else the
  ordinary block. The primitives of `core` have the D because their files say so (appendix A.1). A block with an
  outline and no `terminals` section has the places of an empty one: it is placed by the rules of 11.2, whose `w` and
  `h` the outline counts from; with the style of the notation, that is the block of visual notation 3.2.
- **Guards.** `check` judges the geometry, not the taste: whether a shape still reads as a block is the choice of its
  author (visual notation 3.2 gives the guidance). A warning, and the block drawn ordinary, for: an outline that
  crosses itself, the body or a piece; a corner outside the box `w` × `h`; a piece outside its bounds; a side that has
  a piece and a terminal with no straight edge of that side 4 on each side of it; a terminal that the outline does not
  meet within 4 of the box; an anchor that names no terminal it can. A piece stays in the row of its place, so it is
  judged against the body and the pieces of the neighbouring places only, and the cost of the test grows with the
  number of terminals, never with its square. The guards hold at every size that the block takes: `check` judges the
  size of the section and each call of the project, the drawing each block it draws. A warning goes on the item that
  breaks the guard, in the file of the function or in the manifest of the mask, once for that item whatever the
  number of calls. Two `path` items, two pieces for
  one side, a piece without a `path` (a template followed by pieces comes later), a `template` with another item, an
  unknown template, or a `round` outside 1 to 16 are an error. At most
  64 corners in the body and 16 points in a piece; past them, the outline is not drawn, as an icon past
  its bounds (11.1). An outline that cannot be read is `LC5016`, and one that breaks the guard `LC5017` ([cli.md](cli.md), section
  5).
- **Later**: templates exported by a library, a template followed by pieces, curves, a piece for one family of wire
  or for a place without a terminal.
- **The standard view does not follow the section** (visual notation 3.1). **Reading by an agent**: as for
  `terminals` (11.2), the CLI and the MCP server leave the section out by default, and an agent writes it only on
  request.
- `outline` starts the section, and `path`, `round`, `template` and `terminal` mean something only in it, with the
  `top`, `left`, `right` and `bottom` of 11.2 (14.1).

### 11.5 The places of the panel

The `layout` section also keeps where the elements of the panel are (section 10), as it keeps where the nodes are: what
the panel shows, the file keeps.

```text
fn monitor(…) -> (…) { … }

panel {
    control stop_button: button
    indicator live_voltage: chart(history: 500)
}

layout {
    element live_voltage at (0, 0) size (480, 240)
    element stop_button at (0, 248)
}
```

- **The panel is a surface of its own**, apart from the frame of the diagram. `element x at (x, y)` places the top-left
  corner of the element `x`, in the units of the canvas (11), from the top-left corner of the panel, y pointing down;
  `size (w, h)` gives its size, and without it the element has the size its kind draws by default. The box of an
  element holds its label and its widget.
- **An element with an entry is fixed**; the others are placed automatically, from the file alone, in one column, in the
  order of the `panel` section, at their default size: the first at x = 0 and y = 0, or 8 under the lowest bottom edge
  of the fixed elements when there are some, and each next one 8 under the one before: a vertical stack.
  A gesture of the editor that places an element, takes one away or changes its size (a drop, a move, a resize, a delete,
  a change of kind, "Remove the fixed position") also fixes, in the same step, every free element at the place it has,
  so that none jumps but the one the gesture moves ([ide.md](ide.md) 3); the
  commands write the entries of the elements they name alone, and an element that an agent adds without a place stays free until someone moves it. The editor puts places
  and sizes on a grid of 8; the file holds any integer.
- **A size smaller than the least size of the kind** is drawn at that least size, and the editor never writes one. A
  size that is not above zero, and a coordinate outside the range of 11, are errors (`LC5005`); the panel is still drawn,
  an entry whose `at` is refused leaving its element placed automatically, and one whose `size` is refused giving its
  element the default size of its kind. An entry that names no
  element of the panel is a warning (`LC5004`), and two entries for one element an error (`LC5007`), as for nodes. An
  element parameter (10.1) is no element of this panel and has no entry.
- **The panel has the size of its elements**: the box that holds (0, 0) and all its elements, with a margin of 16
  around it. A window larger than it shows it at its top-left corner, at that size; a smaller one scrolls: nothing is
  scaled ([ide.md](ide.md) 3).
- **Containers come later.** The places of a panel are a tree of containers: today the panel itself is the only one,
  where each element has its own place, as on a canvas. `stack`, `grid`, `tabs` and `group` are kept for the containers
  to come (a stack, a grid whose rows and columns follow the size of the window, tabs, a frame around a
  group of elements), each an item of this section with its elements inside: an item that starts with one of these words
  is read as tokens (14.1) to the end of its line, which a `{` it opens carries to the line of the `}` that closes it,
  and is a feature planned for later (`LC4006`); `fmt` keeps its text as written, but for the line endings and the spaces
  at the end of a line (5.2). What arranges the elements never changes what the program does (10).

**The sizes of the kinds**, label included, on the grid of 8, set with the snapshots of the widgets:

| Kind | Default size | Least size |
|---|---|---|
| `numeric` | (144, 48) | (64, 40) |
| `dropdown` | (144, 48) | (64, 40) |
| `text_box` | (160, 48) | (64, 40) |
| `button` | (96, 40) | (48, 24) |
| `switch` | (64, 48) | (48, 40) |
| `led` | (64, 48) | (24, 40) |
| `chart`, `graph` | (320, 200) | (120, 96) |
| `error` | (240, 80) | (120, 48) |
| a kind that the table does not hold | (144, 48) | (64, 40) |
- `element` starts an entry only in this section (14.1). An agent writes these entries only through the editing
  commands, as the other entries (11).

## 12. Complete example: PASS/FAIL multimeter

`Verdict` is not a type of the language: it is defined in the project. LabCraft has no built-in
verdict or limit type; a project can define one, as here. Sequencing, step statuses and reports
stay with the test executive that calls LabCraft (D-28).

File `Verdict.lct`:

```text
labcraft 1

/// Result of a check. `Error`: the measurement did not take place (upstream error).
type Verdict = enum { Pass, Fail, Error }
```

File `check_voltage.lcf`:

```text
labcraft 1

use core
use scpi
use visa

/// Reads the DC voltage of a multimeter and tells whether it is within the limits.
fn check_voltage(
    resource: string = "SIM::DMM0",
    low: f64[V] = 220 V,
    high: f64[V] = 240 V,
    err: error = none,
) -> (verdict: Verdict, voltage: f64[V], err: error) {
    dmm, e1 = visa.open(resource, timeout: 2 s, err: err)
    dmm2, raw, e2 = scpi.query_f64(dmm, "MEAS:VOLT:DC?", err: e1)
    #close: e3 = visa.close(dmm2, err: e2)
    voltage = core.with_unit(raw, [V])
    above = core.ge(voltage, low)
    below = core.le(voltage, high)
    in_range = core.and(above, below)
    measured = match in_range {
        true => yield Verdict.Pass
        false => yield Verdict.Fail
    }
    verdict = handle e2 {
        ok => yield measured
        _ => yield Verdict.Error
    }
    err = e3
}
```

`dmm` and `dmm2` are of type `visa.Session`: the session passes through `query_f64`, as in a
LabVIEW driver, and the same connection is closed. `visa.close` is written in LabCraft, so its body runs, and the
close of its transport is marked `always` (7.2): the session is closed even if the measurement failed. The verdict goes through `handle e2`: without
it, a missing resource would give `voltage = 0 V` and a verdict computed on a measurement that did
not take place (7.2). Simulation plugs in at the VISA level (resource `SIM::…`): the program is the
same with a real instrument. Running against a simulated instrument, with `labcraft-cli`:

```sh
labcraft-cli run --sim libs/visa/sim/dmm-230V.toml --arg resource=SIM::DMM0 examples check_voltage
```

## 13. Example: state machine of a test station

The most common sequencer on a test bench without a test executive: self-test, wait for the
product, run the steps until the first failure, report. Each step switches relays, sets a source,
**waits for the reading to settle**, measures and compares to the limits. The steps and their limits come from a
configuration file per product reference.

Types, in their `.lct` files:

```text
type State = enum { Init, WaitDut, RunStep, Report, Stop }

type Step = struct {
    name: string,
    route: string, // name of a route in the relay table
    voltage: f64[V],
    low: f64[V],
    high: f64[V],
}

// In the `results_log` library, which writes it: named `results_log.StepResult` elsewhere.
type StepResult = struct { name: string, value: f64[V], passed: bool }

// `relays.Bank` and `psu.Session` are types that their libraries declare as aliases of
// `visa.Session` (`type Bank = visa.Session` in `relays`): `scpi` functions accept them.
type Bench = struct { dmm: visa.Session, relays: relays.Bank, source: psu.Session }
```

The state machine, `station.lcf` (`bench_selftest` and `wait_dut` are in `examples/`, and so is `run_station`, which opens
the bench, runs `station` on two steps and closes the bench):

```text
labcraft 1

use array
use core
use results_log

/// Self-test, then for each of the `dut_count` products: wait, run the steps until the first failure, report.
fn station(bench: Bench, steps: [Step], dut_count: i32 = 1, err: error = none) -> (err: error) {
    n = array.len(steps)
    _, _, _, _, err_out = loop
        carry state = State.Init,
        carry index = 0,
        carry results: [results_log.StepResult] = [],
        carry tested = 0,
        carry err = err
    {
        next state, next index, next results, next tested, next err, stop = match state {
            State.Init => {
                e1 = bench_selftest(bench, err: err)
                yield (State.WaitDut, 0, results, tested, e1, false)
            }
            State.WaitDut => {
                present, e2 = wait_dut(bench, timeout: 30 s, err: err)
                s = core.select(present, State.RunStep, State.WaitDut)
                yield (s, 0, [], tested, e2, false)
            }
            State.RunStep => {
                i2 = core.add(index, 1)
                more = core.lt(i2, n)
                step, e5 = array.get(steps, index, err: err)
                r, e3 = run_step(bench, step, err: e5)
                all = array.push(results, r)
                go_on = core.and(more, r.passed)
                s = core.select(go_on, State.RunStep, State.Report)
                yield (s, i2, all, tested, e3, false)
            }
            State.Report => {
                e4 = results_log.append_csv(results, err: err)
                t2 = core.add(tested, 1)
                again = core.lt(t2, dut_count)
                s = core.select(again, State.WaitDut, State.Stop)
                yield (s, 0, [], t2, e4, false)
            }
            State.Stop => yield (State.Stop, index, results, tested, err, true)
        }
        until stop
    }
    err = err_out
}
```

One step, `run_step.lcf`:

```text
labcraft 1

use core
use psu
use relays
use results_log

/// Switch, set, wait for the reading to settle, measure, compare to the limits.
fn run_step(
    bench: Bench,
    step: Step,
    err: error = none,
) -> (result: results_log.StepResult, err: error) {
    _, e1 = relays.apply(bench.relays, step.route, err: err)
    _, e2 = psu.set_voltage(bench.source, step.voltage, err: e1)
    v, e3 = settle(bench.dmm, target: step.voltage, tolerance: 0.2 V, period: 50 ms, timeout: 1 s, err: e2)
    above = core.ge(v, step.low)
    below = core.le(v, step.high)
    passed = core.and(above, below)
    result = results_log.StepResult { name: step.name, value: v, passed: passed }
    err = e3
}
```

Measure until settled, `settle.lcf`:

```text
labcraft 1

use core
use dmm_driver
use errors
use time
use visa

/// Measures every `period` until within `tolerance` of `target`, or io.timeout error.
fn settle(
    dmm: visa.Session,
    target: f64[V],
    tolerance: f64[V],
    period: duration,
    timeout: duration,
    err: error = none,
) -> (value: f64[V], err: error) {
    t0, e0 = time.now(err: err)
    value, err_out = loop carry v = 0 V, carry e = e0 {
        e1 = time.wait(period, err: e)
        t, e2 = time.elapsed(t0, err: e1)
        late = core.gt(t, timeout)
        x, _, e3 = dmm_driver.read_dc_volts(dmm, err: e2)
        gap = core.sub(x, target)
        dist = core.abs(gap)
        stable = core.le(dist, tolerance)
        done = core.or(stable, late)
        next e = errors.raise_if(late, io.timeout, "reading not settled", err: e3)
        next v = x
        until done
    }
    err = err_out
}
```

**Lessons from this example:**

- **The "set, then measure" order goes through the error wire** (`e1` → `e2` → `e3`). Without it,
  the source and the multimeter would be started in parallel and the measurement could precede the
  voltage change: a classic defect of test benches.
- **`settle` replaces fixed waits**, which are always too short or too long.
- **Session outputs are ignored here** (`_`): the state machine keeps `bench` as is, and the order
  goes through the error wire since the actions touch different equipment. In a chain on a single
  instrument (section 12), the session passes through (section 5.3).
- `next x = …` directly on a node output, field access (`step.low`) and struct construction are
  needed (sections 5.1, 6.2).
- Trap: within an iteration, `v` always designates the *current* value of the carry. To use the
  new measurement in the same iteration, name it (`x`), then write `next v = x`. The diagram labels
  the two sides of the carry `v` and `next v` (visual notation 5.1).
- A loop that carries an error must stop on it: otherwise an error would make all the nodes skip
  and the loop would run forever. Hence the default stop (6.3, Q-7).
- The error wire on each call remains readable here (Q-9); it is what carries the order.
- **A state machine must have an exit.** Here `dut_count` products, then `State.Stop`; a stop
  requested by the operator is read with `ui.get` (section 10). `array.get` has an `err` output (index
  out of the array): it is wired to `run_step`, like any error output (7.5).
- A generic `settle` (that measures anything) takes a function reference (section 4).

## 14. Grammar (EBNF)

Notation: `{ x }` = zero or more, `[ x ]` = optional, `|` = choice, `"…"` = literal text. This
grammar describes the syntax; name resolution and types belong to checking (sections 3 to 8).

### 14.1 Lexicon

```ebnf
IDENT      = letter { letter | mark | digit | "_" } ;   (* not a reserved word *)
letter     = a Unicode letter (a-z, A-Z, µ, Ω…) ;       (* never "_" or "°" *)
mark       = a Unicode combining mark ;                 (* é as e + U+0301: one name (R-20) *)
digit      = "0" | … | "9" ;
INT        = digit { digit | "_" } ;
BASED      = "0x" hex { hex | "_" } | "0b" bin { bin | "_" } ;
                                                        (* 0x00FF, 0b1010_0001: an integer in
                                                           a value or a pattern only, never 0 and a unit *)
hex        = digit | "a" | … | "f" | "A" | … | "F" ;
bin        = "0" | "1" ;
FLOAT      = INT "." INT [ ( "e" | "E" ) [ "-" ] INT ] | INT ( "e" | "E" ) [ "-" ] INT ;
                                                        (* 1_000.5_0 is 1000.50, with no unit *)
STRING     = '"' { char | "\\" escape } '"' ;           (* char: not '"', "\" or a line ending;
                                                           escape: \" \\ \n \t \r *)
UNIT_NAME  = [ "°" ] letter { letter | mark | digit | "_" } ;
                                                        (* checked against the unit table:
                                                           V, mV, A, Ω, kΩ, Hz, s, ms, °C, K… *)
COMMENT    = "//" { line_char } ;                       (* not "///"; ignored; line_char: anything
                                                           but a line ending, up to it or the end
                                                           of the file *)
DOC        = "///" { line_char } ;                      (* documentation, before the declaration, a
                                                           parameter or an output *)
```

**Invisible characters.** A code point with the Unicode property `Default_Ignorable_Code_Point` is
neither a `letter` nor a `mark`, whatever its category, so no name or unit name can hold one: U+3164
alone, or `a` followed by U+FE0F or U+034F, is a syntax error (`LC1001`). Such a character shows as
nothing, so a name could otherwise hold text that no reader sees. Strings and comments may hold them.

**Version of Unicode.** Names are read with Unicode 18.0: what a `letter` and a `mark` are, the property
`Default_Ignorable_Code_Point` and the normalization of R-20. The comparison of names without their case
(R-22) follows the standard library of Rust that the tool is built with, Unicode 17.0 today. A character
assigned after these versions can be read otherwise by an older tool; one assigned before cannot, since
Unicode keeps the normalization and the category of an assigned character.

Reserved words, everywhere: `labcraft use fn extern type struct enum match for parallel loop
continue_on_error carry next collect until yield handle events panel layout icon true false none nan inf`.
`events` starts the event structure (6.5), reserved since v0.
`panel`, `layout` and `icon` only start a section, but stay reserved.

A reserved word where a name is expected is `LC1005`, including as a target (`next = 1`) or the name of
an argument (`f(true: 1)`). A `yield`, `next`, `collect`, `last` or `until` out of place, or a structure without a
target (`for i in a {}` alone), is a syntax error, `LC1001`.

Contextual words, reserved only where the syntax expects them and ordinary identifiers elsewhere
(`e.code` reads a field of an error, `ok` can name a value):

- `ok`, `code`: a `handle` pattern;
- `in`: a `for` clause;
- `last`: the first word of a line of a body, when a value follows it on the line (`last v`, `last 0 V`, 6.2); so
  `last = core.add(a, b)`, `last, e = …` and `last.x` keep it a name. It came after the first release, so it
  is contextual, as `terminals` below;
- `after`: an argument list (`after:` is the order input, R-15);
- `timeout`: the first word of an arm of `events` when a value follows it before the `=>` (`timeout 1 s =>`, 6.5);
  `timeout =>` and `timeout(x) =>` name an element called `timeout`, and `timeout:` stays an argument;
- `opaque`: the whole type of a `type` declaration (3.2);
- `control`, `indicator`: a `panel` item;
- `node`, `wire`, `at`, `via`, `view`, `standard`, `compact`, `frame`, `size`, `input`, `output`: a `layout` item;
  `element` too (11.5), and `stack`, `grid`, `tabs` and `group`, kept for the containers of the panel;
- `element`: the type of a parameter, when a type follows it (`stop: element bool`, 10.1); a type named
  `element` stays a type where it stands alone;
- `rect`, `circle`, `line`, `path`, `text`, `at`, `radius`, `size`, `width`, `fill`, `accent`: an `icon` item;
- `terminals`: the start of a section, after the declaration (11.2). It came after the first release, so it is
  contextual, unlike `panel`, `layout` and `icon` (above);
- `top`, `left`, `right`, `bottom`, `last`, `middle`, `input`, `output`, `band`, `hidden`, `inside`, `above`, `color`,
  `fill`, `stroke`: a `terminals` item;
- `outline`: the start of a section, after the declaration and the sections before it (11.4), contextual for the
  same reason;
- `path`, `round`, `template`, `terminal`, `top`, `left`, `right`, `bottom`: an `outline` item. `w` and `h` are names,
  which an `outline` coordinate reads as the size of the block (11.4).

**New words.** From the first release of LabCraft, a version published with its program, a structure or
a declaration that comes later takes a contextual word wherever its place allows one, so that a program
of `labcraft 1` keeps its names: for example `timed loop` or `cyclic task`
(6.4), a test function marked `test fn`, the `timeout` of an arm of `events`, the locked access to a
`ref<T>` (Q-19). A word
reserved everywhere, or a name refused to types (3.2), comes only with a new version of the format
(`labcraft 2`) and its automatic migration, which renames what bears it in the files migrated. A
primitive library added after `core`, `string`, `array`, `errors`, `time` and `ui` (appendix A), such
as `queue` and `notifier`, gives way to a folder of the project of that name, as a library shipped with
LabCraft does (`docs/cli.md`, section 3): a project keeps its own `queue` library, and renames it only
to use the new one. Until that release, no program of `labcraft 1` exists outside this repository: a
change that breaks one is allowed, says so in its pull request, and migrates the files of the repository
in the same pull request. The words reserved and the names refused before it are chosen so that later
milestones break as little as they can.

**Line endings** end a statement, an arm, a `use`, and a `panel`, `layout`, `terminals`, `outline` or `icon` item. They are
ignored inside `( )` and `[ ]`, inside the braces of a `struct` or `enum` type or of a struct
literal, in a structure header up to its `{`, in a declaration up to the `{` of its body or up to its
end, and in the header of a section up to its `{`: `panel` and its `{` can be on two lines, and
`f64` followed on a later line by `[V]` is one type in a `type` declaration. Two statements never share a
line, and a declaration or a section ends its line: nothing but a comment follows it. A `}` may close the
line of a statement, an arm or an item (`{ x = 1 }`). The productions below do not show line endings; this
rule applies on top of them.

**Nesting** has one limit (`--max-nesting`, 256 by default, `LC0007`) and one counter for all its kinds.
These count for 1 each: a `match`, `handle`, `for`, `loop` or `events`; a parenthesis of a unit; an array, struct,
enum or function type, or the `<` of a named type; the `[` of an array literal. The brackets around a unit
add nothing (`f64[V]`, `core.with_unit(x, [V])`), and neither do the arms of a `match`, a `handle` or an `events`: 256 nested
`match` pass, and the 257th gives `LC0007`.

### 14.2 Files and declarations

```ebnf
file          = header { use_decl } { DOC } ( fn_decl | extern_decl | type_decl )
                [ panel_section ] [ layout_section ] [ terminals_section ] [ outline_section ]
                [ icon_section ] ;
header        = "labcraft" INT ;
use_decl      = "use" path ;
path          = IDENT { "." IDENT } ;

type_decl     = "type" IDENT [ generics ] "=" type_expr ;
fn_decl       = fn_sig block ;
extern_decl   = "extern" IDENT "(" [ arg { "," arg } ] ")" fn_sig ;   (* 4.1 *)
fn_sig        = "fn" IDENT [ generics ]
                "(" [ param { "," param } [ "," ] ] ")"
                "->" "(" [ output { "," output } [ "," ] ] ")" ;
generics      = "<" generic { "," generic } ">" ;
generic       = IDENT [ ":" path ] ;     (* T: Number; T is a whole type, unit included (3.5).
                                            A variable for a unit alone, f64[U]: Q-12 *)
param         = { DOC } IDENT ":" type_expr ( [ "=" constant ] | "..." )
                                                        (* DOC: on lines of its own (4);
                                                           "..." : variadic (5.4) *)
              | { DOC } IDENT ":" "element" type_expr ;   (* an element of the caller, 10.1 *)
constant      = call | struct_lit | operand ;           (* a default value; which of them are
                                                            constants is for R-21 *)
output        = { DOC } IDENT ":" type_expr ;
```

**The header stands alone on the first line.** Only spaces and tabs go before it: a blank line or a comment
there is `LC0101`. Only an end-of-line `//` comment goes after it. Any other text on the line is `LC0101`:
`labcraft 1 x`, a `///` comment, and even what could not be read as a token (`labcraft 1 $`, a string left
open). Extra spaces and tabs are tolerated, and `fmt` removes them.

**The version is the exact text `1`.** Any other integer (`01`, `1_0`, `0`, `99999`) is `LC0102`, whose
message says to write `labcraft 1` for `01`. What is not an integer (`1.5`, `x`, nothing) is `LC0101`.

### 14.3 Types

```ebnf
type_expr     = named_type | array_type | struct_type | enum_type | fn_type ;
named_type    = path [ "<" type_expr { "," type_expr } ">" ] [ unit_annot ] ;
array_type    = "[" type_expr [ ";" INT ] "]" ;          (* [f64]; [f64; 2]: 2 dimensions *)
struct_type   = "struct" "{" field { "," field } [ "," ] "}" ;
field         = IDENT ":" type_expr ;
enum_type     = "enum" "{" variant { "," variant } [ "," ] "}" ;
variant       = IDENT [ "(" type_expr { "," type_expr } ")" ] ;
fn_type       = "fn" "(" [ fn_arg { "," fn_arg } ] ")" "->" "(" [ type_expr { "," type_expr } ] ")" ;
fn_arg        = [ IDENT ":" ] type_expr ;

unit_annot    = "[" unit_expr "]" ;                      (* f64[V], f64[V/s]; f64[U]: Q-12 *)
unit_expr     = unit_term { ( "*" | "·" | "/" ) unit_term } ;   (* equal precedence, left to
                                                                   right: kg/m*s is (kg/m)·s *)
unit_term     = ( UNIT_NAME | IDENT | "1" ) [ "^" [ "-" ] INT ] | "(" unit_expr ")" ;
```

### 14.4 Diagram

```ebnf
block         = "{" { statement } "}" ;                 (* function body *)
statement     = binding | call_stmt ;
binding       = [ label ] target { "," target } "=" rhs ;
call_stmt     = [ label ] call ;                        (* a call alone (R-16) *)
label         = "#" IDENT ":" ;
target        = IDENT | "_" ;
rhs           = call | structure | struct_lit | operand ;

call          = path [ "<" type_expr { "," type_expr } ">" ] "(" [ arg { "," arg } [ "," ] ] ")" ;
arg           = [ IDENT ":" ] ( operand | unit_arg )
              | "after" ":" ( "#" IDENT | "(" order_ref { "," order_ref } ")" ) ;   (* R-15 *)
order_ref     = operand | "#" IDENT ;
unit_arg      = "[" unit_expr "]" ;                     (* core.with_unit(x, [V]) (R-5) *)
operand       = path | literal | "?" ;                  (* path: value, field, variant, category;
                                                           "?": a hole (5.1) *)
struct_lit    = path "{" field_init { "," field_init } [ "," ] "}" ;
field_init    = IDENT ":" operand ;

literal       = number [ unit_expr ] | STRING | "true" | "false" | "none"
              | "[" [ operand { "," operand } ] "]" ;
number        = [ "-" ] ( INT | BASED | FLOAT | "inf" ) | "nan" ;   (* no space after the minus *)
```

### 14.5 Structures

```ebnf
structure     = match_expr | for_expr | loop_expr | handle_expr | events_expr ;

match_expr    = "match" operand "{" { match_arm } "}" ;
match_arm     = ( bound_pattern | pattern { "," pattern } ) "=>" arm_body ;
bound_pattern = path "(" IDENT { "," IDENT } ")" ;                      (* Reading.Value(v) *)
pattern       = literal | [ "-" ] whole ".." [ "=" ] [ "-" ] whole       (* -5..=5, 0x30..=0x39 *)
              | path | "_" ;
whole         = INT | BASED ;

for_expr      = "for" [ "parallel" ] for_in { "," for_in } { "," carry } for_body ;
for_in        = IDENT "in" ( operand | operand ".." operand ) ;
loop_expr     = "loop" [ "continue_on_error" ] [ carry { "," carry } ] loop_body ;
carry         = "carry" IDENT [ ":" type_expr ] "=" operand ;
for_body      = "{" { loop_stmt } [ until_stmt { loop_stmt } ] "}" ;  (* at most one until *)
loop_body     = "{" { loop_stmt } until_stmt { loop_stmt } "}" ;      (* exactly one until *)
loop_stmt     = loop_binding | call_stmt | collect_stmt | last_stmt ;
loop_binding  = [ label ] loop_target { "," loop_target } "=" rhs ;
loop_target   = target | "next" IDENT ;
collect_stmt  = "collect" operand ;
last_stmt     = "last" operand ;                        (* contextual word, 14.1 *)
until_stmt    = "until" operand ;

handle_expr   = "handle" operand "{" { handle_arm } "}" ;
handle_arm    = handle_pat "=>" arm_body ;
handle_pat    = "ok" | ( category | "code" [ "-" ] INT | "_" ) [ "(" IDENT ")" ] ;
category      = IDENT { "." IDENT } [ "." "*" ] ;

events_expr   = "events" "{" { events_arm } "}" ;                       (* 6.5 *)
events_arm    = events_src "=>" arm_body ;
events_src    = "timeout" operand                                       (* contextual word (14.1);
                                                                           a hole "?" for its value *)
              | IDENT [ "(" IDENT ")" ] ;                               (* an element or a notifier,
                                                                           and the name of its value *)

arm_body      = yield_stmt | "{" { statement } [ yield_stmt ] "}" ;  (* one yield, last; none in a
                                                                 structure that gives nothing (6.1) *)
yield_stmt    = "yield" ( operand | "(" operand { "," operand } ")" ) ;
```

### 14.6 `panel`, `layout`, `terminals`, `outline` and `icon` sections

```ebnf
panel_section  = "panel" "{" { panel_item } "}" ;
panel_item     = ( "control" | "indicator" ) IDENT ":" IDENT [ "(" [ arg { "," arg } ] ")" ] ;

layout_section = "layout" "{" { layout_item } "}" ;
layout_item    = "frame" [ node_ref ] "size" point       (* the frame of the function, or of a structure (11);
                                                             a structure named `size`: frame size size (…) *)
               | ( "input" | "output" ) IDENT "at" number  (* a terminal, its height on its edge *)
               | "input" node_ref "." IDENT "at" number    (* a notch, its height on the edge of its structure (11) *)
               | "output" node_ref "." IDENT "at" number   (* an output of a structure, its height on its edge (11) *)
               | "node" node_ref ( "at" point [ "size" point ] [ view ] | view )   (* size: a constant (11) *)
               | "wire" terminal_ref "->" terminal_ref [ "via" point { point } ]
               | "wire" IDENT "->" "?" [ "via" point { point } ] "at" point   (* an open wire (11) *)
               | "element" IDENT "at" point [ "size" point ]   (* a panel element, 11.5 *)
               | ( "stack" | "grid" | "tabs" | "group" ) …     (* kept for the containers: read to the end of its
                                                                  line or to its closing "}", LC4006, 11.5 *) ;
view           = "view" ( "standard" | "compact" ) ;
terminal_ref   = node_ref [ "." ( IDENT [ "." INT ] | INT ) ] ;
                                           (* wire x -> sq.b, e -> e3.errs.1, x -> k.1;
                                              a start has no "." (11) *)
node_ref       = IDENT | "#" IDENT ;
point          = "(" number "," number ")" ;

terminals_section = "terminals" "{" { terminals_item } "}" ;        (* 11.2 *)
terminals_item = ( "top" | "left" ) INT                  (* the number of places of a side *)
               | ( "top" | "left" | "right" | "bottom" ) place [ "input" | "output" ] IDENT
                                                         (* a terminal on a place *)
               | "band" ( "hidden" | "inside" | "above" )
               | ( "color" | "fill" | "stroke" ) STRING ;  (* "#RRGGBB", 11.2 *)
place          = INT | "last" | "middle" ;

outline_section = "outline" "{" { outline_item } "}" ;           (* 11.4 *)
outline_item   = "path" corner corner corner { corner }  (* the body, closed *)
               | ( "top" | "left" | "right" | "bottom" ) "terminal" "{" "path" offset offset offset { offset } "}"
                                                         (* a piece at each terminal of a side *)
               | "template" IDENT ;                      (* d, primitive or block *)
corner         = "(" coordinate "," coordinate ")" [ "round" INT ] ;
coordinate     = INT | IDENT [ ( "+" | "-" ) INT ] ;     (* w, h or a terminal, 11.4 *)
offset         = "(" [ "-" ] INT "," [ "-" ] INT ")" ;

icon_section   = "icon" INT [ INT ] "{" { icon_item } "}" ;   (* width, then height *)
icon_item      = ( "rect" point point [ "radius" number ]
                 | "circle" point number
                 | "line" point point
                 | "path" STRING
                 | "text" STRING "at" point [ "size" number ] ) icon_style ;
icon_style     = [ "width" number ] [ "fill" ] [ "accent" path ] ;
```

### 14.7 Rules outside the grammar

What the grammar alone does not say:

| # | Rule |
|---|---|
| R-1 | **A path is resolved by names**: library (`visa.open`), variant (`State.Init`), field (`step.low`), error category (`io.timeout` in `errors.raise_if`) or panel element (`stop_button` in `ui.get`: a parameter of kind *element* names a panel element, or an element parameter of the function, even if an input or an output has the same name; section 10; the same for the argument of an element parameter, 10.1). Unit names are resolved only inside `[ ]` and right after a number (R-5). In a function, a value cannot have the name of a library that its file imports (`a` for `use a.b`), of a type of its library (except an opaque type or an alias of one, 3.2; the base types of 3.1 do not count, as in `time.wait(duration: duration)`), or of a panel element that is neither an input nor an output, or of an element parameter (10.1). A function or a type cannot have the name of a library that any file of its library imports (`a` for `use a.b` here too), since a type is visible in all of them: otherwise `core.Pass` in one file would depend on another file. A value can have the name of a function: as an operand the name designates the value, and in a call the function. In a path, the longest library imported comes first: with `use a.T`, `a.T.V` is `V` in that library, even if `a` has a type `T`. |
| R-2 | **An output is bound exactly once and can be read back** (`voltage` in section 12), with the type of its signature. **Exception, a name that is both input and output** (`err`): reading it designates the input; the binding `err = …` designates the output. |
| R-3 | **A sub-body can hide an outer name**: a carry (`carry err = err`), an `in` clause, a pattern or a line of an arm or a loop body. In that body, the name designates what it binds there, and outside it the outer name. None of these can take a name that R-1 refuses. In the body of the function nothing is hidden: a line with the name of an output binds that output (R-2), and a line with the name of an input alone is a value defined twice. |
| R-4 | **Binding an output, `next x = …`, `collect` or `last` does not create a node**: they are terminals (function output, carry, output array, last value). |
| R-5 | **Units**: a name right after a number is always read as a unit (`230 V`, `50 ms`); elsewhere unit names are ordinary identifiers. A unit passed as an argument is written in brackets (`core.with_unit(x, [V])`, `core.unitless(v, [mV])`, `core.with_unit(x, [m/s])`); `[x]` is read as a unit for a parameter of kind *unit*, as an array of one value otherwise; so is `[1]`, since `1` is also a unit term. In that array, `x` can name a function of the library when no value has that name, as in `[f, f]`. Elsewhere than as an argument, `[x]` and `[1]` are arrays. |
| R-6 | **`next`, `collect`, `last` and `until` appear only directly in a loop body**, never in a function body or in an arm (grammar). Each carry has exactly one `next`; a `loop` has exactly one `until` and a `for` at most one, none in a `for parallel` (grammar, 6.2, `LC4004`); `collect` and `last` lines give the outputs after the carries, in their order. An arm ends with exactly one `yield`, or none in a structure that gives nothing (6.1, grammar). The place of `next`, `collect`, `last` and `until` in the body is free; the canonical form puts them last (5.2). |
| R-7 | **The type of the branches** of a `match`, a `handle` or an `events`: same number of values, and the first branch decides the type of each. The other branches are converted to it as on any wire (3.3, 3.4): to its unit, or widened; what cannot be converted is rejected, so the order of branches can matter. A literal takes the number type of its target, an output or a carry, as on a line of its own (3.4): `gain: f32` with `gain = match c { … yield 0.5 … yield 1.5 }`. After a branch that decides, it takes the type of that branch. A literal that does not decide (an integer without a unit, `[]`, an array of only those) comes after the values that do, so it takes the type of the first branch that gives one; if none does, it takes the type of its target (`x: u8` with `x = match c { … yield 1 … yield 2 }`); without such a target, an integer is an `i32` and `[]` is an error. A wire keeps its type against the target, and so does an array that holds one (3.4), and the wire to the target is then judged as any other. |
| R-8 | **A `match` has a branch for every value.** Without `_`, an enumeration names all its variants and a boolean both `true` and `false`. An integer or a string always has `_`, even when ranges cover the whole type. `_` can share a branch with other patterns (6.1). A `_` that can catch nothing, with every variant named or both `true` and `false`, gives a warning. |
| R-9 | **No nesting of calls** (Q-5): an argument is a name, a path, a literal or a unit in brackets, never a call. A call anywhere a value is expected (an argument, `yield`, `until`, `collect`, `last`, a selector, a `carry`, an array element, a field) is `LC1004`. |
| R-10 | **A `handle` always has a `_` branch** (7.3). |
| R-11 | **One variadic parameter** per function; it follows all required parameters and precedes all parameters with a default value, which are wired by name only (5.4). Without a variadic parameter, a positional argument can wire a parameter with a default value. A variadic parameter takes positional arguments only. |
| R-12 | **The `string.format` template is a literal**, written on the node; its fields and the named arguments match exactly, and a field is `{name}` or `{name:format}` (5.4). |
| R-13 | **An external function has no body and has an output `err: error`** (4.1), with that type written as such: an alias of `error` does not do. An `extern rust` function with no output at all, which cannot fail, has none (`console.write_line`). |
| R-14 | **An icon is valid**: each side of its grid an integer from 8 to 256 written in decimal digits, `path` strings conforming to the SVG path syntax, numbers without a unit, a radius or a size above zero, `accent` token of the visual notation (section 8) but `select.stroke` and `node.active`, at most 256 shapes, and 4 096 segments and 64 KiB of path in all; a shape that leaves the grid gives a warning; an icon that is not valid is not drawn, its calls show the label (11.1). |
| R-15 | **`after:` is the order input of every call** (5.3): it takes a value, a label (`after: #beep`) or a parenthesized list of values and labels (`after: (#beep, e2)`), never a literal, and only once in a call. It counts as a named argument, so a positional one cannot follow it. A variant construction has it too. No parameter is named `after`, nor an argument of a function type. |
| R-16 | **A call alone is a statement** (`#beep: sound.beep()`, label optional): it binds none of the outputs of the node, and is meant for a function without outputs. If the function has an `err` output, the warning of 7.5 applies. A variant construction can stand alone in the same way. |
| R-17 | **A label is unique in its function** (`#close`): it designates the node in `after:` and in the `layout` section. An `after:` sees a label of its own body or of a body around it, not one inside a sub-body or a neighboring arm, whose node may not run. |
| R-18 | **Overlapping patterns**: in a `match`, overlapping literal or range patterns are an error, in one branch or in two (6.1). Numbers compare by value (`1_000` and `1000`, `-0` and `0`), and strings by their text once escapes are read, with no normalization (R-20). In a `handle`, arms may overlap and the most specific one wins: `code` > exact category > `a.b.*` > `a.*` > `_` (7.3). |
| R-19 | **A type file has no `panel`, `layout`, `terminals`, `outline` or `icon` section**: they belong to functions (section 2). |
| R-20 | **A name or a unit has one spelling.** Names of every kind and unit names are normalized when read: Unicode NFC, then U+03BC (Greek mu) becomes U+00B5 (micro sign). So `Ω` is one unit whether written U+03A9 or U+2126, `µV` one unit whether written with the micro sign or the mu, `é` one name composed or not, and a value `μ` and a value `µ` are one name. Compatibility forms (NFKC) do not apply. `fmt` writes the normalized form. The text of strings and comments is never changed; the fields and units of a `string.format` template, and the names of files and folders compared with names of the program, are read normalized. |
| R-21 | **The default value of a parameter is a constant** (section 4): a literal; a variant, with its values if it holds some (`Reading.Value(0 V)`); a struct construction with every field given (`Limits { low: 220 V, high: 240 V }`); or the name of a function, of a library or of the primitives (`core.lt`), which matches the type of the parameter as any reference does (section 4). A value inside a variant, a field or an array is an operand (R-9), so it is a literal, a variant without values or the name of a function: a default that would put a struct or a variant with values inside another cannot be written. A default reads nothing of the diagram: a value, a call of a function, `after:` or a type argument is rejected. It has the type of its parameter, with the conversions of a wire (3.3, 3.4): `v: f64[V] = 200 mV`, `t: duration = 5 s`. No constant is a `timestamp`, so a `waveform` cannot be a default. |
| R-22 | **A file bears the name of what it declares, and that name can name a file on every system.** `N.lcf` declares `fn N`, `N.lct` declares `type N`: the two names are compared after normalization (R-20), and case counts. A file of another name is an error (`LC2023`), on that file alone: a call still finds the function by the name it declares, and a copy of a function or a type in a file of another name is no second definition (`LC2013`) of the one of the same kind in its own file. Its fixes rename the declaration as the file, or the file as the declaration, each only when that name is free: a fix never leads to another error on the name (`LC2013`, `LC2014`, `LC2022` or the two below). Two functions, or two types, of one library whose names differ only by their case or their spelling cannot be two files side by side on Windows or macOS (`LC2024`); a function and a type can, since their extensions differ (`fn step`, `type Step`). A name that Windows keeps for a device (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`, whatever their case) is refused (`LC2025`): Git for Windows refuses a file or a folder of that name, extension or not, so a project that has one cannot be cloned there. The folders given to `check` and their sub-folders follow the last two rules. In the editor, renaming a function or a type renames its file: these errors come from a file copied or renamed outside it (Q-26). |
| R-23 | **The source of an arm of `events`** (6.5) is resolved as the first parameter of `ui.get` is (R-1): a panel element of the function or an element parameter, even if a value has the same name; otherwise a value that the frame of the structure sees, which must be a `notifier<T>`. An element that is an indicator or has the name of an input or an output of the function (read once, or written by it), a value of another type, a source named by two arms of one `events`, a second `timeout` arm, and an `events` with no arm are `LC4011`; a name that is neither an element nor a value, `LC2010`. The name bound in `(x)` is new in its arm, as the name of a pattern is (R-3); an arm of `timeout` binds none. |

## 15. Open questions

| # | Question | Direction |
|---|---|---|
| Q-1 | File extensions | **Settled: `.lcf` / `.lct`.** `.lct` is free in practice. `.lcf` already exists in niches: ArchiCAD libraries, CodeWarrior linker command files (NXP), Anritsu VectorStar network analyzer calibration kits. Conflict accepted: a LabCraft file is recognized by its first line, `labcraft 1` |
| Q-2 | `duration` distinct from `f64[s]`? | Yes for readability, implicit conversion between the two. **Settled in part:** a whole number of nanoseconds, rounded to the nearest from an `f64[s]`, ties to even (3.1) |
| Q-3 | Temperatures and offset units | Rule 3.3; check the case of averaging temperatures |
| Q-4 | `i64` to `f64` | Explicit, since precision can be lost |
| Q-5 | Allow nesting `core.add(core.mul(a, b), c)`? | **Settled: no in v0.** One node per line; can be added later without breaking files |
| Q-6 | Make parallelism visible in the text | **Settled: no, the diagram shows it.** Each body is a flat list of lines in canonical order (5.2): no blank line between independent branches, no `parallel` block, no comment written by the formatter |
| Q-7 | Stopping a loop on error | **Settled: stop by default** when an `error` carry holds an error, `continue_on_error` to avoid it (6.3) |
| Q-8 | Retry | Generic `retry` function or documented loop pattern |
| Q-9 | Error wire on each call: too verbose? | **Settled: explicit everywhere.** It carries the order of actions; the text matches the diagram exactly |
| Q-10 | Node identity for git merging | **Settled: by its name**, the first output or the label, with no hidden identifier (11); the editor names every node it places (visual notation, N-14), and recognizes a rename made in the text (11). To revisit if a name proves not enough |
| Q-11 | Syntax of queues and events | **Settled:** queues and notifiers are libraries of primitives, made by a node with a type argument and passed on wires (8.3, A.5); `events` is a structure whose arms name an element, a notifier or `timeout` (6.5), drawn as a `match`, rather than a node `ui.wait` that gives a number to a `match`, whose arms would read as numbers and read the value again |
| Q-12 | Unit variables in user functions | A type variable already binds a whole type with its unit (3.5); this question covers a variable for a unit alone. F# model: `fn scale<U>(x: f64[U], k: f64) -> (y: f64[U])`, inference. Also to decide: how `U` is told apart from a type variable (a bound, or its position in `[ ]`) |
| Q-13 | State machine | Reference example written (section 13): readable without dedicated syntax. To be confirmed on a larger machine |
| Q-14 | Functions passed as arguments | **Settled: typed function references in v0**, without anonymous functions or closures (section 4) |
| Q-15 | Typed configuration loading | `config.load(path) -> (steps: [Step], err: error)`: file (TOML) to declared type, precise field errors |
| Q-16 | Default values that flow like data | **Settled for v0: they flow, and `err` alone says whether a value was measured** (7.2). In `docs/rfc/check_power.lcf`, run against `libs/visa/sim/psu-timeout.toml`, the current readback times out: the verdict is `Error` and `power` is `0 W`, with `io.timeout` on `err`. Not taken: the absence of a value that skips what reads it, and an optional type (`f64[W]?`), which would say on the value what the error wire says already |
| Q-17 | Spread an array into a variadic parameter? | No in v0: call the function that takes an array (`string.join`). Spread syntax possible later |
| Q-18 | Mini-language of `string.format` fields | Settled: the form of C++20, with a name and a display unit (5.4). Left open: the inverse reading `string.scan` |
| Q-19 | Locked access to `ref<T>` | Structure that locks the reference during its body (8.1); syntax for M2. **Not built yet**: acquisition, HMI and log hold with queues and notifiers, and `ref<T>` brings the locks and the deadlocks, the largest risk of design; the language keeps it possible (8.1, the last point) |
| Q-20 | Setting a panel element from the CLI or MCP | **Settled: `--set ELEMENT=VALUE@TIME`** on the clock of the run, simulated in deterministic mode, for the elements of the function that is run; `set` in `run.start` and, in real time, `run.set_element` in MCP ([cli.md](cli.md), section 6.4; [commands.md](commands.md), section 6.4) |
| Q-21 | Default values not covered by 7.2 | **Settled for `timestamp` and function references (7.2)**: `1970-01-01T00:00:00Z`, the origin of the clock of a deterministic run; a reference that designates no function and fails when called (`core.invalid_function`). **Settled for `queue<T>` and `notifier<T>` (7.2):** an invalid handle, as for an opaque type; their functions fail with `core.invalid_queue` and `core.invalid_notifier`, and `notifier.latest`, which never fails, gives the default of `T`. Open: `ref<T>`, with its access structure |
| Q-22 | Leaving a `for` early | **Settled: `until` in a `for`** (6.2), with the meaning of the `until` of a `loop`: tested after the iteration, which `collect`, `last` and the carries keep; refused in a `for parallel`. A `break` would have been a second way to say it, and a statement in an arm, where R-6 keeps none |
| Q-23 | Unicode normalization | **Settled: one spelling (R-20).** NFC alone does not unify `µ` (U+00B5, U+03BC), hence the explicit rule; NFKC would go too far by rewriting compatibility characters |
| Q-24 | Stopping the loops of a subfunction | Panel elements belong to their call (8.2, 10): a loop in a subfunction (`wait_dut`, `settle`) does not see the caller's Stop. Pass a reference to the element, a stop token, or let a subfunction read its caller's panel? **Settled:** the element is passed, as a parameter of kind element, `stop: element bool`, that the caller wires with its own element, and the subfunction reads it with `ui.get` and writes it with `ui.set` (10.1). It is static: never a value on a wire. It is one way among others, beside a condition the subfunction computes and a `notifier<bool>` (8.3), a queue or an `events` (6.5). Open: an element as a free value (in an array, a struct, returned), which would widen 10.1 without breaking it |
| Q-25 | Fault or error at run time | **Settled: a fault** (8.2, `LC8008`) for an integer that overflows, `core.to_i32` and `core.round_to_i32` of `nan` or out of range, and a `duration` that is not finite or does not fit; and the empty separator of `string.split`. An `error` on `err` would add a terminal to every arithmetic node; a default or a value that wraps would look measured |
| Q-26 | Name of a function and name of its file | **Settled: the file bears the name of what it declares (R-22).** Option A of this question: the declaration keeps its name in the file and the format does not change; a renamed copy has one error, `LC2023`, with two fixes, since only the user knows which name was meant. Option B, the name of the file alone, was set aside: an excerpt or a diff would no longer say its name, and a file renamed outside the editor would silently break every call. A type is named exactly as a function is (`Verdict.lct`): no rule turns `StepResult` into `step_result`. Names that file systems would confuse or refuse are errors on every system (`LC2024`, `LC2025`) |
| Q-27 | From `[[f64]]` to `[f64; 2]` | Settled: `array.from_rows` and `array.to_rows` (appendix A). A constant takes the type expected if its rows have one length; an array of wires never does, so nothing fails at run time without an `err` (3.1). |
| Q-28 | Dictionary and set | Names settled: `map<K, V>` and `set<T>`, refused to types until M2 (3.2), the names of LabVIEW, Rust, Java, Go and C++ rather than `dict`. To write for M2, with the generics: the types a key can have (an `f64`? a unit?); an order of iteration that is deterministic (order of insertion, or sorted keys); `get` of a missing key, with an error category as for `array.get`; the cost of a copy on a wire (D-11); how a map is drawn and how a literal is written |
| Q-29 | Constants shared outside a function | Nothing declares a constant outside a function today: `limit = 240 V` lives in one body (5.1), so neither `math.pi` nor a limit common to several functions of a project can be written. **Option A (preferred):** a declaration of its own, one per file as for a type (R-22), named by a path (`math.pi`) and drawn as a constant, with no node; its values are those of R-21, with their units; it needs a file kind or a contextual word at the head of its file (14.1, new words). **Option B:** a function with no input (`math.pi()`), with no change to the grammar, but a node on the diagram for a fixed value. To settle with how the viewer draws a named constant that feeds several nodes |
| Q-30 | Modes of a `button` | **Settled:** `button(mode: latched \| held \| released)`, `latched` by default, judged by `check`; a command presses with `true` and releases with `false`, which a `latched` button refuses (10, [cli.md](cli.md) 6.4) |
| Q-31 | A third kind of input: recommended | Two kinds today: an input without a default is required (`LC2101` when it is not wired), one with a default is optional (visual notation 2.5). A recommended input would have a default and give a warning when it is not wired, with a mark of its own on its terminal. **Not taken for now:** no case needs it yet beyond `err`, and each kind doubles the cases to test. To reopen on a real case |

## Appendix A. Library signatures (v0)

The signatures of the library functions that this document and `examples/` use, written as
declarations without a body. Conventions:

- A signature with one type variable names it `T`, with a bound or without one (3.5); `core.mul` and `core.div`, whose
  two inputs can differ, name theirs `A` and `B`. Each stands for a whole type, unit included. When the unit of a
  result follows a rule of 3.3, the result type says it informally (`A·B`, `√T`) and a comment gives the rule.
- A parameter of kind *unit*, *category* or *element* (R-1, R-5) shows its kind in place of a type:
  `unit: kind unit`.
- `after:` (R-15) exists on every call and is not repeated.

### A.1 `core`

```text
fn core.add<T: Number>(a: T, b: T) -> (result: T)               // same dimension; unit of `a` (3.3); an integer that overflows: a fault (8.2)
fn core.sub<T: Number>(a: T, b: T) -> (result: T)               // same dimension; unit of `a`
fn core.mul<A: Number, B: Number>(a: A, b: B) -> (result: A·B)  // exponents add
fn core.div<A: Number, B: Number>(a: A, b: B) -> (result: A/B)  // exponents subtract; integers give f64 (3.4); x/0: inf or nan
fn core.abs<T: Number>(x: T) -> (result: T)                     // of a complex number: its magnitude, with no imaginary part
fn core.neg<T: Number>(x: T) -> (result: T)
fn core.sqrt<T: Number>(x: T) -> (result: √T)                   // exponents halved; rejected if odd; integers give f64
fn core.pow<T: Number>(x: T, exponent: i32) -> (result: T^exponent)   // constant exponent; integers give f64; by squaring
fn core.min<T: Number>(a: T, b: T) -> (result: T)               // same dimension; nan gives nan, -0 is below 0
fn core.max<T: Number>(a: T, b: T) -> (result: T)               // same dimension

fn core.lt<T: Number>(a: T, b: T) -> (result: bool)             // same for le, gt, ge; no complex numbers
fn core.eq<T>(a: T, b: T) -> (result: bool)                     // same for ne
fn core.and<T: Bits>(a: T, b: T) -> (result: T)                 // same for or, xor; logical on bool, bit by bit on an integer
fn core.not<T: Bits>(a: T) -> (result: T)
fn core.shl<T: Integer>(x: T, count: i32) -> (result: T)        // bits out are lost
fn core.shr<T: Integer>(x: T, count: i32) -> (result: T)        // a signed type copies its sign bit
fn core.quotient<T: Integer>(a: T, b: T) -> (result: T)         // rounded toward −∞; by 0: a fault
fn core.remainder<T: Integer>(a: T, b: T) -> (result: T)        // a − b × quotient: the sign of b
fn core.select<T>(condition: bool, if_true: T, if_false: T) -> (result: T)

fn core.with_unit(x: f64, unit: kind unit) -> (result: f64[unit])     // `core.with_unit(raw, [V])`
fn core.unitless<T: Number>(x: T, unit: kind unit) -> (result: f64)   // unit of the dimension of `x`
fn core.to_i32(x: f64) -> (result: i32)                         // narrowing (3.4), toward zero
fn core.round_to_i32(x: f64) -> (result: i32)                   // to the nearest, a half to even
fn core.to_f32(x: f64) -> (result: f32)
```

Operations on real numbers are those of IEEE 754, so `nan` compares false with everything. `core.min` and `core.max` are
its `minimum` and `maximum` (2019): a `nan` among the inputs gives `nan`, whatever their order, so that a failed
measurement does not disappear, and `-0` is below `0`. `core.pow` multiplies by squaring, from the lowest bit of the
exponent, then divides once for a negative exponent, and a complex `core.abs`, `core.sqrt` and `core.div` are fixed
sequences of such operations, so every platform gives the same bits (D-10). `core.eq` compares what values hold: numbers
as IEEE 754 does (`nan` equals nothing, `-0` equals `0`), texts and bytes by their content, arrays by their shape and their
items, structs and variants field by field, errors by category, code, message and the errors merged into them (not where
they were made), opaque values by what they designate, references by the function. `core.to_i32` and `core.round_to_i32`
of `nan` or of a value beyond the `i32` are a fault (8.2).

**Bits and integer division**. On a `bool`, `core.and`, `core.or`, `core.xor`
and `core.not` are logical; on an `Integer` (3.5), they work bit by bit, on the bits of the value in two's complement for
a signed type: `core.and(0x1234, 0x00FF)` is `0x34`, `core.not` of a `u8` 0 is 255, of an `i8` 0 is −1. `core.shl`
moves the bits toward the high end and fills with 0, and the bits that leave the type are lost, which is no overflow;
`core.shr` moves them toward the low end and fills with 0 for an unsigned type, with the sign bit for a signed one, so
that `core.shr` of an `i16` −8 by 1 is −4. A `count` at or above the width of the type gives 0, or −1 for a negative
value moved by `core.shr`; a negative `count` is a fault (8.2). `core.quotient` rounds toward −∞ and `core.remainder` is
`a − b × quotient`, so that the remainder has the sign of `b` and an index wraps the right way: `core.quotient(−7, 2)`
is −4 and `core.remainder(−7, 2)` is 1. By 0 both are a fault, and so is `core.quotient` of the lowest value of a signed
type by −1, which its type cannot hold; `core.remainder` of it by −1 is 0. `core.and`, `core.or` and `core.not` keep
their glyph on integers; `core.xor`, `core.shl`, `core.shr`, `core.quotient` and `core.remainder` have theirs in the
closed list of glyphs of the visual notation (3.2), and their block ("Blocks of the primitives", below).

`core.call` runs a function reference (section 4); its inputs after the first and its outputs are those
of the referenced function. A reference that designates no function, the default of its type, fails with
`core.invalid_function` (7.2).

```text
fn core.call(function: fn(…) -> (…), …) -> (…)
```

**Blocks of the primitives.** The D of visual notation 3.2 is written in the grammar that every library uses
(11.2, 11.4), so that a primitive is drawn by the same rules as any block. Each primitive drawn
as a D has its file in `libs/core`, holding these sections; its glyph stays in the closed list of visual notation 3.2
(N-4), drawn by the `icon` section of the file (11.1) in the manner of Tabler Icons 3.19.0 (MIT), white on the `fill`
of its family (visual notation 3.2), except the unit of `with_unit`
and `unitless`, which the call gives and which stays a text. `core.call`, without a glyph, has the ordinary block, of 40 × 40, from
`libs/core/call.lcf`, which declares its function alone, `fn call(function: fn() -> ()) -> ()`: no signature writes its other inputs
nor its outputs, whose places are those of visual notation 3.2. The
file declares the terminals of the primitive,
`extern rust(crate: "labcraft-runtime", function: "add")` then `fn add<T: Number>(a: T, b: T) -> (result: T)`, with the
types that the grammar writes: the signature that counts is the one above, whose `A·B`, `√T` and `unit: kind unit`
no file writes (a type variable stands for them, and `unit`, which is no terminal, is left out). These files are no
library: `use core` names the primitives, and `check` says nothing of them, since a file of `libs/core` as LabCraft
embeds it, known by its name and its canonical form (5.2, under the limits of the command) in whatever folder `check`
is given, is the block of a primitive and no program: a change that `fmt` undoes (a byte order mark, CR LF, the layout)
changes nothing, and changed in any other way, it is judged as any program. Two values in, on the first and the last
place, for `add`, `sub`, `mul`, `div`, `pow`, `min`, `max`, the comparisons, `and`, `or`, `xor`, `shl`, `shr`,
`quotient` and `remainder`, a block of 16 × 32 (the `fill` of the family of each, and a `stroke` of the same colour; `pow`, `shl` and `shr` name their
inputs `x` and `exponent` or `count`):

```text
terminals {
    top 1
    left 3
    left 1 a
    left last b
    right middle result
    fill "#64748B"
    stroke "#64748B"
}

outline {
    template primitive
}
```

One value in, in the middle, for `abs`, `neg` and `sqrt` (`not` names its input `a`), a block of 16 × 16:

```text
terminals {
    top 1
    left 1
    left middle x
    right middle result
    fill "#64748B"
    stroke "#64748B"
}

outline {
    template primitive
}
```

`select` keeps its inputs on the three places from the top, its condition first, as the defaults put them, 16 × 32:

```text
terminals {
    top 1
    left 3
    right middle result
    fill "#7E6B8C"
    stroke "#7E6B8C"
}

outline {
    template primitive
}
```

`to_i32`, `round_to_i32` and `to_f32` have the section of one value in with `top 2`, 24 × 16, for their glyph is a
word. `with_unit` and `unitless` have that section too, 16 high, and are a D as wide as their unit (visual notation
3.2), the only blocks whose width a `terminals` section does not give. Each file but those two ends with the
`icon` section of its glyph (11.1), drawn in a square of the lesser side of the block: 16 on the D of 16 × 32 and of
16 × 16, so that a glyph has the same size on both.

### A.2 `array`, `string`, `time`, `errors`, `ui`, `bytes`

```text
fn array.len<T>(array: [T]) -> (length: i32)
fn array.get<T>(array: [T], index: i32, err: error = none) -> (item: T, err: error)
fn array.set<T>(array: [T], index: i32, item: T,
                err: error = none) -> (array: [T], err: error)
fn array.push<T>(array: [T], item: T) -> (array: [T])
fn array.concat<T>(parts: [T]...) -> (array: [T])          // 5.4
fn array.repeat<T>(item: T, count: i32,
                   err: error = none) -> (array: [T], err: error)
fn array.slice<T>(array: [T], start: i32 = 0, length: i32 = …,
                  err: error = none) -> (array: [T], err: error)
fn array.from_rows<T>(rows: [[T]], err: error = none) -> (array: [T; 2], err: error)
fn array.to_rows<T>(array: [T; 2]) -> (rows: [[T]])
fn array.sum<T: Number>(values: [T]) -> (sum: T)
fn array.ramp<T: Number>(start: T, stop: T, count: i32,
                         err: error = none) -> (array: [T], err: error)     // integers give f64; no complex numbers
fn array.sort<T: Number>(values: [T], descending: bool = false) -> (array: [T])   // no complex numbers
fn array.reverse<T>(array: [T]) -> (array: [T])

fn string.concat(parts: string...) -> (text: string)       // 5.4
fn string.join(parts: [string]) -> (text: string)
fn string.format(template: string, …) -> (text: string)    // an input per field (5.4)

fn time.now(err: error = none) -> (timestamp: timestamp, err: error)       // always
fn time.elapsed(since: timestamp,
                err: error = none) -> (duration: duration, err: error)     // always
fn time.wait(duration: duration, err: error = none) -> (err: error)

fn string.split(text: string, separator: string) -> (parts: [string])
fn string.to_f64(text: string, err: error = none) -> (value: f64, err: error)
fn string.to_i32(text: string, err: error = none) -> (value: i32, err: error)

fn errors.make(category: kind category, code: i32 = 0,
               message: string = "") -> (err: error)
fn errors.raise_if(condition: bool, category: kind category, message: string = "",
                   err: error = none) -> (err: error)
fn errors.merge(errs: error...) -> (err: error)            // 7.4
fn errors.clear(e: error) -> (err: error)                  // 7.2; never skipped

fn ui.get<T>(element: kind element) -> (value: T)          // T: type of the element, section 10
fn ui.set<T>(element: kind element, value: T) -> (value: T)   // same; never read, T: what this node is given
```

`array.get`, `array.set` and `array.slice` fail with the category `array.index_out_of_range`. An error of
`array.set` gives the array unchanged, an `[f64; 2]` as its rows. `array.slice` goes from `start` for `length` elements: with no wire, `start`
is 0 and `length` reaches the end, and a negative value or what goes past the end is an error, whose output `array` passes
its input through, as `array.set` does (7.2). It takes
whole rows, so that a slice of an `[f64; 2]` stays an `[f64; 2]`. `array.repeat` gives `count` copies, none at 0, and
fails on a negative `count` with `array.negative_size`, giving an empty array. `array.from_rows` fails with `array.unequal_rows` on rows of
different lengths, giving an empty array, and its message says which row, with both lengths; no row at all gives an
empty array. `array.concat`, `array.push` and `array.set` on rows give an `[[f64]]`, since nothing keeps their
lengths equal, and nothing converts between the arrays of `array.concat` (3.4). With no input, `array.concat` needs its type from
what its line binds (3.5) or a type argument. `string.split` gives the parts between each separator, empty ones included (`"a,,b"` at `","` is `["a", "", "b"]`);
an empty separator splits nothing, which is a fault (8.2). `time.wait` of a negative duration waits nothing. `time.now` and
`time.elapsed` behave as functions marked `always` (7.2): with an error on `err` they still read the clock, and pass that error on.
They make none of their own: a time beyond what a `duration` holds is a fault of `time.elapsed` (8.2). `array.sum`
adds from the first item to the last. `array.ramp` gives `count` values evenly spaced, both ends included: the value at index `i`
is `start + i × (stop − start) / (count − 1)`, and the last one is exactly `stop`. `count` 1 gives `start` alone, 0 an empty array, and a
negative one fails with `array.negative_size`, giving an empty array. A `stop` below `start` gives a descending ramp; the two have the same
dimension, and the result has the unit of `start`. `array.sort` gives the values in ascending order, or in descending order, with `nan`
last in both, so that the first value is always a real extreme, and `-0` below `0`, as in `core.min`. `array.reverse` takes whole rows, as
`array.slice`: an `[f64; 2]` stays an `[f64; 2]`. `string.to_f64` and
`string.to_i32` fail with `string.parse`. Both ignore the white space around the text, any Unicode white space:
`to_f64` reads an optional sign, digits with decimals, an exponent, or `nan` and `inf` in any case, and gives the
`f64` nearest to it, ties to even; a finite text whose nearest `f64` would be infinite fails, rather than give an
infinity that would look measured, and one too small gives zero with its sign; `to_i32` reads an
optional sign and digits, in the range of `i32`. `errors.make` produces an error of the given category and
code; `errors.raise_if` produces an error of the given category when `condition` is true, `none`
otherwise. `errors.clear` gives `none`, whatever it is given (7.2).

**Blocks of `string` and `errors`.** Each primitive above of `string` and of `errors` has its file in
`libs/string` and `libs/errors`, as those of `core` drawn as a D have theirs in `libs/core` (A.1), and known as those
are: no library, no program, embedded by LabCraft and recognised by their name and their canonical form; the two
files named `to_i32`, of `core` and of `string`, each by its own text. A file declares the terminals of its primitive,
`extern rust(crate: "labcraft-runtime", function: "string.concat")` then `fn concat(parts: string...) -> (text:
string)`, with the types that the grammar writes: `string.format` declares its template alone, since an input per field
is written by no signature, and the category of `errors.make` and `errors.raise_if`, `category: kind category`, is no
terminal and is left out. Its `terminals` section gives the ordinary block of 40 × 40, `fill` and `stroke` in the colour
of its family, and its `icon` section the icon of visual notation 3.2; `concat`, `format` and `merge` start from one
place (`left 1`, their output on `right 1`) and grow by one per terminal (visual notation 3.2):

```text
terminals {
    top 4
    left 1
    right 1 text
    fill "#7F593D"
    stroke "#7F593D"
}
```

**Blocks of `array` and `time`.** Each primitive above of `array` and of `time` has its file in `libs/array` and
`libs/time`, known as those of `string` and `errors` are. A file declares the signature given here as far as the grammar
writes it, type variables included: `fn get<T>(array: [T], index: i32, err: error = none) -> (item: T, err: error)`;
`array.slice` declares its `length` with no default, since no constant says "to the end". Its `terminals` section gives
the ordinary block of 40 × 40, an output that is an array on the first place of the right side and any other value of
`array` on the second, the value of `time.now` and `time.elapsed` on the first; `array.concat` starts from one place,
as `string.concat`. Its `icon` section is the icon of visual notation 3.2.

**Blocks of `ui`.** `ui.get` and `ui.set` have their files in `libs/ui`, known as those of `string` and `errors` are. The element,
`element: kind element`, is no terminal and is left out: `fn get<T>() -> (value: T)`, `fn set<T>(value: T) -> (value: T)`. Their
`terminals` section gives a block of 40 × 24, and their `icon` section shows a front panel. Each kind of element of section 10 has
a file more for each of the two, `get_numeric.lcf`, `set_led.lcf`, which gives the icon of a node on an element of that
kind (visual notation 3.2) and repeats the terminals of `get.lcf` or `set.lcf`; it declares no primitive.

**`bytes`**: the binary data of frames and of instrument responses ([io.md](io.md)), on the type `bytes`
(3.1). A protocol is built from these, as the example Modbus TCP is: a frame is a `bytes.concat` of
fields, and a response is read field by field at its position.

```text
fn bytes.len(data: bytes) -> (length: i32)
fn bytes.concat(parts: bytes...) -> (data: bytes)             // 5.4
fn bytes.slice(data: bytes, start: i32 = 0, length: i32 = …,
               err: error = none) -> (data: bytes, err: error)
fn bytes.from_array(values: [u8]) -> (data: bytes)
fn bytes.to_array(data: bytes) -> (values: [u8])
fn bytes.from_string(text: string) -> (data: bytes)           // its UTF-8 bytes
fn bytes.to_string(data: bytes, err: error = none) -> (text: string, err: error)

fn bytes.read_u8(data: bytes, position: i32, err: error = none) -> (value: u8, err: error)
fn bytes.read_u16(data: bytes, position: i32, little_endian: bool = false,
                  err: error = none) -> (value: u16, err: error)
fn bytes.read_i16(data: bytes, position: i32, little_endian: bool = false,
                  err: error = none) -> (value: i16, err: error)
fn bytes.read_u32(data: bytes, position: i32, little_endian: bool = false,
                  err: error = none) -> (value: u32, err: error)
fn bytes.read_i32(data: bytes, position: i32, little_endian: bool = false,
                  err: error = none) -> (value: i32, err: error)
fn bytes.read_f32(data: bytes, position: i32, little_endian: bool = false,
                  err: error = none) -> (value: f32, err: error)
fn bytes.from_u8(value: i64, err: error = none) -> (data: bytes, err: error)
fn bytes.from_u16(value: i64, little_endian: bool = false,
                  err: error = none) -> (data: bytes, err: error)
fn bytes.from_i16(value: i64, little_endian: bool = false,
                  err: error = none) -> (data: bytes, err: error)
fn bytes.from_u32(value: i64, little_endian: bool = false,
                  err: error = none) -> (data: bytes, err: error)
fn bytes.from_i32(value: i64, little_endian: bool = false,
                  err: error = none) -> (data: bytes, err: error)
fn bytes.from_f32(value: f64, little_endian: bool = false) -> (data: bytes)
```

`bytes.slice` takes as `array.slice` does, and fails as it does, with `bytes.out_of_range`, giving its input. A
`read_…` reads the bytes of its type from `position`, in big endian (network order, that of Modbus) unless
`little_endian`; a position below 0, or bytes past the end, fail with `bytes.out_of_range`, and the value is 0. A
`from_…` gives the bytes of its value in its type: it takes an `i64` so that any integer wire up to `u32` goes in, and a
value out of the range of its type fails with `bytes.out_of_range`, giving empty bytes; `from_f32` rounds to the
nearest `f32`, ties to even, and gives an infinity for a value beyond it, as a conversion does (3.4); it writes any
`nan` as `7fc00000`, whatever its sign and bits, since those depend on the platform that made it. `read_f32` gives the `f32` its four bytes hold, a `nan` included. `bytes.to_string` fails with `bytes.invalid_text` on bytes that are not
UTF-8, giving `""`. The binary blocks of SCPI (`#…`) are read by `scpi.query_block` (A.3).

**Blocks of `bytes`.** Each primitive above has its file in `libs/bytes`, as those of `array` have theirs: the ordinary block of
40 × 40, an output that is `bytes` on the first place of the right side and any other value on the second, `bytes.concat` from
one place; `bytes.slice` declares its `length` with no default, as `array.slice` does. Its `icon` section is the icon of visual
notation 3.2.

### A.3 `visa` and `scpi`

```text
fn visa.open(resource: string, timeout: duration = 2 s,
             err: error = none) -> (session: visa.Session, err: error)
fn visa.close(session: visa.Session, err: error = none) -> (err: error)
fn visa.write(session: visa.Session, command: string,
              err: error = none) -> (session: visa.Session, err: error)
fn visa.read(session: visa.Session,
             err: error = none) -> (text: string, session: visa.Session, err: error)
fn visa.query(session: visa.Session, command: string,
              err: error = none) -> (text: string, session: visa.Session, err: error)

fn scpi.query_f64(session: visa.Session, command: string,
                  err: error = none) -> (session: visa.Session, value: f64, err: error)
fn scpi.check_errors(session: visa.Session,
                     err: error = none) -> (session: visa.Session, err: error)   // SYST:ERR?
```

Also ([io.md](io.md); [libs/visa](../libs/visa/README.md) for the transports):

```text
fn visa.write_bytes(session: visa.Session, data: bytes,
                    err: error = none) -> (session: visa.Session, err: error)
fn visa.read_bytes(session: visa.Session, count: i32,
                   err: error = none) -> (data: bytes, session: visa.Session, err: error)
fn visa.set_serial(session: visa.Session, baud: u32 = 9600, data_bits: u8 = 8,
                   parity: serial.Parity = serial.Parity.None,
                   stop_bits: serial.StopBits = serial.StopBits.One,
                   flow: serial.Flow = serial.Flow.None,
                   dtr: bool = true, rts: bool = true,
                   err: error = none) -> (session: visa.Session, err: error)
fn visa.resolve(resource: string,
                err: error = none) -> (route: visa.Route, err: error)   // native

fn scpi.query_i32(session: visa.Session, command: string,
                  err: error = none) -> (session: visa.Session, value: i32, err: error)
fn scpi.wait_complete(session: visa.Session,
                      err: error = none) -> (session: visa.Session, err: error)   // *OPC?
fn scpi.event_status(session: visa.Session,
                     err: error = none) -> (session: visa.Session, status: i32, err: error)   // *ESR?
fn scpi.status_byte(session: visa.Session,
                    err: error = none) -> (session: visa.Session, status: i32, err: error)    // *STB?
fn scpi.query_block(session: visa.Session, command: string,
                    err: error = none) -> (session: visa.Session, data: bytes, err: error)
```

The types of `visa`, in `libs/visa`:

```text
type Session = enum {
    Closed,
    Tcp(net.connection),
    Serial(serial.port),
    Simulated(visa.sim.instrument),
}

type Route = enum { Simulated(string), Tcp(Address), Serial(string) }

type Address = struct { host: string, port: u16 }
```

**`visa` is written in LabCraft**, over `net`, `serial` and its
sub-library `visa.sim`, the native simulator of the instruments of a simulation file
([libs/visa](../libs/visa/README.md)). Only `visa.resolve` is
native: it says where a name goes in the run (io.md 3), by the code that `--allow-hardware` reduces a name with. A
session is the enumeration `visa.Session`, not an opaque type, so that each function of `visa` chooses the transport of
its session with a `match`; `Closed`, its default value, is a session never opened, on which every call but `close` fails with
`visa.invalid_session`; `close` succeeds. `visa.close` is no `always` function, since none written in LabCraft is (7.2): its body runs
even after an error, and the close of each transport is `always`. `visa.query` is a `visa.write` and then a
`visa.read`, marked `atomic` in the manifest of `visa`: it holds its session from the write to the read (8.1), as
each function of `scpi`, all marked `atomic`, holds it for its body. `scpi.wait_complete` waits,
within the timeout of the session, for the `1` of `*OPC?`, read as `string.to_i32` reads an integer (A.2: `+1` and ` 1`
are 1), and fails with `scpi.unexpected_response` on any other answer, text that is no integer included; `scpi.event_status` and `scpi.status_byte` are `scpi.query_i32` of `*ESR?` and `*STB?`, whose bits the program
reads with `core.and` (A.1). `scpi.query_block` writes the command, then reads a definite-length block of IEEE 488.2
with `visa.read_bytes`: `#`, one digit n from 1 to 9, n digits of a length, that many bytes, and the `\n` after them,
or `\r\n` as `visa.read` takes them; it gives the bytes, and fails with `scpi.unexpected_response` on anything else (an
indefinite block `#0` included); what is left of such an answer is then read up to its `\n`, unless that `\n` was read
already, so that the next query reads its own answer, and an error of that read goes in the `others` of the
`scpi.unexpected_response`. A length above 16 MiB, the bound of `visa.read`, is `io.too_long`, and the
block is not read. Bytes that do not all come within the timeout of the session, a block shorter than its length
included, are the `io.timeout` of `visa.read_bytes`: a real instrument cannot tell a short block from a slow one, and
nothing more is read, so what came of the answer may still wait in the session, for the next read to take. All are written in LabCraft over `visa`, `string` and `bytes`, as `query_f64` is. The functions
of `net`, `serial`, `file` and `csv` are on their pages: [libs/net](../libs/net/README.md),
[libs/serial](../libs/serial/README.md), [libs/file](../libs/file/README.md), [libs/csv](../libs/csv/README.md).

`scpi` is written in LabCraft over `visa`, in `libs/scpi`:
`query_f64` is a `visa.query` followed by `string.to_f64`.

**Their blocks.** The manifests of `visa` and `scpi` hold a `[mask]` (11.3): the band `VISA` or `SCPI`, its
`color` and the `stroke` of their blocks. Each function of theirs ends with a `terminals` section, 40 × 40 with no top
side (`left 4`, the value on the second place of the right side, the command and every input with a default but `err` on the
bottom side, which `top 8` makes 72 wide for `visa.set_serial`), and an `icon 60 40` section (11.1), as visual
notation 3.2 draws them. The functions of `net`, `serial`, `file`, `csv` and `console` have theirs in the same
way, with the bands `NET`, `SER`, `FILE`, `CSV` and `CONS`; `top 10` makes `serial.open` 88 wide.

### A.4 Libraries of the examples

`dmm_driver`, `relays`, `psu`, `results_log` and `modbus_tcp` belong to the examples (section 13; io.md 10
for `modbus_tcp`), not to the libraries shipped with LabCraft. They are sub-folders of `examples/`: `dmm_driver`,
`relays` and `psu` written in LabCraft over `visa` and `scpi`, like real drivers; `results_log`, which writes a
file, as an `extern rust` function, whose native body, in its crate
`labcraft-results-log`, keeps the results in memory, and the report of the run shows them (`logs`,
commands.md 7). `modbus_tcp` is the model of a protocol written in LabCraft over `net` and `bytes`
([io.md](io.md) 10): function code 3, read holding registers; a response whose function code has its high bit set gives
the error `modbus_tcp.exception`, with the exception code as its code, and one that is not function 3 with two bytes
per register `modbus_tcp.invalid_response`; its simulated servers are
`examples/modbus_tcp/server.toml` and `exception.toml`.

```text
fn modbus_tcp.read_holding_registers(connection: net.connection, unit: u8 = 1, first: u16 = 0,
                                     count: u16 = 1, transaction: u16 = 1, err: error = none)
                                     -> (registers: [u16], connection: net.connection, err: error)
fn modbus_tcp.read_from(host: string, port: u16 = 502, unit: u8 = 1, first: u16 = 0, count: u16 = 1,
                        err: error = none) -> (registers: [u16], err: error)
fn dmm_driver.read_dc_volts(session: visa.Session,
                            err: error = none) -> (volts: f64[V], session: visa.Session, err: error)
fn relays.apply(bank: relays.Bank, route: string,
                err: error = none) -> (bank: relays.Bank, err: error)
fn psu.set_voltage(source: psu.Session, voltage: f64[V],
                   err: error = none) -> (source: psu.Session, err: error)
fn results_log.append_csv(results: [results_log.StepResult], err: error = none) -> (err: error)
```

The libraries `instrument` (6.3), `sound` and `lamp` (5.3) are illustrative and have no signatures
here. The signatures of `config` (Q-15) are not written yet.

### A.5 `queue` and `notifier`

The channels between loops (8.3). `= …` marks a `timeout:` whose absence means no bound, as `length` of
`array.slice` means the end (A.2): no constant says "for ever".

```text
fn queue.new<T>(capacity: i32, err: error = none) -> (queue: queue<T>, err: error)
fn queue.enqueue<T>(queue: queue<T>, value: T, timeout: duration = …,
                    err: error = none) -> (err: error)
fn queue.dequeue<T>(queue: queue<T>, timeout: duration = …,
                    err: error = none) -> (value: T, err: error)
fn queue.close<T>(queue: queue<T>, err: error = none) -> (err: error)   // always

fn notifier.new<T>(initial: T) -> (notifier: notifier<T>)
fn notifier.send<T>(notifier: notifier<T>, value: T, err: error = none) -> (err: error)
fn notifier.latest<T>(notifier: notifier<T>) -> (value: T)
fn notifier.wait<T>(notifier: notifier<T>, timeout: duration = …,
                    err: error = none) -> (value: T, err: error)
```

`T` of a queue comes from its type argument or from what its line binds (3.5): `queue.new<f64[A]>(capacity: 1000)`;
that of a notifier also from `initial:`. A `queue<T>` that reaches a function gives its `T` to each call that takes it:
`queue.enqueue` of an `f64[mA]` into a `queue<f64[A]>` converts as a wire does (3.3). `queue.new` fails with
`queue.invalid_capacity` on a capacity below 1, giving an invalid handle. `queue.enqueue` and `queue.dequeue` fail with
`queue.timeout` and `queue.closed` (8.3), `queue.dequeue` then giving the default of `T`; `notifier.wait` fails with
`notifier.timeout`, giving the value the notifier holds. On an invalid handle (7.2), each fails at once, whatever its
`timeout:`, with `core.invalid_queue` or `core.invalid_notifier`, but `notifier.latest`, which gives the default value
of `T`. `queue.close` is a primitive that
behaves as a function marked `always` (7.2): it runs after an error on `err` and passes that error on, in preference
to its own. A function that holds one of these calls but `queue.new`, `queue.close`, `notifier.new`, `notifier.send` and
`notifier.latest` cannot be marked `atomic` nor be reached from one (8.1, `LC4010`).

**Their blocks.** Each has its file in `libs/queue` and `libs/notifier`, as those of `string` and `errors` have theirs
(A.2), in the colour of a channel (visual notation 3.2, 4.1); the type argument of `queue.new` and `notifier.new` is
written as text on the block, under its icon (visual notation 3.2), and chosen from the list of types by the gesture
that drops it (visual notation 2.6).
