# Rows and handlers as bytes in one buffer (2027-01-01)

Whether a record's closures are better kept as raw bytes in one buffer, each with a function pointer
that reads it back, than in a `Vec` a type behind `TypeSlots`. Counted and timed at `c9fd3d2ff`, on
a recent laptop CPU, over the showcase's Controls page. The prototypes are not kept.

## What a frame holds

| | Values | Types | Bytes | Own something to drop |
| --- | --- | --- | --- | --- |
| Rows | 54 | 23 | about 1.1 KB, the index of the map around each included | none |
| Handlers, with their props | 62 | 13 | 3.8 KB | none |

No closure has a box of its own: a type has one boxed store, kept between frames, so a warm frame
allocates nothing either way.

## What each form costs

- **Bytes**: rows and handlers in a `Vec<MaybeUninit<u64>>` each, beside a list of function pointers
  and offsets, and a list of the values to drop. The maps stayed in `TypeSlots`.
- **Unchecked**: today's typed `Vec`s, found by `TypeId` as now, with the cast back unchecked. It
  drops the `AsAny` trait and its macro, 53 lines in all.

Against `master`, in frames of `integration/frame/cpu`. Instructions and cycles are the mean of four
mirrored legs, as the difference of a run of 23,000 frames and one of 3,000. Times are the mean of
two criterion legs:

| Frame | Bytes: instructions | cycles | time | Unchecked: instructions | cycles | time |
| --- | --- | --- | --- | --- | --- | --- |
| cached | −1.6 % | −1.7 % | −2.7 % | −1.2 % | −0.3 % | −1.0 % |
| typing | −0.8 % | −1.0 % | −1.8 % | −0.7 % | +0.1 % | −0.7 % |
| scrolling | −1.0 % | −0.8 % | | −0.7 % | 0.0 % | |
| hovering | −1.3 % | −1.5 % | | −1.0 % | −0.3 % | |
| `atomic/record/cpu/frame` | | | −2.1 % | | | −1.1 % |

- In time, bytes save 0.4 to 0.6 µs of a frame of 19 to 36 µs, some 4 ns a value. At that rate
  10,000 rows would save about 40 µs; that is extrapolated, not timed.
- The unchecked cast alone saves about 80 % of the instructions bytes do, so most of those go to the
  way back to the type, not to where the values lie.
- The bench binary is 2.2 % smaller with bytes, and the same size with the unchecked cast.
- The unchecked form passes `gate-test`. Bytes fail one test of it, the pinned size of `Ui`, which
  grows by 56 bytes. Their buffer alone passes Miri under both borrow models, with values that move
  as it grows, are borrowed in place and drop once.
- Not measured: the allocations of a page's first frame, and a page of thousands of rows.

## Fewer lookups instead

A record pass of the page finds a store by its type 329 times: 91 for layouts, 69 for widget state,
62 for handlers, 54 for rows, 47 for animations and 6 for the rest. Two ways to fewer, both without
unsafe code, timed as above:

| | Instructions | Cycles |
| --- | --- | --- |
| The last type found is tried before the map | −0.3 to −0.5 % | +0.1 to +0.3 % |
| With it, a lent state goes back to the row it came from, not searched again | −0.2 to −0.3 % | +0.3 to +0.5 % |

Neither saves time. A value costs some 4 ns more here than as bytes, where a node costs 72 to 73 ns
to record ([PERF.md](../PERF.md), "Where the time is"): one node fewer saves as much as 18 values
moved into bytes.

## Who keeps closures as bytes

- **Bevy**'s `CommandQueue` is one `Vec<MaybeUninit<u8>>`, a function pointer before each command,
  which it reads unaligned and by value, as a command runs once. Against a list of metadata beside
  the bytes, commands of 0 and 12 bytes got 32 to 37 % faster and those of 512 bytes about 3 %
  slower ([#6391](https://github.com/bevyengine/bevy/pull/6391)).
- **Zed**'s GPUI keeps the elements of a draw in an arena it clears after. It had undefined behavior
  from a second way to the arena
  ([#66293](https://github.com/zed-industries/zed/pull/66293)), and a use after free where a draw
  inside another cleared it, which crashed for users
  ([#60295](https://github.com/zed-industries/zed/pull/60295)).
- **`anymap`** keeps a box a type, as `TypeSlots`, and casts back unchecked
  ([`lib.rs`](https://github.com/chris-morgan/anymap/blob/master/src/lib.rs)); `http`'s `Extensions`
  and egui's `IdTypeMap` check.

## What a byte store would need

- Function pointers, not closures, to read the values back, as closures of different types share no
  `Vec`.
- Words of `u64`, not `u8`, so that a value is aligned and can be borrowed in place.
- No `repr(C)`: one build writes and reads a value as the same Rust type.
- A list of the values that own something, dropped as the record clears.
