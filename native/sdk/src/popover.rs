//! A status bar popover whose body is built only while it shows.

use rune::El;
use rune_kit::Popover;

/// `popover` with `body` built only when `open`: a closed popover drops its child, and a status bar item is built
/// on every frame that rebuilds the view.
pub fn lazy(popover: Popover, open: bool, body: impl FnOnce() -> El) -> Popover {
    if open { popover.child(body()) } else { popover }
}
