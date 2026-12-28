//! The list's decay: the age-out at each pressure, the drain of the emptiest page, the shrink of a
//! sparse one, and the moves each makes within a frame's budget.

use super::{at, list, square};
use crate::gpu::atlas::Evictions;
use crate::gpu::atlas::atlas_handle::{AtlasHandle, Placement};
use crate::gpu::atlas::page_list::move_budget::MoveBudget;
use crate::gpu::atlas::page_list::{Move, PageList};
use crate::gpu::atlas::page_slots::PageSlots;
use crate::gpu::atlas::tenant::Tenant;
use glam::{U16Vec2, UVec2};

const ROOMY: MoveBudget = MoveBudget {
    texels: u64::MAX,
    moves: u32::MAX,
};

fn insert(list: &mut PageList, n: usize, side: u32) -> Vec<AtlasHandle> {
    let mut evictions = Evictions::default();
    (0..n)
        .map(|_| {
            list.allocate(Tenant::Glyphs.owner(), square(side), 0, &mut evictions)
                .unwrap()
                .handle
        })
        .collect()
}

/// The handles one decay at `frame` evicted, and the moves it made within `budget`.
#[derive(Debug)]
struct Decayed {
    evicted: Vec<AtlasHandle>,
    moves: Vec<Move>,
}

fn decay(list: &mut PageList, frame: u64, mut budget: MoveBudget) -> Decayed {
    let mut evictions = Evictions::default();
    list.decay(frame, &mut budget, &mut evictions);
    let moves = list.moves().to_vec();
    list.forget_moves();
    Decayed {
        evicted: evictions.handles(Tenant::Glyphs),
        moves,
    }
}

/// The age-out follows WebRender's table over the list's pressure, the bytes its items fill over
/// its soft budget. 40 items of 8² on 32² pages, sixteen a page, take three pages and fill 2560
/// bytes; one is pinned and one drawn at frame 50.
///
/// Under a soft budget of 1024 the pressure is 2: an item goes once idle past 100 frames, 32 a
/// frame. At frame 100 none is past it; at 101 the clock takes the 32 slots after the two kept
/// ones, which empty the second page, and the drain closes it. At 102 the first page, now the
/// emptiest, drains its two kept items into the third and closes: the one page left fills 512
/// bytes, under the budget, and keeps its six idle items at frame 10 000.
///
/// Under a budget of 512 the pressure is 5, past four times it: the age is 10 and no cap holds, so
/// all 38 go at frame 11.
#[test]
fn the_age_out_follows_the_pressure() {
    let setup = |soft: u64| {
        let mut list = list(32, 32, soft);
        let items = insert(&mut list, 40, 8);
        assert_eq!(list.bytes(), 3 * 32 * 32);
        assert_eq!(list.live_page_bytes(), 40 * 8 * 8);
        list.pin(items[0]);
        list.stamp(items[1], 50).unwrap();
        (list, items)
    };
    let (mut list, items) = setup(1024);
    let evicted = |list: &mut PageList, frame| decay(list, frame, ROOMY).evicted.len();
    assert_eq!(evicted(&mut list, 100), 0);
    assert_eq!(evicted(&mut list, 101), 32);
    assert!(list.page(1).is_none(), "the emptied page closed");
    assert_eq!(evicted(&mut list, 102), 0);
    assert!(list.page(0).is_none(), "the first page drained");
    assert_eq!(list.only_page(), Some(2), "one page left");
    assert_eq!(list.live_page_bytes(), 8 * 8 * 8);
    assert_eq!(evicted(&mut list, 10_000), 0);
    assert!(list.placement(items[0]).is_some(), "pinned");
    assert!(list.placement(items[1]).is_some(), "drawn at 50");
    assert!(
        list.placement(items[39]).is_some(),
        "idle on one page under the budget"
    );

    let (mut list, items) = setup(512);
    assert_eq!(evicted(&mut list, 10), 0);
    assert_eq!(evicted(&mut list, 11), 38, "uncapped past four times");
    assert!(list.placement(items[0]).is_some());
}

