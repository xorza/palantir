//! A duration as seconds in a file, for `#[serde(with = ...)]`: an `f64`, whose 53-bit mantissa
//! holds any duration a theme sets to the nanosecond, as an `f32` does not (300 ms read back as
//! 300 000 012 ns).

use ::serde::de::Error as _;
use ::serde::{Deserialize, Deserializer, Serializer};
use std::time::Duration;

const DURATION_RULE: &str = "a duration must be finite, not negative, and representable";

/// `duration` in seconds.
pub fn serialize<S: Serializer>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(duration.as_secs_f64())
}

/// Any duration, zero included.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
    let secs = f64::deserialize(deserializer)?;
    Duration::try_from_secs_f64(secs)
        .map_err(|error| D::Error::custom(format_args!("{DURATION_RULE}: {error}")))
}
