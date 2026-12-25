//! Tweens and springs: how a row advances, settles, and is swept.

use crate::animation::AnimationMap;

mod derive;
mod duration;
mod eviction;
mod retarget;
mod snap;
mod spring;
mod support;
mod ui_animate;

impl AnimationMap {
    fn is_empty(&self) -> bool {
        self.stores.is_empty()
    }
}