/// A list on one page under its budget ages nothing out, however idle, at its first edge or grown
/// in place: four 16² items fill a 32² page, and a fifth grows it to 64². Under a budget of a
/// mebibyte none goes at frame 10 000 or 20 000. Under a budget of 1024 bytes the fifth finds no
/// item to evict, all drawn at frame 0, and grows the page past the budget; the five fill 1280
/// bytes, a pressure of 1 and an age of 200, so all five go at frame 201.
#[test]
fn a_list_on_one_page_under_its_budget_ages_nothing_out() {
    let mut list = list(32, 64, 1 << 20);
    let _ = insert(&mut list, 4, 16);
    assert_eq!(decay(&mut list, 10_000, ROOMY).evicted.len(), 0);
    let _ = insert(&mut list, 1, 16);
    assert_eq!(list.page(0).unwrap().edge(), 64, "grown in place");
    assert_eq!(list.only_page(), Some(0));
    assert_eq!(decay(&mut list, 20_000, ROOMY).evicted.len(), 0);

    let mut at_budget = super::list(32, 64, 1024);
    let _ = insert(&mut at_budget, 5, 16);
    assert_eq!(at_budget.bytes(), 64 * 64);
    assert_eq!(at_budget.live_page_bytes(), 5 * 16 * 16);
    assert_eq!(decay(&mut at_budget, 200, ROOMY).evicted.len(), 0);
    assert_eq!(decay(&mut at_budget, 201, ROOMY).evicted.len(), 5);
}

/// The emptiest page drains into the others once its items fit half their free texels, and closes
/// once empty; its items keep their handles, a pinned one among them. Four 16² items fill the
/// first 32² page and a fifth opens the second; while the first is full nothing drains. Two of the
/// first page's go: its 512 free texels hold the second page's 256 twice, so the second drains,
/// its one pinned item moving to the first page's free (16, 0), and closes: the open slots fall
/// from 0 and 1 to 0.
#[test]
fn the_emptiest_page_drains_into_the_others() {
    let mut list = list(32, 32, 1 << 20);
    let first = insert(&mut list, 4, 16);
    let fifth = insert(&mut list, 1, 16)[0];
    list.pin(fifth);
    assert!(decay(&mut list, 1, ROOMY).moves.is_empty(), "no room");
    assert!(list.page(1).is_some());
    assert_eq!(list.slots(), PageSlots::new(0b11));
    list.release(first[1]);
    list.release(first[2]);
    let moves = decay(&mut list, 2, ROOMY).moves;
    assert_eq!(
        moves,
        [Move {
            from: placement(1, 0, 0),
            from_epoch: 1,
            to: placement(0, 16, 0),
        }]
    );
    assert_eq!(at(&list, fifth), (0, U16Vec2::new(16, 0)));
    assert!(list.page(1).is_none(), "closed once empty");
    assert_eq!(list.slots(), PageSlots::FIRST);
    assert_eq!(list.page(0).unwrap().live_texels(), 3 * 16 * 16);
}

/// A 16² placement on `page` at `(x, y)`.
const fn placement(page: u8, x: u16, y: u16) -> Placement {
    Placement {
        page,
        origin: U16Vec2::new(x, y),
        size: U16Vec2::splat(16),
    }
}

