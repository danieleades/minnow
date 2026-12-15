//! Compare payload bytes for fleets of up to 16 navigation reports.
//!
//! All sizes exclude message IDs and transport framing.
//!
//! The DCCL 3 column uses the [default codecs](https://libdccl.org/3.0/codecs.html).
//! The two coordinates need 18 bits each for 200,001 values. Depth needs
//! 13 bits for 5,001 values. Optional vehicle class and battery status need
//! two bits each for four and three states respectively. With all fields in
//! the body, that makes 53 bits per report plus five bits for a count of
//! 0 through 16. Round up once at the end of the payload.
//!
//! Minnow measures one deterministic fleet at each length. The bound covers
//! every fleet of that length, including interval rounding and finalisation.

use minnow::{Bounded, Encodeable, WireBounds};

#[derive(Debug, Encodeable, PartialEq, Clone, Copy)]
pub enum VehicleClass {
    Auv,
    Usv,
    Ship,
}

#[derive(Debug, Encodeable, PartialEq, Clone, Copy)]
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

/// A bounded fleet of navigation reports, `max_len = 16`.
#[derive(Debug, Encodeable, PartialEq, Clone)]
pub struct Fleet {
    #[encode(seq(max_len = 16))]
    pub reports: Vec<NavigationReport>,
}

const MAX_REPEAT: u32 = 16;
const DCCL_BITS_PER_REPORT: u32 = 18 + 18 + 13 + 2 + 2;

pub fn dccl_payload_bytes(n: u32) -> u32 {
    let count_bits = MAX_REPEAT.ilog2() + 1;
    (count_bits + n * DCCL_BITS_PER_REPORT).div_ceil(8)
}

pub fn minnow_bounds(n: u32) -> WireBounds {
    // The length symbol still has 17 possibilities even when we know n.
    let count = WireBounds::symbol(1, u128::from(MAX_REPEAT) + 1);
    count.then(NavigationReport::size_report().bounds.repeat(n as usize))
}

fn sample_report(seed: u32) -> NavigationReport {
    let seed_f = f64::from(seed);
    NavigationReport {
        x: (seed_f * 137.0) % 10_000.0 - 5_000.0,
        y: (seed_f * 91.0) % 10_000.0 - 5_000.0,
        z: -((seed_f * 53.0) % 5_000.0),
        vehicle_class: match seed % 4 {
            0 => None,
            1 => Some(VehicleClass::Auv),
            2 => Some(VehicleClass::Usv),
            _ => Some(VehicleClass::Ship),
        },
        battery_ok: Some(seed.is_multiple_of(2)),
    }
}

pub fn sample_fleet(n: u32) -> Fleet {
    Fleet {
        reports: (0..n).map(sample_report).collect(),
    }
}

fn main() {
    println!("Payload bytes, excluding message IDs");
    println!("Reports   DCCL 3 formula   Minnow sample   Minnow upper bound");
    for n in [1, 5, 10, MAX_REPEAT] {
        let bytes = sample_fleet(n).encode_bytes().unwrap();
        let dccl = dccl_payload_bytes(n);
        let bound = minnow_bounds(n).max_bytes();
        println!("{n:>7}   {dccl:>14}   {:>13}   {bound:>18}", bytes.len());
    }
}
