//! [`Page`]: one page of a list, its packer and what its items fill.

use crate::gpu::atlas::atlas_handle::Placement;
use crate::gpu::atlas::page_list::edge_u16;
use crate::gpu::resource::shelf_packer::ShelfPacker;
use glam::U16Vec2;

/// One page: its packer, whose edge is the page's, the texels its items fill, which opening of its
/// slot it is, and the contents its last drain found no room under.
#[derive(Debug)]
pub(crate) struct Page {
    pub(super) packer: ShelfPacker,
    pub(super) live_texels: u64,
    /// The list's count of pages opened when this one opened, so the GPU half tells a page grown in
    /// its slot, whose texels it copies, from another opened there since, whose it does not.
    pub(super) epoch: u32,
    /// The list's [`PageList::content`](super::PageList) at the page's last drain that found no
    /// room for an item, or its last shrink that no smaller page packs, so the same drain is not
    /// planned again until an insert or a free changed the contents: the free texels fit the items,
    /// but not their shapes. The page's own, as another page's drain may still find room. Refused:
    /// the free texels it counted, which another page's drain moves back and forth, so two pages
    /// trade an item for ever.
    pub(super) stalled: Option<u64>,
}

impl Page {
    pub(super) fn new(edge: u32, epoch: u32) -> Self {
        Self {
            packer: ShelfPacker::new(edge_u16(edge)),
            live_texels: 0,
            epoch,
            stalled: None,
        }
    }

    pub(crate) const fn epoch(&self) -> u32 {
        self.epoch
    }

    pub(crate) fn edge(&self) -> u32 {
        u32::from(self.packer.edge())
    }

    pub(super) fn texels(&self) -> u64 {
        u64::from(self.edge()).pow(2)
    }

    pub(super) fn holds(&self, size: U16Vec2) -> bool {
        u32::from(size.max_element()) <= self.edge()
    }

    /// A rectangle of `size` on the page, which sits at `idx`, now taken; `None` where the page
    /// has no room.
    pub(super) fn allocate(&mut self, idx: usize, size: U16Vec2) -> Option<Placement> {
        let placement = Placement {
            page: u8::try_from(idx).expect("a list holds few pages"),
            origin: self.packer.allocate(size)?,
            size,
        };
        self.live_texels += placement.texels();
        Some(placement)
    }

    pub(super) fn deallocate(&mut self, placement: Placement) {
        self.packer.deallocate(placement.origin, placement.size.x);
        self.live_texels -= placement.texels();
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::atlas::page_list::page::Page;

    impl Page {
        pub(crate) const fn live_texels(&self) -> u64 {
            self.live_texels
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::gpu::atlas::page_list::page::Page;
    use crate::gpu::resource::shelf_packer::ShelfPacker;

    impl Page {
        pub(crate) const fn packer(&self) -> &ShelfPacker {
            &self.packer
        }
    }
}