/// A drain moves within the frame's budget and goes on the next frame, every move from the
/// draining page to another, so no page is a source and a destination in one frame. Sixteen 16²
/// items fill the first 64² page, four more open the second; thirteen of the first go, leaving its
/// three, 768 texels, the emptiest, which fit half the second's 3072 free. Under a budget of no
/// move the drain starts and moves nothing. Under a budget of texels one short of an item, the item
/// moves and spends it, so an item past a whole frame's texels never holds its drain: one move, not
/// the three the count allows. Under a budget of two moves the last two go, and the page closes.
/// A spent budget of texels moves nothing either.
#[test]
fn a_drain_moves_within_the_budget_frame_by_frame() {
    let mut list = list(64, 64, 1 << 20);
    let first = insert(&mut list, 16, 16);
    let second = insert(&mut list, 4, 16);
    assert!(second.iter().all(|&handle| at(&list, handle).0 == 1));
    for &handle in &first[..13] {
        list.release(handle);
    }
    let two = MoveBudget {
        texels: u64::MAX,
        moves: 2,
    };
    let under = MoveBudget {
        texels: 16 * 16 - 1,
        moves: u32::MAX,
    };
    let none = MoveBudget {
        texels: u64::MAX,
        moves: 0,
    };
    let spent = MoveBudget {
        texels: 0,
        moves: u32::MAX,
    };
    assert!(decay(&mut list, 1, none).moves.is_empty());
    assert_eq!(list.draining(), Some(0));
    assert!(decay(&mut list, 2, spent).moves.is_empty());
    let moves = decay(&mut list, 3, under).moves;
    assert_eq!(moves.len(), 1, "the item past the budget, then no more");
    assert_eq!((moves[0].from.page, moves[0].to.page), (0, 1));
    assert!(list.page(0).is_some());
    let moves = decay(&mut list, 4, two).moves;
    assert_eq!(moves.len(), 2);
    assert!(moves.iter().all(|m| m.from.page == 0 && m.to.page == 1));
    assert!(list.page(0).is_none(), "closed once empty");
    assert!(first[13..].iter().all(|&handle| at(&list, handle).0 == 1));
}

/// One page that a smaller one could hold twice over for an expiry window drains into a page at
/// the smallest power-of-two edge from the first that holds twice its items, landing at half. Five
/// 32² items take the first page from 32 through 64 to 128; three go, and the two left, 2048
/// texels, are an eighth of 128². Sparse from frame 1, the window ends at frame 120: a 64² page,
/// `2 · 2048 = 4096` texels, opens in the next slot, the two items move there, and the 128² page
/// closes, which leaves slot 1 the one open slot, as a draw reads it. With three items left,
/// 18.75 %, no smaller page holds them twice, as the next edge down has a quarter of the texels:
/// the page stays through two windows. A purge shrinks the two-item page at once.
#[test]
fn a_sparse_page_shrinks_to_twice_its_items_after_a_window() {
    let mut list = list(32, 128, 1 << 20);
    let items = insert(&mut list, 5, 32);
    assert_eq!(list.page(0).unwrap().edge(), 128);
    for &handle in &items[2..] {
        list.release(handle);
    }
    for frame in 1..120 {
        assert!(decay(&mut list, frame, ROOMY).moves.is_empty(), "{frame}");
    }
    let moves = decay(&mut list, 120, ROOMY).moves;
    assert_eq!(moves.len(), 2);
    assert!(list.page(0).is_none(), "the large page closed");
    let page = list.page(1).unwrap();
    assert_eq!(page.edge(), 64);
    assert_eq!(page.live_texels() * 2, 64 * 64, "half full");
    assert_eq!(at(&list, items[0]), (1, U16Vec2::ZERO));
    assert_eq!(list.slots(), PageSlots::new(0b10));

    let mut full = super::list(32, 128, 1 << 20);
    let items = insert(&mut full, 5, 32);
    full.release(items[3]);
    full.release(items[4]);
    assert_eq!(full.page(0).unwrap().live_texels() * 16, 3 * 128 * 128);
    for frame in 1..=2 * 120 {
        assert!(decay(&mut full, frame, ROOMY).moves.is_empty());
    }
    assert_eq!(full.page(0).unwrap().edge(), 128);

    // A purge shrinks the same sparse page at once, with no window: at frame 0 the two items are
    // this frame's, so they stay, and move onto the 64² page in slot 1.
    let mut purged = super::list(32, 128, 1 << 20);
    let items = insert(&mut purged, 5, 32);
    for &handle in &items[2..] {
        purged.release(handle);
    }
    purged.purge(0, &mut Evictions::default());
    assert_eq!(purged.moves().len(), 2);
    assert!(purged.page(0).is_none(), "the large page closed");
    assert_eq!(purged.page(1).unwrap().edge(), 64);
    assert_eq!(at(&purged, items[1]).0, 1);
}

