//! Derive macro for the [Minnow](https://github.com/danieleades/minnow) crate

#![deny(clippy::all, clippy::cargo)]
#![warn(clippy::pedantic)]
// `darling` uses `syn` 2, while the `minnow` and `trybuild` development
// dependencies currently bring in `syn` 3 through `thiserror` and `serde`.
// Both versions are upstream implementation details and coexist only in the
// derive crate's all-targets test graph.
#![allow(clippy::multiple_crate_versions)]

use darling::{FromDeriveInput, export::syn};
use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::Span;
use process::process;
use quote::quote;
use syn::parse_macro_input;

// `needless_continue` fires inside darling's `FromDeriveInput` expansion
// (triggered by the `and_then` hook on `parse::Receiver`), not in code this
// crate controls; an item-level `allow` does not reach the expansion.
#[allow(clippy::needless_continue)]
mod parse;
mod process;
mod write;

/// Derives [`Encodeable`](https://docs.rs/minnow/latest/minnow/trait.Encodeable.html)
/// (the codec) and [`Bounded`](https://docs.rs/minnow/latest/minnow/trait.Bounded.html)
/// (the size guarantee) for a struct or enum.
///
/// Supports plain, tuple, and struct-style structs; and unit, tuple
/// (single- or multi-field), and struct-style enum variants. A struct's
/// fields, and an enum variant's payload fields, are encoded/decoded in
/// declaration order.
///
/// Two impls are emitted: `Encodeable` always, and `Bounded` unless the
/// container carries `#[encode(unbounded)]`. The `Bounded` impl requires
/// every field type to be `Bounded`, so a schema containing an unbounded
/// field fails to compile (with the error on that field) until the missing
/// budget is acknowledged with the opt-out:
///
/// ```rust,ignore
/// #[derive(Encodeable)]
/// #[encode(unbounded)]      // codec only; no size report, no length window
/// pub struct Telemetry {
///     pub healthy: bool,
///     pub uptime_seconds: Varint,   // implements only `Encodeable`
/// }
/// ```
///
/// An `#[encode(unbounded)]` *enum* must give every variant an explicit
/// `#[encode(weight = N)]`: automatic discriminant weighting uses payload
/// cardinalities, which an unbounded schema does not have.
///
/// # Field attributes
///
/// A field (struct or enum-variant) may carry one `#[encode(...)]` attribute
/// naming its runtime config:
///
/// * `#[encode(float(min = ..., max = ..., precision = ...))]` — sugar for a [`FloatModel`](https://docs.rs/minnow/latest/minnow/struct.FloatModel.html);
///   `min`/`max`/`precision` are validated at macro-expansion time (mirroring
///   `FloatModel::new`), so an out-of-range or inverted bound is a compile
///   error, not a runtime panic.
///
///   ```rust,ignore
///   #[encode(float(min = -10_000.0, max = 10_000.0, precision = 1))]
///   pub x: f64,
///   ```
///
/// * `#[encode(int(min = ..., max = ...))]` — sugar for an [`IntModel`](https://docs.rs/minnow/latest/minnow/struct.IntModel.html);
///   the target integer type is inferred from the field, and bounds are
///   validated at macro-expansion time exactly like `float`.
///
///   ```rust,ignore
///   #[encode(int(min = 0, max = 200))]
///   pub age: u8,
///   ```
///
/// * `#[encode(string(max_length = ...))]` — sugar for a [`StringModel`](https://docs.rs/minnow/latest/minnow/struct.StringModel.html)
///   (`max_length` in bytes).
///
///   ```rust,ignore
///   #[encode(string(max_length = 64))]
///   pub name: String,
///   ```
///
/// * `#[encode(seq(max_len = ..., elem = <expr>))]` — sugar for a [`SeqModel`](https://docs.rs/minnow/latest/minnow/struct.SeqModel.html)
///   wrapping a bounded `Vec<T>`. `elem` is the per-element config expression
///   and may be omitted when `T::Config: Default`.
///
///   ```rust,ignore
///   #[encode(seq(max_len = 16))]
///   pub flags: Vec<bool>,
///
///   #[encode(seq(max_len = 8, elem = float_model()))]
///   pub samples: Vec<f64>,
///   ```
///
/// * `#[encode(config = <expr>)]` — the general escape hatch every other form
///   is sugar for: an arbitrary Rust expression, evaluated at runtime and
///   passed as the field's config. Because the expression is arbitrary, it
///   **cannot** be validated at macro-expansion time — a bad expression (bad
///   syntax, or a value of the wrong `Config` type) surfaces as an ordinary
///   compile error at its interpolation site inside the generated impl, rather
///   than a clean macro diagnostic pointing at the attribute.
///
///   ```rust,ignore
///   #[encode(config = my_crate::custom_model())]
///   pub reading: MyType,
///   ```
///
/// * No attribute — the field's config is `Default::default()` (works for any
///   `Config: Default`, most commonly `Config = ()`).
///
/// For backward compatibility, a single-field tuple variant may instead carry
/// its payload model directly on the variant (`#[encode(float(...))]
/// Foo(f64)`); this is equivalent to putting the attribute on the sole field,
/// and cannot be combined with a field-level attribute on the same field.
///
/// # Enum discriminant weighting
///
/// An enum variant may also carry `#[encode(weight = N)]`, overriding its
/// automatic (payload-cardinality) discriminant weight:
///
/// ```rust,ignore
/// #[derive(Encodeable)]
/// enum Reading {
///     #[encode(weight = 1000)]
///     Common,
///     Rare,
/// }
/// ```
///
/// A higher weight makes the variant cheaper to select. This can increase
/// the maximum message size. Use `Bounded::size_report()` to check the budget.
///
/// For an unbounded type, use `Encodeable::decode_bytes_unvalidated` and
/// provide your own framing.
///
///
/// # Generics
///
/// A generic type parameter used directly as a field's type (`inner: T`)
/// automatically gets an `Encodeable` bound on the codec impl and a
/// `Bounded` bound on the `Bounded` impl (plus a `Config: Default` bound, if
/// that field has no explicit `#[encode(...)]` attribute), added to each
/// generated impl's where-clause. A type parameter used only indirectly
/// (e.g. inside `Option<T>`) needs its bounds spelled out by hand on the type
/// declaration.
#[proc_macro_derive(Encodeable, attributes(encode))]
pub fn derive(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as syn::DeriveInput);

    let receiver = match parse::Receiver::from_derive_input(&derive_input) {
        Ok(opts) => opts,
        Err(e) => return e.write_errors().into(),
    };

    let processed = process(receiver);
    let minnow = match minnow_crate_path() {
        Ok(path) => path,
        Err(error) => return error.into_compile_error().into(),
    };

    write::write(processed, &minnow).into()
}

/// Resolve the runtime crate from the manifest of the crate invoking the
/// derive. Procedural macros have no `$crate` equivalent, so the package name
/// must be translated to the dependency name visible at the call site.
fn minnow_crate_path() -> Result<proc_macro2::TokenStream, syn::Error> {
    let found = crate_name("minnow").map_err(|error| {
        syn::Error::new(
            Span::call_site(),
            format!("could not resolve the `minnow` crate for this derive: {error}"),
        )
    })?;

    Ok(match found {
        // Package-owned targets such as examples also report `Itself`, but
        // `crate` names the target crate there. The runtime crate provides a
        // self-alias so `::minnow` works both in the library and those targets.
        FoundCrate::Itself => quote! { ::minnow },
        FoundCrate::Name(name) => {
            let ident = syn::Ident::new(&name, Span::call_site());
            quote! { ::#ident }
        }
    })
}
