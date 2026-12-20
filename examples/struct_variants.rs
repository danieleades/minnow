//! Deriving codecs for struct-style and multi-field tuple enum variants.

use minnow::{Bounded, Encodeable};

#[derive(Debug, Encodeable)]
pub enum Shape {
    Point,
    Circle {
        #[encode(float(min = 0.0, max = 1_000.0, precision = 1))]
        radius: f64,
    },
    Rectangle(
        #[encode(float(min = 0.0, max = 1_000.0, precision = 1))] f64,
        #[encode(float(min = 0.0, max = 1_000.0, precision = 1))] f64,
    ),
}

fn main() {
    println!("size report:\n{}", Shape::size_report());

    for input in [
        Shape::Point,
        Shape::Circle { radius: 12.5 },
        Shape::Rectangle(3.0, 4.0),
    ] {
        println!("input: {input:?}");

        let compressed = input.encode_bytes().unwrap();
        println!("bytes: {}", compressed.len());

        let output = Shape::decode_bytes(&compressed).expect("round-trip should succeed");
        println!("output: {output:?}");
    }
}