/// A drain whose item fits the others' free texels but no shape of them stalls, and its page is
/// not planned again while the contents hold, though the next page by its items is. Four 32²
/// items fill a 64² page in two 32-texel shelves; an 8 × 48 item opens a second page; three of the
/// first page's go, leaving 3072 free texels in shelves 32 high. The second page, 384 texels, is
/// the emptiest and drains, but its item finds no shelf 48 high: the drain stalls, spending none
/// of a budget of one move, and the page takes allocations again. The next frame passes it for the
/// first page, whose one item's 1024 texels fit half the second's 3712 free: it drains, under a
/// budget of no move moving nothing. The frame after, its item finds no row either, under the
/// second page's 48-row shelf, 16 rows left: both pages stall, and the next frame plans nothing.
/// Once the first page's item goes the contents changed: the emptied page drains, with nothing to
/// move, and closes.
#[test]
fn a_drain_that_finds_no_room_stalls_until_the_contents_change() {
    let mut list = list(64, 64, 1 << 20);
    let first = insert(&mut list, 4, 32);
    let mut evictions = Evictions::default();
    let thin = list
        .allocate(Tenant::Glyphs.owner(), UVec2::new(8, 48), 0, &mut evictions)
        .unwrap()
        .handle;
    assert_eq!(at(&list, thin).0, 1);
    for &handle in &first[1..] {
        list.release(handle);
    }
    let mut one = MoveBudget {
        texels: u64::MAX,
        moves: 1,
    };
    list.decay(1, &mut one, &mut evictions);
    assert!(list.moves().is_empty());
    assert_eq!(one.moves, 1, "a stall spends no move");
    assert_eq!(list.draining(), None, "cancelled");
    assert!(list.is_stalled(1));
    let none = MoveBudget {
        texels: u64::MAX,
        moves: 0,
    };
    let _ = decay(&mut list, 2, none);
    assert_eq!(list.draining(), Some(0), "the stalled page passed");
    assert!(decay(&mut list, 3, ROOMY).moves.is_empty());
    assert_eq!(list.draining(), None);
    assert!(list.is_stalled(0));
    assert!(list.is_stalled(1));
    let _ = decay(&mut list, 4, none);
    assert_eq!(list.draining(), None, "neither planned again");
    list.release(first[0]);
    let _ = decay(&mut list, 5, none);
    assert!(
        list.page(0).is_none(),
        "the emptied first page drained and closed"
    );
}

/// Two pages whose drains each move an item and then stall trade it once, not for ever, as a drain's
/// own move lifts no stall. On 64² pages the first holds an 8² item and a 60 × 12 one, the second
/// an 8 × 56 one, which leaves 8 rows and 56 columns, so neither of the large two fits beside the
/// other. The second, the emptier, drains first and stalls at once; the first moves its 8² item
/// there and stalls on the 60 × 12; no later frame moves it back.
#[test]
fn two_stalled_pages_do_not_trade_an_item() {
    let mut list = list(64, 64, 1 << 20);
    let mut evictions = Evictions::default();
    let [small, wide, tall] = [(8, 8), (60, 12), (8, 56)].map(|(w, h)| {
        list.allocate(Tenant::Glyphs.owner(), UVec2::new(w, h), 0, &mut evictions)
            .unwrap()
            .handle
    });
    assert_eq!([small, wide, tall].map(|item| at(&list, item).0), [0, 0, 1]);
    let moved: Vec<usize> = (1..=6)
        .map(|frame| decay(&mut list, frame, ROOMY).moves.len())
        .collect();
    assert_eq!(moved, [0, 1, 0, 0, 0, 0]);
    assert_eq!([small, wide, tall].map(|item| at(&list, item).0), [1, 0, 1]);
}

