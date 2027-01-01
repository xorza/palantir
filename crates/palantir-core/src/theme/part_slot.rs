//! [`PartSlot`]: one part of a theme, its type erased.

#![expect(
    clippy::disallowed_methods,
    reason = "an app picks the types of its theme parts"
)]

use std::any::{Any, TypeId};
use std::fmt::Debug;
use std::rc::Rc;

use crate::theme::color_scheme::ColorScheme;
use crate::theme::theme_part::ThemePart;
use crate::theme::theme_slots::{ThemeSlot, ThemeSlots, ThemeText};
use crate::theme::theme_value_error::ThemeValueError;

const WRONG_PART: &str = "a part is read as the type it was made as";

/// One part, with its type to find it by. Shared, as a widget holds its part across the
/// `&mut Recorder` it records with, and a copy per widget would be a large one.
#[derive(Clone, Debug)]
pub(crate) struct PartSlot {
    id: TypeId,
    part: Rc<dyn ErasedPart>,
}

impl PartSlot {
    pub(crate) fn new<T: ThemePart>(part: T) -> Self {
        Self {
            id: TypeId::of::<T>(),
            part: Rc::new(part),
        }
    }

    /// The part, `None` for one of another type. Inlined, as each widget reads its part.
    #[inline]
    pub(super) fn get<T: ThemePart>(&self) -> Option<Rc<T>> {
        if self.id != TypeId::of::<T>() {
            return None;
        }
        let part: Rc<dyn Any> = Rc::<dyn ErasedPart>::clone(&self.part);
        Some(part.downcast().expect(WRONG_PART))
    }

    /// Whether `other` holds a part of the same type.
    pub(super) fn is_like(&self, other: &Self) -> bool {
        self.id == other.id
    }

    /// The part to write, as a copy of its own where something else holds it.
    fn writable(&mut self) -> &mut dyn ErasedPart {
        if Rc::get_mut(&mut self.part).is_none() {
            self.part = self.part.copy();
        }
        Rc::get_mut(&mut self.part).expect("a part of its own")
    }

    /// Hold the values of `from`, in this slot's own buffers where nothing else holds them.
    pub(super) fn fill(&mut self, from: &Self) {
        match Rc::get_mut(&mut self.part) {
            Some(part) if self.id == from.id => part.copy_from(&*from.part),
            _ => *self = from.copied(),
        }
    }

    pub(crate) fn copied(&self) -> Self {
        Self {
            id: self.id,
            part: self.part.copy(),
        }
    }

    /// Become the blend of `from` and `to` at `t`. All three hold a part of one type.
    pub(super) fn blend(&mut self, from: &Self, to: &Self, t: f32) {
        self.writable().blend(&*from.part, &*to.part, t);
    }

    /// The stock part of the same type.
    pub(crate) fn stock_of(&self, scheme: ColorScheme) -> Self {
        Self {
            id: self.id,
            part: self.part.stock_of(scheme),
        }
    }
}

impl ThemeSlots for PartSlot {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        self.part.each_slot(visit);
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        self.writable().each_text_mut(visit);
    }

    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.part.check_values()
    }
}

impl PartialEq for PartSlot {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && (Rc::ptr_eq(&self.part, &other.part) || self.part.equals(&*other.part))
    }
}

/// What a slot asks of a part whose type it does not know. Each `&dyn` it takes is a part of the
/// same type as `self`.
trait ErasedPart: Any + Debug + ThemeSlots {
    fn stock_of(&self, scheme: ColorScheme) -> Rc<dyn ErasedPart>;
    fn copy(&self) -> Rc<dyn ErasedPart>;
    /// Become `from`, in the buffers this part holds.
    fn copy_from(&mut self, from: &dyn ErasedPart);
    /// Become the blend of `from` and `to` at `t`, in the buffers this part holds.
    fn blend(&mut self, from: &dyn ErasedPart, to: &dyn ErasedPart, t: f32);
    fn equals(&self, other: &dyn ErasedPart) -> bool;
}

