//! The shared four-lane wire format: a number, a 1- or 4-node array, a 2-node array for a type
//! that takes one ([`TwoNode`]), or a named table.
//! [`Corners`](crate::primitives::geometry::corners::Corners) and
//! [`Spacing`](crate::primitives::geometry::spacing::Spacing) differ in lane names and pairing,
//! which [`LaneFormat`] captures; the serde impls live beside each type.

use std::fmt;

use ::serde::de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor};
use ::serde::ser::SerializeSeq;
use ::serde::{Deserializer, Serializer};

/// How a type of four f16 lanes reads and writes: the policy of the shared lane serde.
///
/// **An omitted table lane reads as `0.0`**, the identity every type here shares. A type with
/// another neutral (`Size`: unbounded) writes its own serde. The table must still name a lane.
#[derive(Debug)]
pub(crate) struct LaneFormat {
    /// Struct-form field names, in lane order.
    pub(crate) fields: &'static [&'static str; 4],
    pub(crate) two_node: TwoNode,
    /// What [`Self::is_valid`] demands, for the error message.
    pub(crate) rule: &'static str,
    /// Whether a parsed lane is holdable; failures are deserialization errors, not later NaN or
    /// f16 overflow.
    pub(crate) is_valid: fn(f32) -> bool,
}

/// What a 2-node array means for a lane type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TwoNode {
    /// Refused, for a type whose pairs readers read more than one way.
    Refused,
    /// `[a, b]` is lanes `[a, b, a, b]`: the first and third lanes take `a`, the second and
    /// fourth `b`.
    Alternate,
}

impl LaneFormat {
    pub(crate) fn serialize<S: Serializer>(
        &self,
        lanes: [f32; 4],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let [a, b, c, d] = lanes;
        if a == b && b == c && c == d {
            return s.serialize_f32(a);
        }
        if self.two_node == TwoNode::Alternate && a == c && b == d {
            let mut seq = s.serialize_seq(Some(2))?;
            seq.serialize_element(&a)?;
            seq.serialize_element(&b)?;
            return seq.end();
        }
        let mut seq = s.serialize_seq(Some(4))?;
        for x in lanes {
            seq.serialize_element(&x)?;
        }
        seq.end()
    }

    /// The lanes of a file, each one [`Self::is_valid`] holds.
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        &'static self,
        d: D,
    ) -> Result<[f32; 4], D::Error> {
        d.deserialize_any(LaneVisitor(self))
    }

    /// `lanes`, refused with one the type cannot hold.
    fn checked<E: de::Error>(&self, lanes: [f32; 4]) -> Result<[f32; 4], E> {
        match lanes.into_iter().find(|lane| !(self.is_valid)(*lane)) {
            Some(bad) => Err(E::custom(format_args!("{}, got {bad}", self.rule))),
            None => Ok(lanes),
        }
    }
}

#[derive(Debug)]
struct LaneVisitor(&'static LaneFormat);

impl<'de> Visitor<'de> for LaneVisitor {
    type Value = [f32; 4];

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let arrays = match self.0.two_node {
            TwoNode::Refused => "a 1- or 4-node array",
            TwoNode::Alternate => "a 1-, 2-, or 4-node array",
        };
        write!(
            f,
            "a number, {arrays}, or a {{{}}} table",
            self.0.fields.join(", ")
        )
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<[f32; 4], E> {
        self.0.checked([v as f32; 4])
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<[f32; 4], E> {
        self.0.checked([v as f32; 4])
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<[f32; 4], E> {
        self.0.checked([v as f32; 4])
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<[f32; 4], A::Error> {
        let v0: f32 = a
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
        let Some(v1) = a.next_element::<f32>()? else {
            return self.0.checked([v0; 4]);
        };
        let Some(v2) = a.next_element::<f32>()? else {
            return match self.0.two_node {
                TwoNode::Refused => Err(de::Error::invalid_length(2, &self)),
                TwoNode::Alternate => self.0.checked([v0, v1, v0, v1]),
            };
        };
        let v3: f32 = a
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(3, &self))?;
        if a.next_element::<IgnoredAny>()?.is_some() {
            return Err(de::Error::invalid_length(5, &self));
        }
        self.0.checked([v0, v1, v2, v3])
    }

    fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<[f32; 4], A::Error> {
        let mut lanes = [None::<f32>; 4];
        while let Some(k) = m.next_key::<String>()? {
            match self.0.fields.iter().position(|f| *f == k) {
                Some(i) => {
                    if lanes[i].is_some() {
                        return Err(de::Error::duplicate_field(self.0.fields[i]));
                    }
                    lanes[i] = Some(m.next_value()?);
                }
                None => return Err(de::Error::unknown_field(&k, self.0.fields)),
            }
        }
        if lanes.iter().all(Option::is_none) {
            return Err(de::Error::invalid_length(0, &self));
        }
        self.0.checked(lanes.map(|o| o.unwrap_or(0.0)))
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use ron::ser;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    /// `value` in RON, as a theme file spells it.
    pub(crate) fn ron_text<T: Serialize>(value: &T) -> String {
        ser::to_string(value).expect("serialize")
    }

    pub(crate) fn from_ron<T: DeserializeOwned>(text: &str) -> T {
        ron::from_str(text).expect("parse")
    }
}

#[cfg(test)]
mod tests;
