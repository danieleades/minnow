//! Test the integer wire bounds independently of ideal model estimates.
use minnow::{Bounded, Encodeable, IntModel, MAX_DENOMINATOR, SeqModel, WireBounds};

fn check<T: Bounded + PartialEq + std::fmt::Debug>(value: &T, config: T::Config) -> usize
where
    T::Config: Clone,
{
    let window = T::wire_bounds(&config);
    assert_eq!(T::report(&config).bounds, window);
    let bytes = value.encode_bytes_with_config(config.clone()).unwrap();
    assert!((window.min_bytes()..=window.max_bytes()).contains(&bytes.len()));
    assert_eq!(&T::decode_bytes_with_config(&bytes, config).unwrap(), value);
    bytes.len()
}

#[test]
fn rounding_accumulates_near_the_upper_bound() {
    let model = IntModel::new(0..=3_700_000_000_000_000_000_u64).unwrap();
    type Block = [u64; 16];
    let report = Block::report(&model);
    assert!((123.0..124.0).contains(&((report.total_bits() + 2.0) / 8.0)));
    assert_eq!(report.total_bytes(), 125);
    assert_eq!(check(&[0u64; 16], model), 124);
}

#[test]
fn wide_symbols_at_both_ends_and_in_nested_sequences() {
    let limit = u64::try_from(MAX_DENOMINATOR).unwrap();
    for d in [
        limit,
        limit - 1,
        1 << 61,
        (1 << 61) + 1,
        3_700_000_000_000_000_001,
    ] {
        let elem = IntModel::new(0..=d - 1).unwrap();
        for x in [0, 1, d / 2, d - 2, d - 1] {
            check(&[x; 64], elem);
            check(
                &vec![Some([x; 8]), None, Some([x; 8])],
                SeqModel { max_len: 3, elem },
            );
        }
    }
}

#[test]
fn full_range_integers_need_no_extra_byte() {
    assert_eq!(u32::size_report().total_bytes(), 4);
    assert_eq!(<[u32; 8]>::size_report().total_bytes(), 32);
    assert_eq!(u32::MAX.encode_bytes().unwrap(), [0xff; 4]);
    assert!(u32::decode_bytes(&[0; 5]).is_err());
    assert_eq!(check(&0u32, IntModel::default()), 4);
    assert_eq!(check(&[0u32; 8], IntModel::default()), 32);
    for n in 0..=u8::MAX {
        assert_eq!(check(&n, IntModel::default()), 1);
    }
}

#[test]
fn only_skip_termination_when_every_symbol_preserves_the_full_interval() {
    #[derive(Debug, PartialEq, Encodeable, Clone, Copy)]
    enum Tag {
        Low,
        #[encode(weight = 2)]
        Middle,
        High,
    }

    assert_eq!(check(&[Tag::Middle; 8], ()), 2);
    let byte = WireBounds::symbol(1, 256);
    let middle_half = WireBounds::symbol(2, 4);
    // The middle two quarters defer a bit. Finishing must resolve it.
    let mixed = byte.either(middle_half.repeat(8));
    assert_eq!(mixed.max_bytes(), 2);
    assert_eq!(middle_half.repeat(0).then(byte).max_bytes(), 1);
    assert_eq!(byte.then(middle_half).max_bytes(), 2);
    assert_eq!(middle_half.then(byte).max_bytes(), 2);
}

#[test]
fn every_short_ternary_stream_is_in_bounds() {
    let model = IntModel::new(0..=2u8).unwrap();
    for mut i in 0..3u32.pow(7) {
        let value: [u8; 7] = std::array::from_fn(|_| {
            let digit = u8::try_from(i % 3).unwrap();
            i /= 3;
            digit
        });
        check(&value, model);
    }
}

#[derive(Debug, PartialEq, Encodeable, Clone, Copy)]
enum Skew {
    #[encode(weight = 18446744073709551616)]
    Frequent,
    Rare,
}

#[test]
fn rescaled_discriminants_and_saturated_products() {
    for value in [Skew::Frequent, Skew::Rare] {
        check(&[value; 32], ());
    }
    let huge = WireBounds::symbol(1, 2)
        .repeat(usize::MAX)
        .repeat(usize::MAX);
    assert_eq!(huge.max_bytes(), usize::MAX);
    assert_eq!(huge.repeat(0), WireBounds::default());
}

#[test]
fn fractional_bound_saves_a_byte_over_rounding_the_ideal_cost_up() {
    // log2(100) + 2 > 8, but at most six integer shifts precede finalisation.
    let model = IntModel::new(0..=99u8).unwrap();
    assert_eq!(u8::report(&model).total_bytes(), 1);
    for n in 0u8..100 {
        assert_eq!(check(&n, model), 1);
    }
}

#[test]
fn rounding_can_also_shorten_the_stream() {
    // The former lower check required ceil(64 * log2(d) / 8) = 494.
    let max = 3_700_000_000_000_000_000u64;
    let model = IntModel::new(0..=max).unwrap();
    assert_eq!(check(&[max; 64], model), 492);
    assert_eq!(check(&[0u64; 64], model), 496);
}
