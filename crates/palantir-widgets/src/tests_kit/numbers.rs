//! The check of a number whose arithmetic rounds.

/// Assert `got` lies within `tolerance` of `want`; `why` says where the rounding comes from.
#[track_caller]
pub(crate) fn assert_close(got: f32, want: f32, tolerance: f32, why: &str) {
    assert!(
        (got - want).abs() <= tolerance,
        "{got} is not within {tolerance} of {want}: {why}"
    );
}
