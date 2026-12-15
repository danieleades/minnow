//! Check the README comparison against the executable example.

#[path = "../examples/dccl_comparison.rs"]
#[allow(dead_code)] // The example also has a standalone main function.
mod comparison;

use comparison::{Fleet, dccl_payload_bytes, minnow_bounds, sample_fleet};
use minnow::{Bounded, Encodeable};

#[test]
fn payload_sizes_match_the_readme() {
    // Reports, DCCL formula, measured sample and per-length upper bound.
    for (n, dccl, measured, bound) in [
        (1, 8, 7, 8),
        (5, 34, 33, 33),
        (10, 67, 65, 65),
        (16, 107, 103, 103),
    ] {
        assert_eq!(dccl_payload_bytes(n), dccl);
        assert_eq!(sample_fleet(n).encode_bytes().unwrap().len(), measured);
        assert_eq!(minnow_bounds(n).max_bytes(), bound);
    }
}

#[test]
fn every_length_fits_the_fleet_budget() {
    let budget = Fleet::size_report().total_bytes();
    assert_eq!(budget, 103);
    for n in 0..=16 {
        let fleet = sample_fleet(n);
        let bytes = fleet.encode_bytes().unwrap();
        let bounds = minnow_bounds(n);
        assert!((bounds.min_bytes()..=bounds.max_bytes()).contains(&bytes.len()));
        assert!(bounds.max_bytes() <= budget);
        assert_eq!(Fleet::decode_bytes(&bytes).unwrap(), fleet);
    }
}
