//! What a buffer holds, for the tests that report scratch.

/// The heap bytes `v` holds, used or not: a retained buffer keeps its high water as capacity.
pub const fn vec_bytes<T>(v: &Vec<T>) -> usize {
    v.capacity() * size_of::<T>()
}