impl<T: ThemePart> ErasedPart for T {
    fn stock_of(&self, scheme: ColorScheme) -> Rc<dyn ErasedPart> {
        Rc::new(T::stock(scheme))
    }

    fn copy(&self) -> Rc<dyn ErasedPart> {
        Rc::new(self.clone())
    }

    fn copy_from(&mut self, from: &dyn ErasedPart) {
        self.clone_from(typed(from));
    }

    fn blend(&mut self, from: &dyn ErasedPart, to: &dyn ErasedPart, t: f32) {
        T::lerp_into(typed(from), typed(to), t, self);
    }

    fn equals(&self, other: &dyn ErasedPart) -> bool {
        *self == *typed(other)
    }
}

fn typed<T: ThemePart>(part: &dyn ErasedPart) -> &T {
    (part as &dyn Any).downcast_ref().expect(WRONG_PART)
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::theme::part_slot::{PartSlot, WRONG_PART};
    use crate::theme::theme_part::ThemePart;
    use std::any::{Any, TypeId};

    impl PartSlot {
        /// The part to write, `None` for one of another type.
        pub(crate) fn get_mut<T: ThemePart>(&mut self) -> Option<&mut T> {
            if self.id != TypeId::of::<T>() {
                return None;
            }
            let part: &mut dyn Any = self.writable();
            Some(part.downcast_mut().expect(WRONG_PART))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internals::panic_probe;
    use crate::theme::theme_part::test_internals::{Badge, Hinge};

    /// A slot gives its part as the type it was made as and as no other, shared with whoever holds
    /// it, and refuses to blend parts of two types.
    #[test]
    fn a_part_is_read_as_the_type_it_was_made_as() {
        let mut hinge = PartSlot::new(Hinge { width: 5.0 });
        let badge = PartSlot::new(Badge::stock(ColorScheme::Light));
        assert_eq!(hinge.get::<Badge>(), None);
        assert!(hinge.is_like(&hinge.stock_of(ColorScheme::Dark)));
        assert!(!hinge.is_like(&badge));

        let held = hinge.get::<Hinge>().unwrap();
        assert_eq!(*held, Hinge { width: 5.0 });
        assert!(Rc::ptr_eq(&held, &hinge.get().unwrap()), "one part");

        let (from, to) = (hinge.stock_of(ColorScheme::Light), hinge.copied());
        hinge.blend(&from, &to, 0.5);
        assert_eq!(
            hinge.get(),
            Some(Rc::new(Hinge { width: 4.0 })),
            "of 3 and 5"
        );
        assert_eq!(*held, Hinge { width: 5.0 }, "what a widget holds stays");
        panic_probe::assert_panics_with(WRONG_PART, || hinge.blend(&from, &badge, 0.5));
    }

    /// A fill takes the values, never the part itself: into the part the slot has while nothing else
    /// holds it, else into a new one, as where the slot had a part of another type.
    #[test]
    fn a_fill_writes_a_part_of_its_own() {
        let from = PartSlot::new(Hinge { width: 7.0 });
        let mut slot = PartSlot::new(Hinge { width: 5.0 });
        let own = Rc::as_ptr(&slot.get::<Hinge>().unwrap());
        slot.fill(&from);
        let held = slot.get::<Hinge>().unwrap();
        assert_eq!((held.width, Rc::as_ptr(&held)), (7.0, own));

        slot.fill(&from.stock_of(ColorScheme::Dark));
        assert_eq!(slot.get::<Hinge>().unwrap().width, 3.0);
        assert_eq!(held.width, 7.0, "what a widget holds stays");

        let mut badge = PartSlot::new(Badge::stock(ColorScheme::Light));
        badge.fill(&from);
        assert_eq!(badge, from);
        assert!(!Rc::ptr_eq(
            &badge.get::<Hinge>().unwrap(),
            &from.get().unwrap()
        ));
    }
}