/// No drain starts while moves the GPU half has not copied wait, so no page those moves land on
/// drains, which would close it under them before the commit made its texture take them. Three
/// 64² pages hold one, one and four pinned 16² items; a frame's decay drains the first into the
/// second, which then holds two, the emptiest. A purge before the commit leaves it, every move
/// landing on an open page; once the moves are taken, a purge drains it into the third.
#[test]
fn no_drain_starts_while_moves_wait_for_the_commit() {
    let mut list = list(64, 64, 1 << 20);
    let first = insert(&mut list, 16, 16);
    let second = insert(&mut list, 16, 16);
    let third = insert(&mut list, 4, 16);
    for &handle in first[1..].iter().chain(&second[1..]) {
        list.release(handle);
    }
    for &handle in [first[0], second[0]].iter().chain(&third) {
        list.pin(handle);
    }
    let mut evictions = Evictions::default();
    list.decay(1, &mut ROOMY.clone(), &mut evictions);
    assert_eq!(list.moves().len(), 1, "the first page's item");
    assert_eq!(list.moves()[0].to.page, 1);
    list.purge(1, &mut evictions);
    assert_eq!(list.moves().len(), 1, "no drain while the move waits");
    assert!(list.page(1).is_some(), "the page the move lands on stays");
    list.forget_moves();
    list.purge(1, &mut evictions);
    assert_eq!(list.moves().len(), 2, "the second page's two items");
    assert!(list.page(1).is_none());
    assert!(list.moves().iter().all(|m| m.to.page == 2));
}

/// A shrink opens the smallest page its items pack into, not the smallest that holds their
/// texels, and where none smaller packs them it opens none until they change. A 256 × 4 item and
/// a 16² one, 1280 texels, on a page grown to 512²: twice their texels fit the 64² first edge,
/// which the wide item does not, so the window ends in a 256² page and both move. Two 200 × 40
/// items with a 4 × 200 between them in the slab, 16 800 texels, fit a 256² page twice over and by
/// their sides, but its shelves of 40 and 200 rows leave the second wide item no row: no page
/// opens through three windows, the page stalled. With the tall item gone the contents changed, and
/// the two wide ones shrink into a 256² page a window later.
#[test]
fn a_shrink_opens_the_smallest_page_its_items_pack_into() {
    let mut evictions = Evictions::default();
    let mut insert = |list: &mut PageList, w: u32, h: u32| {
        list.allocate(Tenant::Glyphs.owner(), UVec2::new(w, h), 0, &mut evictions)
            .unwrap()
            .handle
    };
    let mut list = list(64, 512, 1 << 30);
    let filler = insert(&mut list, 400, 400);
    let wide = insert(&mut list, 256, 4);
    let small = insert(&mut list, 16, 16);
    assert_eq!(list.page(0).unwrap().edge(), 512);
    list.release(filler);
    for frame in 1..120 {
        assert!(decay(&mut list, frame, ROOMY).moves.is_empty(), "{frame}");
    }
    assert_eq!(decay(&mut list, 120, ROOMY).moves.len(), 2);
    assert!(list.page(0).is_none());
    assert_eq!(list.page(1).unwrap().edge(), 256);
    assert_eq!(at(&list, wide).0, 1);
    assert_eq!(at(&list, small).0, 1);

    let mut list = super::list(64, 512, 1 << 30);
    let filler = insert(&mut list, 300, 4);
    let first = insert(&mut list, 200, 40);
    let tall = insert(&mut list, 4, 200);
    let second = insert(&mut list, 200, 40);
    list.release(filler);
    for frame in 1..=3 * 120 {
        assert!(decay(&mut list, frame, ROOMY).moves.is_empty(), "{frame}");
        assert!(list.page(1).is_none(), "{frame}: no page opened");
    }
    assert!(list.is_stalled(0), "no page packs the three");
    list.release(tall);
    for frame in 361..480 {
        assert!(decay(&mut list, frame, ROOMY).moves.is_empty(), "{frame}");
    }
    assert_eq!(decay(&mut list, 480, ROOMY).moves.len(), 2);
    assert_eq!(list.page(1).unwrap().edge(), 256);
    assert_eq!((at(&list, first).0, at(&list, second).0), (1, 1));
}

