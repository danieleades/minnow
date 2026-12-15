use minnow::{Bounded, Encodeable};

#[derive(Debug, Encodeable)]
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

#[derive(Debug, Encodeable)]
pub enum VehicleClass {
    Auv,
    Usv,
    Ship,
}

fn main() {
    let input = NavigationReport {
        x: 450.0,
        y: 550.0,
        z: -100.0,
        vehicle_class: Some(VehicleClass::Auv),
        battery_ok: Some(true),
    };

    println!("input: {input:?}");

    // The model costs 51.09 ideal bits. The bound and this sample are both
    // seven bytes. DCCL 3 uses 53 payload bits, which also fit in seven bytes.
    // The dccl_comparison example shows how the savings accumulate in a fleet.

    println!("\nsize report:\n{}", NavigationReport::size_report());

    let compressed = input.encode_bytes().unwrap();
    assert_eq!(compressed.len(), 7);

    println!("bytes: {:x?}, length: {}", compressed, compressed.len());

    let output = NavigationReport::decode_bytes(&compressed).expect("round-trip should succeed");
    println!("output: {output:?}");
}
