//! The rule in `Response`'s doc, held over every widget's response: no wrapper derefs to it.

use std::ops::Deref;

use static_assertions::assert_not_impl_any;

use crate::widget_core::inner_response::InnerResponse;
use crate::widgets::tooltip::TooltipResponse;

assert_not_impl_any!(InnerResponse<()>: Deref);
assert_not_impl_any!(TooltipResponse: Deref);