/// A shrink whose target an insert fills stalls, and the list ends on one page: the walk passes the
/// stalled large page and drains the small one back into it. Two 32² items on a 128² page, an
/// eighth, shrink at the window's end into a 64² page under a budget of one move, the first item
/// moving. Three inserts fill the small page while the large one drains; the next frame the second
/// item finds no room, and the large page stalls. The frame after, the small page's four items,
/// 4096 texels, fit half the large page's free 15 360: they drain back, the small page closes, and
/// the five items sit on the large page.
#[test]
fn a_shrink_whose_target_fills_ends_on_one_page() {
    let mut list = list(32, 128, 1 << 20);
    let items = insert(&mut list, 5, 32);
    for &handle in &items[2..] {
        list.release(handle);
    }
    let one = MoveBudget {
        texels: u64::MAX,
        moves: 1,
    };
    for frame in 1..120 {
        assert!(decay(&mut list, frame, one).moves.is_empty(), "{frame}");
    }
    assert_eq!(decay(&mut list, 120, one).moves.len(), 1);
    assert_eq!(list.page(1).unwrap().edge(), 64, "the shrink's page");
    let filler = insert(&mut list, 3, 32);
    assert!(filler.iter().all(|&handle| at(&list, handle).0 == 1));
    assert!(decay(&mut list, 121, ROOMY).moves.is_empty());
    assert!(list.is_stalled(0));
    let back = decay(&mut list, 122, ROOMY).moves;
    assert_eq!(back.len(), 4);
    assert!(back.iter().all(|m| m.from.page == 1 && m.to.page == 0));
    assert!(list.page(1).is_none(), "the small page drained back");
    assert_eq!(list.page(0).unwrap().live_texels(), 5 * 32 * 32);
}

/// An empty list closes its last page an expiry window after it emptied, and a purge closes it at
/// once, so a list a frame once drew holds no page for good. Two 16² items on a 32² page go at
/// frame 0: the page stays through frame 118 and closes at 119, the window's last frame. Another
/// list's page, emptied the same way, closes at the purge that follows.
#[test]
fn an_empty_list_closes_its_last_page() {
    let mut list = list(32, 32, 1 << 20);
    for handle in insert(&mut list, 2, 16) {
        list.release(handle);
    }
    for frame in 0..119 {
        let _ = decay(&mut list, frame, ROOMY);
        assert!(list.page(0).is_some(), "{frame}");
    }
    let _ = decay(&mut list, 119, ROOMY);
    assert!(list.page(0).is_none(), "closed at the window's end");
    assert_eq!(list.bytes(), 0);
    assert_eq!(list.slots(), PageSlots::FIRST, "a draw reads the stand-in");

    let mut purged = super::list(32, 32, 1 << 20);
    for handle in insert(&mut purged, 2, 16) {
        purged.release(handle);
    }
    assert!(!purged.purge(1, &mut Evictions::default()), "no move waits");
    assert!(purged.page(0).is_none(), "closed at once");
}

/// The age-out caps its evictions at 32 a frame up to four times the soft budget, and lifts the cap
/// past it. 40 idle 8² items fill 2560 bytes on three 32² pages. Under a budget of 640 they are
/// exactly four times it, a pressure of 4 and an age of 25: at frame 26, 32 go. Under 639 they are
/// past four times: all 40 go.
#[test]
fn the_age_out_cap_holds_to_four_times_the_budget() {
    for (soft, gone) in [(640, 32), (639, 40)] {
        let mut list = list(32, 32, soft);
        let _ = insert(&mut list, 40, 8);
        assert_eq!(list.live_page_bytes(), 4 * 640);
        assert_eq!(decay(&mut list, 25, ROOMY).evicted.len(), 0, "{soft}");
        assert_eq!(decay(&mut list, 26, ROOMY).evicted.len(), gone, "{soft}");
    }
}
