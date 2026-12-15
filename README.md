# Minnow

Minnow serialises Rust values into compact binary messages. It was designed
for underwater acoustic links, where a message has to fit a small, fixed
budget. Derive `Encodeable` to describe the values each field can take.
For bounded schemas, `size_report().total_bytes()` tells you how much space
to reserve before you encode anything.

Minnow uses [arithmetic coding](https://github.com/danieleades/arithmetic-coding)
to share fractional bits across fields. In the [navigation example](#comparing-payload-sizes-with-dccl),
one report takes seven bytes with either codec. A fleet of 16 fits in
103 bytes with Minnow, compared with 107 using the DCCL 3 default field rules.

## Licensing

This project is publicly available under the GNU General Public License v3.0. It may optionally be distributed under the permissive MIT license by commercial arrangement.

## Quick start

```rust
use minnow::Encodeable;

#[derive(Debug, Encodeable, PartialEq)]
pub struct NavigationReport {
    #[encode(float(min = -10_000.0, max = 10_000.0, precision = 1))]
    pub x: f64,
    #[encode(float(min = -10_000.0, max = 10_000.0, precision = 1))]
    pub y: f64,
    #[encode(float(min = -5_000.0, max = 0.0, precision = 0))]
    pub z: f64,
    pub vehicle_class: Option<VehicleClass>,
    pub battery_ok: Option<bool>,
}

#[derive(Debug, Encodeable, PartialEq)]
pub enum VehicleClass {
    Auv,
    Usv,
    Ship,
}

let input = NavigationReport {
    x: 450.0,
    y: 550.0,
    z: -100.0,
    vehicle_class: Some(VehicleClass::Auv),
    battery_ok: Some(true),
};

let compressed = input.encode_bytes().unwrap();
assert_eq!(compressed.len(), 7);
let output = NavigationReport::decode_bytes(&compressed).unwrap();

assert_eq!(input, output);
```

Minnow requires **Rust 1.100 or newer**. Decoding returns a `Result` and checks the schema’s length window. Some corrupt or truncated messages still decode successfully. See [Integrity](#integrity).

`NavigationReport` above encodes to **7 bytes** — see [How Minnow compresses](#how-minnow-compresses) for exactly why.

## How Minnow compresses

Minnow's compression rests on one idea: every encodeable type `T` has a
**weight** `W(T)` — the number of distinct values it can encode — and a uniform distribution over these values has ideal cost `log₂ W(T)` bits.

### Weights are a semiring

| Type | Weight |
|---|---|
| leaf model (`bool`, quantised `f64`, bounded integer, …) | the model's denominator `N` |
| product (struct, tuple, `[T; N]`) | `∏ W(fieldᵢ)` |
| sum (enum, `Option<T>`) | `Σ W(variantᵥ)` |
| bounded sequence (`Vec<T>`, `String`, max length `L`) | `Σ_{k=0}^{L} W(T)^k` |

Structs multiply their fields' weights together (a product type — more
fields means more distinguishable combinations). Enums add their variants'
weights (a sum type — a value is *one* variant *or* another). This is a
commutative semiring homomorphism into the natural numbers, and the size
report (`size_report()`) is its image under `w ↦ log₂ w`, which turns
products into sums of bit counts and turns the enum sum rule into a
per-variant cost — see [`Weight`](https://docs.rs/minnow/latest/minnow/struct.Weight.html)
and [`SizeReport`](https://docs.rs/minnow/latest/minnow/struct.SizeReport.html).

### Weighted discriminants and ideal minimax cost

A naive enum encoding assigns every variant the same discriminant cost
(`log₂(variant count)` bits) regardless of how much each variant's payload
actually varies. Minnow instead encodes the discriminant with a **weighted**
model: the arithmetic coder's interval is split into `k` sub-intervals whose
*widths* are proportional to each variant's payload weight, rather than all
being equal. Concretely, for a total `S = Σᵥ W(v)`, variant `v` gets an
interval of width `W(v)`, so:

```text
cost(discriminant of v) = log2(S / W(v))
cost(payload of v)      = log2(W(v))
total                   = log2(S)          — the same, for every v
```

With uniform payloads and exact weights this equalises ideal costs at
`log₂ W(T)`, minimising the largest ideal cost. The derive macro calculates
these weights automatically. Rescaling large weights, variable-length models,
integer arithmetic and termination can change the actual length.
See [Size reports](#size-reports) for the wire guarantee.

**Worked example** — `Option<VehicleClass>`, where `VehicleClass` has three
unit variants (`W(VehicleClass) = 3`):

* **Naive, uniform discriminant** (a 50/50 `None`-vs-`Some` bit, then the
  payload if present): `1 + log₂(3) ≈ 2.58` bits worst case.
* **Weighted discriminant** (what the derive actually emits: `{None: 1,
  Some: 3}`, total `S = 4`): every value — `None`, `Some(Auv)`,
  `Some(Usv)`, `Some(Ship)` — costs exactly `log₂(4) = 2.0` bits.

See `examples/weighted_enum.rs` for this worked example as runnable code
(it asserts the 2.0-bit figure), and `tests/size_law.rs` for the same
assertion as a regression test.

### Comparing payload sizes with DCCL

The quick-start report has an ideal cost of **51.09 bits**. The
[DCCL 3 default codecs](https://libdccl.org/3.0/codecs.html) allocate whole
bits per field. The two coordinates use 18 bits each, depth uses 13 and
each optional field uses two bits. That adds up to **53 bits**.
Both reports fit in seven bytes. Fractional savings become more useful
when several reports share a message.

The example below encodes a fleet of up to 16 reports. Both payloads
include the count. DCCL uses [five bits for the 17 possible lengths](https://github.com/GobySoft/dccl/blob/3.0.17/src/field_codec.h#L457-L458).
Minnow encodes the length in the same arithmetic stream as the reports.
The comparison excludes message identifiers and transport framing on
both sides. A one-byte message ID adds one byte to each size.

| Reports in fleet | DCCL 3 formula (bytes) | Minnow sample (bytes) | Minnow upper bound at this count (bytes) |
| ---: | ---: | ---: | ---: |
| 1 | 8 | 7 | 8 |
| 5 | 34 | 33 | 33 |
| 10 | 67 | 65 | 65 |
| 16 | 107 | 103 | 103 |

For ten reports, DCCL needs `5 + 10 × 53 = 535` payload bits, rounded up
to 67 bytes. Minnow needs at most 65 bytes. For a fleet containing one
report, the sample uses seven bytes, but the bound allows eight. A
standalone report has no count field.

Run `cargo run --example dccl_comparison` to reproduce the table. The
example measures one deterministic Minnow message per row and calculates
the bounds separately. The DCCL column follows the default field rules
with all fields in the body. These figures compare payload sizes only. They use a formula for DCCL 3
and make no claim about custom codecs or encoding speed.

### Manual weights: optimising for a known prior

`#[encode(weight = N)]` on an enum variant overrides its automatic
(payload-cardinality) discriminant weight. To minimise expected ideal
discriminant cost, choose weights proportional to variant occurrence
probabilities. This can increase the worst-case size.

For example, biasing a two-variant enum so one variant is a thousand times
more likely than the other:

```rust
use minnow::{Bounded, Encodeable};

#[derive(Debug, Encodeable)]
enum Reading {
    #[encode(weight = 1000)]
    Common,
    Rare,
}

// Cardinality is unchanged (still 2 distinct values) — only the *coding*
// cost shifts.
assert_eq!(<Reading as Bounded>::weight(&()).get(), 2);

// `Common` costs log2(1001/1000) ≈ 0.0014 bits; `Rare` costs log2(1001) ≈
// 9.97 bits. An array of all-`Common` values now encodes far smaller than
// an array of all-`Rare` values, even though both are the "same type".
```

See `tests/manual_weight.rs` for this example exercised end-to-end
(including the round trip and the size comparison on repeated values).

### Sequences: a deliberate exception

For `Vec<T>` and `String`, Minnow does **not** use a cardinality-weighted
length the way it does for enum discriminants. A weighted length would make
every value of `Vec<T>` cost exactly `log₂ W(Vec<T>)` bits — matching the
enum scheme's minimax optimality — but nearly all of that cardinality lives
in the longest possible sequence (`k = L`), so the **empty** sequence would
cost almost as much as the **longest** one. That defeats the entire purpose
of a variable-length field: short values should be cheap.

Instead, Minnow prefixes a sequence with a **uniform** length symbol over
`0..=L` (`log₂(L + 1)` bits), then encodes that many elements at their own
per-element cost:

```text
worst_case_bits(Vec<T>) = log2(L + 1) + L * worst_case_bits(T)
best_case_bits(Vec<T>)  = log2(L + 1)                            (the empty sequence)
```

For example, a sequence of up to ten uniformly modelled elements pays
`log₂(11) ≈ 3.46` ideal bits for its length. An empty sequence pays only
that cost. A full sequence pays that cost plus ten elements.

`String` is modelled as exactly this sequence scheme over raw UTF-8 bytes
(`SeqModel<IntModel<u8>>` under the hood, `max_length` in **bytes**, each
byte uniform over all 256 values); an alphabet-restricted model (e.g.
printable ASCII) would shrink the per-byte cost below 8 bits but
is not implemented here.

## Size reports

`Bounded::size_report()` returns a [`SizeReport`] tree describing the
worst-case encoded size of a schema, broken down per field/variant — this
answers "how big can this message get?" without having to encode a worst-case
value by hand. Running `examples/navigation_report.rs`:

```text
size report:
total: 51.09 bits (7 bytes)
  x: 17.61 bits
  y: 17.61 bits
  z: 12.29 bits
  vehicle_class: 2.00 bits
  battery_ok: 1.58 bits
```

`total_bits()` and the best/worst bit methods describe ideal model costs.
Use `total_bytes()` for a guaranteed upper bound on the actual byte length.
`Bounded::wire_bounds` supplies the same window to the decoder.

Each symbol narrows an integer interval. Rounding errors can accumulate,
especially near the denominator limit. Minnow bounds the interval change
using fixed-point arithmetic and independently bounds whole-bit shifts.
It takes the tighter upper bound at the message boundary, reserves up to
two final bits for the entire message, then rounds up to bytes.

The actual ending uses zero, one or two bits, depending on the final
interval. A full-range `u32` leaves the coder with a full interval after
32 bits, so the encoder can stop there. **It writes four bytes.** The
general bound still reserves five. Unit `()` can encode to an empty
buffer. Byte alignment alone does not tell the coder whether it can stop.

**Compatibility.** Earlier versions always added two final bits. Readers
that enforce the old minimum length may reject shorter messages. When
using `EncodeVisitor` directly, call `finish(self)` to recover the writer,
then align it if your format requires whole bytes.

Hand-written `Bounded` implementations default to one uniform symbol.
For other models, implement `wire_bounds` using the actual symbol widths,
`then` for products, `either` for alternatives and `repeat` for arrays.
A custom report must carry the same bounds.

## Bounded and unbounded models

The trait surface splits Minnow's two promises apart, in the spirit of
`Iterator`/`ExactSizeIterator`:

* **`Encodeable`** is the codec: a `Config` plus encode/decode. It says
  nothing about size — open-ended varints, unbounded sequences, and adaptive
  models are all expressible at this tier.
* **`Bounded: Encodeable`** is the budget guarantee: `weight()`, `wire_bounds()`,
  `worst_case_bits()`/`best_case_bits()`, and `size_report()`. Everything
  DCCL-like — capacity planning, the pre-decode length window — lives here.

Boundedness propagates through the type system. `#[derive(Encodeable)]`
emits both impls, and the `Bounded` impl requires every field type to be
`Bounded` — so a schema that contains even one unbounded field simply *does
not implement* `Bounded`: calling `size_report()` on it is a **compile
error**, not a runtime `None`, and the budget guarantee cannot silently
disappear. A schema with an unbounded field must acknowledge the missing
budget explicitly with a container-level opt-out:

```rust,ignore
#[derive(Encodeable)]
#[encode(unbounded)]        // no `Bounded` impl is generated
pub struct Telemetry {
    pub healthy: bool,
    pub uptime_seconds: Varint,   // some type implementing only `Encodeable`
}
```

The from-bytes decode entry points follow the same split: `decode_bytes` /
`decode_bytes_with_config` validate the input length against the schema's
provable window first, so they require `Bounded`; an unbounded schema (which
has no window) decodes via the explicitly-named
`decode_bytes_unvalidated` / `decode_bytes_unvalidated_with_config`, whose
integrity caveats are documented on the trait. An `#[encode(unbounded)]`
*enum* must also give every variant an explicit `#[encode(weight = N)]`,
since automatic discriminant weighting uses payload cardinalities — exactly
what an unbounded payload doesn't have.

No unbounded leaf models ship with the crate yet (bounded budgets are
Minnow's point); the tier exists so they *can* — see
`tests/unbounded.rs` for a hand-written open-ended varint exercising it
end-to-end.

## Supported types and attribute forms

A field (struct field, or enum-variant field/payload) carries at most one
`#[encode(...)]` attribute naming its runtime configuration. No attribute
means `Config::default()`.

| Rust type | `#[encode(...)]` form | Weight | Notes |
|---|---|---|---|
| `bool` | *(none)* | `2` | uniform coin flip |
| `f64` | `float(min = a, max = b, precision = p)` | `round((b − a) · 10^p) + 1` | lossy quantisation to `p` decimal digits (`p` may be negative); `Default` spans ±1,000,000 at precision 0 |
| `u8`, `u16`, `u32`, `i8`, `i16`, `i32` | `int(min = a, max = b)` | `b − a + 1` | `Default` spans the type's full native range |
| `u64`, `i64` | `int(min = a, max = b)` | `b − a + 1` | no `Default`: the full native range (`2^64`) exceeds the coder's precision bound |
| `String` | `string(max_length = n)` | bounded byte-sequence weight | UTF-8 bytes, uniform over 256 per byte, `n` in bytes |
| `Vec<T>` | `seq(max_len = n)` or `seq(max_len = n, elem = <expr>)` | `Σ_{k=0}^{n} W(T)^k` | uniform length prefix (see "sequences" above); `elem` may be omitted when `T::Config: Default` |
| `Option<T>` | *(automatic)* | `1 + W(T)` | weighted discriminant — no annotation needed |
| enum (unit / tuple / struct variants) | per-field/payload attributes, plus optional `weight = N` per variant | `Σ W(variant)` | weighted discriminant by default; `weight` overrides it (see "manual weights" above) |
| struct / tuple struct | per-field attributes | `∏ W(field)` | product rule |
| `[T; N]` | the element's own attribute, applied once | `W(T)^N` | fixed-size array |
| `()` / unit struct / unit variant | *(none)* | `1` | zero bits on the wire |
| any type implementing `Encodeable` | `config = <expr>` | user-defined | the escape hatch every other form is sugar for — an arbitrary Rust expression evaluated as the runtime config |

## Encode-domain semantics: errors, not silent coercion

A value outside its model's configured range **fails to encode** with a typed
`EncodeError::OutOfRange` rather than being silently coerced. The distinction
Minnow draws is between two kinds of loss:

- **In-range quantisation** (450.03 → 450.0 at `precision = 1`) always
  happens and is not an error: its loss is bounded by half a quantisation
  step, which the schema explicitly declares.
- **Out-of-range coercion** (12 000 clamped to a declared maximum of 10 000)
  has *unbounded* loss and delivers plausible-but-wrong data to the receiver,
  so it is an error unless a field explicitly opts in.

Fields backed by naturally saturating sources (sensor channels) can opt into
clamping — `FloatModel::new(…)?.clamping()`, `IntModel::new(…)?.clamping()`,
or the `clamping` flag in the derive attributes:

```rust,ignore
#[encode(float(min = -10_000.0, max = 10_000.0, precision = 1, clamping))]
pub x: f64,
```

NaN and infinite floats are an `EncodeError::NonFinite` in every mode (no
nearest representable value exists), and a `Vec`/`String` longer than its
`max_len` is an `EncodeError::TooLong` (truncation would drop elements, which
is not a nearest-value projection — there is no clamping mode for sequences).

## Integrity

Minnow's arithmetic-coded output is **not self-validating**. An
arithmetic-coded stream is not self-delimiting the way, say, a
length-prefixed or tag-delimited format is: almost every byte string of a
plausible length decodes to *some* value of the schema, valid or not.

Two mitigations are built in, but neither is a full checksum:

* **Length window.** Before decoding, `decode_bytes` validates the input's
  length against the integer coder bounds. This can detect some truncations
  and padding. Variable-length fields and skewed probabilities can leave a
  wide window. Unbounded decoding skips this check.
* **Symbol validation.** A decoded discriminant or length outside its
  model's valid range is reported as [`DecodeError::InvalidSymbol`] rather
  than causing undefined behaviour or an out-of-bounds access — but a
  corrupt stream that happens to decode to *in-range* symbols throughout
  will decode to `Ok` with a silently wrong value.

Applications that need genuine end-to-end integrity — detecting bit flips,
partial corruption, or tampering — should wrap Minnow's output in their own
outer framing (e.g. a CRC or cryptographic checksum over `encode_bytes()`'s
output).

[`SizeReport`]: https://docs.rs/minnow/latest/minnow/struct.SizeReport.html
[`DecodeError::Length`]: https://docs.rs/minnow/latest/minnow/enum.DecodeError.html#variant.Length
[`DecodeError::InvalidSymbol`]: https://docs.rs/minnow/latest/minnow/enum.DecodeError.html#variant.InvalidSymbol
