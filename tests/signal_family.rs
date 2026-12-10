use bliss_playlist_guidance_spi::policy::bounded_family_contribution;

#[test]
fn one_signal_preserves_signed_track_only_contribution() {
    assert!((bounded_family_contribution(&[(Some(0.5), -0.8)]) + 0.4).abs() < 1e-12);
    assert!((bounded_family_contribution(&[(Some(1.0), 0.2)]) - 0.2).abs() < 1e-12);
}

#[test]
fn overlapping_signals_remain_bounded_and_can_counteract() {
    assert!((bounded_family_contribution(&[(Some(1.0), 1.0); 3]) - 1.0).abs() < 1e-12);
    assert!(
        (bounded_family_contribution(&[(Some(1.0), 0.8), (Some(1.0), -0.4)]) - 1.0 / 3.0).abs()
            < 1e-12
    );
}

#[test]
fn unknown_and_disabled_levels_do_not_dilute_known_levels() {
    assert!(
        (bounded_family_contribution(&[(Some(1.0), 0.8), (None, 1.0), (Some(-1.0), 0.0)]) - 0.8)
            .abs()
            < 1e-12
    );
    assert_eq!(bounded_family_contribution(&[(None, 1.0)]), 0.0);
}

#[test]
fn malformed_values_do_not_create_non_finite_or_unbounded_results() {
    assert_eq!(
        bounded_family_contribution(&[(Some(f64::NAN), 1.0), (Some(1.0), f64::INFINITY)]),
        0.0
    );
    assert_eq!(bounded_family_contribution(&[(Some(9.0), 9.0)]), 1.0);
}

#[test]
fn bounded_family_is_order_independent_with_positive_and_negative_signals() {
    let a = (Some(0.9), 0.6);
    let b = (Some(-0.2), 0.8);
    let c = (Some(0.5), -0.3);
    let expected = (0.9 * 0.6 - 0.2 * 0.8 - 0.5 * 0.3) / 1.7;
    for permutation in [
        [a, b, c],
        [a, c, b],
        [b, a, c],
        [b, c, a],
        [c, a, b],
        [c, b, a],
    ] {
        assert!((bounded_family_contribution(&permutation) - expected).abs() < 1e-12);
    }
}
