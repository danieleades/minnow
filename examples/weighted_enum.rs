//! How weighting an optional field reduces its worst-case ideal cost.
//!
//! `VehicleClass` has three variants (weight 3); wrapped in `Option` that's
//! `{None: 1, Some: 3}`, total weight `W = 1 + 3 = 4`.
//!
//! A uniform `None`/`Some` discriminant costs `1 + log2(3) ≈ 2.58` bits in
//! the worst case. Minnow weights the discriminant `{None: 1, Some: 3}`, so
//! every value costs `log2(4) = 2.0` bits. No annotation is required.

use minnow::{Bounded, Encodeable};

#[derive(Debug, Encodeable, PartialEq, Clone, Copy)]
pub enum VehicleClass {
    Auv,
    Usv,
    Ship,
}

fn main() {
    // The derive weights `None` and `Some` by payload cardinality.
    println!("size report:\n{}", <Option<VehicleClass>>::size_report());

    let bits = <Option<VehicleClass>>::worst_case_bits(&());
    let naive_bits = 1.0 + 3_f64.log2();
    println!(
        "\nweighted worst case: {bits:.2} bits (naive uniform discriminant would cost \
         {naive_bits:.2} bits)"
    );
    assert!(
        (bits - 2.0).abs() < 1e-9,
        "Option<VehicleClass> should cost exactly 2.0 bits, got {bits}"
    );

    for input in [
        None,
        Some(VehicleClass::Auv),
        Some(VehicleClass::Usv),
        Some(VehicleClass::Ship),
    ] {
        let compressed = input.encode_bytes().unwrap();
        let output =
            <Option<VehicleClass>>::decode_bytes(&compressed).expect("round-trip should succeed");
        assert_eq!(input, output);
        println!("input: {input:?}, bytes: {}", compressed.len());
    }
}
