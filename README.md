# Minnow

Minnow is a Rust library for encoding structs and enums as compact binary
messages. It was originally developed for underwater acoustic communications,
where bandwidth is limited and a message often has to fit in a single packet.

If you know the range of values a field can take or the precision you need
to keep, Minnow can use that information to reduce the size of the message.
When every field has a size limit, Minnow can tell you how much space
to reserve for the entire message before you encode it.

## Example

A navigation report gives a vehicle's position relative to a local origin.
The horizontal coordinates need to cover 10 km in either direction with a
resolution of 10 cm. For depth, the nearest metre is sufficient.

In Rust, all three coordinates can be `f64`. The `#[encode]` attributes
specify the range in metres and the number of decimal places to keep when
sending each coordinate.

```rust
use minnow::{Bounded, Encodeable};

#[derive(Debug, PartialEq, Encodeable)]
struct NavigationReport {
    #[encode(float(min = -10_000.0, max = 10_000.0, precision = 1))]
    x: f64,
    #[encode(float(min = -10_000.0, max = 10_000.0, precision = 1))]
    y: f64,
    #[encode(float(min = -5_000.0, max = 0.0, precision = 0))]
    z: f64,
    vehicle_class: Option<VehicleClass>,
    battery_ok: Option<bool>,
}

#[derive(Debug, PartialEq, Encodeable)]
enum VehicleClass {
    Auv,
    Usv,
    Ship,
}

assert_eq!(NavigationReport::size_report().total_bytes(), 7);

let report = NavigationReport {
    x: 450.0,
    y: 550.0,
    z: -100.0,
    vehicle_class: Some(VehicleClass::Auv),
    battery_ok: Some(true),
};

let bytes = report.encode_bytes().unwrap();
let decoded = NavigationReport::decode_bytes(&bytes).unwrap();
assert_eq!(decoded, report);
```

Every report described by this type fits in seven bytes, including the
optional vehicle class and battery status. The sender and receiver must
agree on the field order, enum variant order and field settings. Minnow
doesn't send this information with each message.

## Reading a size report

Run `cargo run --example navigation_report` to see the contribution of
each field.

```text
total: 51.09 bits (7 bytes)
  x: 17.61 bits
  y: 17.61 bits
  z: 12.29 bits
  vehicle_class: 2.00 bits
  battery_ok: 1.58 bits
```

The battery status illustrates why some of these figures are fractional.
The three possible values are `Some(true)`, `Some(false)` and `None`.
Allocating two bits to each battery reading leaves one of the four bit
patterns unused. Five readings would take ten bits this way. Yet there
are only 3⁵ = 243 possible combinations, so a single byte could represent
them all.

Minnow uses [arithmetic coding](https://github.com/danieleades/arithmetic-coding)
to encode the fields together. This lets the cost of a three-way choice
approach `log₂(3)`, or about 1.58 bits, over a series of choices.

The bit counts show the ideal cost of each field and are useful when
deciding where to reduce precision. For a packet size limit, use
`total_bytes()`. It accounts for rounding in the arithmetic coder and
the bits needed to finish the message. The actual encoding can be shorter.

## Field settings

Most fields use their type's default settings. You can override them on
individual struct fields and enum payloads.

| Rust type | Example attribute | Effect |
| --- | --- | --- |
| `u8` | `#[encode(int(min = 0, max = 100))]` | A whole percentage from 0 to 100 |
| `f64` | `#[encode(float(min = -40.0, max = 80.0, precision = 1))]` | A temperature rounded to the nearest tenth of a degree |
| `String` | `#[encode(string(max_length = 24))]` | Up to 24 UTF-8 bytes |
| `Vec<NavigationReport>` | `#[encode(seq(max_len = 16))]` | A count followed by up to 16 reports |

Integers up to 32 bits default to their full range. Give `i64` and `u64`
an explicit range. Arrays use the same settings for every element and
omit the count because their length is fixed.

By default, encoding a number outside its declared range returns an error.
For a sensor that saturates at its limits, you can add `clamping` to an
`int` or `float` attribute. Minnow always rejects non-finite floats and
strings or vectors that exceed their length limits.

For enums and `Option<T>`, Minnow weights each variant according to the
number of values it can carry. In the example, `Some` can carry any of
three vehicle classes and `None` represents a single choice. Together
they cost two bits. If you know one variant occurs more often, you can
give it a larger weight with `#[encode(weight = 100)]`. This can reduce
the average message size while increasing the worst case.

The [derive reference](https://docs.rs/minnow/latest/minnow/derive.Encodeable.html)
covers custom field models and types without a fixed size limit.

## Message boundaries and integrity

Pass one complete message to `decode_bytes`. The decoder checks that the
length falls within the bounds for the type. A truncated message can still
pass this check and decode to a different value because the arithmetic
decoder treats missing bits as zeros. Use framing to separate messages
and a checksum if you need to detect accidental corruption.

If you're upgrading from a version of Minnow that used arithmetic-coding
0.5, update both ends together. The encoder now needs fewer bits to finish
some messages. For example, a full-range `u32` takes four bytes and `()`
takes none. A reader using the old length bounds may reject a shorter
message, and a new reader may reject an older message with extra padding.

## Comparison with DCCL

[DCCL](https://libdccl.org/) is a compact message encoding library also
used in underwater communications. Its [default codecs in DCCL 3](https://libdccl.org/3.0/codecs.html)
allocate a whole number of bits to each field. For the navigation report
above, that works out to 18 bits for each horizontal coordinate, 13 for
depth and two for each optional field. The total is 53 bits, so a single
report fits in seven bytes with either library.

The difference becomes visible when several vehicles' reports share a
message. The following example allows up to 16 reports and includes the
report count, which takes five bits under the DCCL rules.

| Reports | Minnow sample | Minnow upper bound at this count | DCCL 3 calculated size |
| ---: | ---: | ---: | ---: |
| 1 | 7 bytes | 8 bytes | 8 bytes |
| 5 | 33 bytes | 33 bytes | 34 bytes |
| 10 | 65 bytes | 65 bytes | 67 bytes |
| 16 | 103 bytes | 103 bytes | 107 bytes |

Run `cargo run --example dccl_comparison` to reproduce the table. The
example encodes one sample per row with Minnow and calculates the DCCL
size from the field widths above. All figures exclude message identifiers
and transport framing.

## Licence

Minnow is available under the GNU GPL v3. An MIT licence is available
by commercial arrangement.
