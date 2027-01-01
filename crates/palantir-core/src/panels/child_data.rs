//! [`ChildData`]: what the panels of one plane give their children, for a layout to read.

#![expect(
    clippy::disallowed_methods,
    reason = "a value's bytes carry its type, which a read checks"
)]

use std::any::TypeId;
use std::hash::{Hash as _, Hasher as _};

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::non_max::NonMaxU32;
use bytemuck::{CheckedBitPattern, NoUninit, checked};

/// One value a panel gave its children: its type, and where [`ChildData`] holds its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChildDatum {
    /// Of its type and its bytes.
    pub(crate) hash: ContentHash,
    of: TypeId,
    start: u32,
}

/// The values of a plane, whatever their types, in one buffer of bytes; cleared as a pass opens,
/// capacity kept. A layout reads one for each child in each of its runs, which from a store for
/// each type took a call through a table each time.
#[derive(Debug, Default)]
pub(crate) struct ChildData {
    pub(crate) rows: Vec<ChildDatum>,
    bytes: Vec<u8>,
}

impl ChildData {
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
        self.bytes.clear();
    }

    pub(crate) fn push<T: NoUninit>(&mut self, value: T) -> NonMaxU32 {
        let of = TypeId::of::<T>();
        let bytes = bytemuck::bytes_of(&value);
        let mut hasher = Hasher::new();
        of.hash(&mut hasher);
        hasher.write(bytes);
        let row = NonMaxU32::from_idx(self.rows.len());
        self.rows.push(ChildDatum {
            hash: ContentHash::finish(&hasher),
            of,
            start: u32::try_from(self.bytes.len()).expect("a plane's child data ends within u32"),
        });
        self.bytes.extend_from_slice(bytes);
        row
    }

    /// The value at `row`; `None` where it is of another type.
    #[inline]
    pub(crate) fn get<T: NoUninit + CheckedBitPattern>(&self, row: NonMaxU32) -> Option<T> {
        let ChildDatum { of, start, .. } = self.rows[row.idx()];
        if of != TypeId::of::<T>() {
            return None;
        }
        let bytes = &self.bytes[start as usize..][..size_of::<T>()];
        Some(checked::pod_read_unaligned(bytes))
    }
}

#[cfg(test)]
mod tests {
    use crate::common::non_max::NonMaxU32;
    use crate::panels::child_data::ChildData;
    use glam::{UVec2, Vec2};

    /// A value reads back by its own type alone, and its hash tells one from another by the bytes
    /// and by the type: `UVec2::ZERO` and `Vec2::ZERO` are the same eight zeros.
    #[test]
    fn a_value_is_known_by_its_type_and_its_bytes() {
        let mut data = ChildData::default();
        // One byte, by which every value after it stands unaligned.
        let byte = data.push(5_u8);
        let origin = data.push(Vec2::ZERO);
        let zeros = data.push(UVec2::ZERO);
        let again = data.push(Vec2::ZERO);
        let moved = data.push(Vec2::X);
        assert_eq!(data.get(byte), Some(5_u8));
        assert_eq!(data.get(origin), Some(Vec2::ZERO));
        assert_eq!(data.get(zeros), Some(UVec2::ZERO));
        assert_eq!(data.get(moved), Some(Vec2::X));
        assert_eq!(data.get::<UVec2>(origin), None);
        assert_eq!(data.get::<[u16; 4]>(origin), None);
        let hash = |row: NonMaxU32| data.rows[row.idx()].hash;
        assert_eq!(hash(origin), hash(again));
        assert_ne!(hash(origin), hash(zeros));
        assert_ne!(hash(origin), hash(moved));
    }
}
