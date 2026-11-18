//! A view whose origin is at its top left.
//!
//! A stack view put into a scroll view through a plain view starts at the
//! bottom when it is shorter than the scroll view; through this one it
//! starts at the top, as a list should. The sidebar, the library panel
//! and Settings > Search use it.

use objc2::rc::Retained;
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::MainThreadMarker;

define_class!(
    /// A view whose origin is at the top left, so a stack view inside a
    /// scroll view starts at the top instead of the bottom.
    // SAFETY: NSView allows subclassing and FlippedView adds no state.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongFlippedView"]
    pub struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    /// An empty flipped view.
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}
