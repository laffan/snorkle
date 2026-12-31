//! Whether the pointer (trackpad, mouse) is over the chrome's sidebar
//! (`ContentEvents::sidebar_pointer`), for both hosts.
//!
//! The chrome says where its sidebar is (`set_frame`, `None` while it is
//! hidden) and the host where the pointer is (`moved`, `None` once it has
//! left the window or stopped hovering). No page is ever over the sidebar
//! (an attached one is beside the page, a flyout is cut out of it), so the
//! two are enough: no hit test. Either can change the answer: the sidebar
//! may slide in under a pointer that is still.

use std::cell::Cell;

/// x, y, width, height, in window points from the top left.
pub type Frame = (f64, f64, f64, f64);

#[derive(Default)]
pub struct SidebarPointer {
    frame: Cell<Option<Frame>>,
    at: Cell<Option<(f64, f64)>>,
    said: Cell<bool>,
}

impl SidebarPointer {
    /// Where the sidebar is. `Some(over)` when that changes the answer.
    pub fn set_frame(&self, frame: Option<Frame>) -> Option<bool> {
        let usable = |f: &Frame| [f.0, f.1, f.2, f.3].iter().all(|v| v.is_finite()) && f.2 > 0.0 && f.3 > 0.0;
        self.frame.set(frame.filter(usable));
        self.look()
    }

    /// Where the pointer is. `Some(over)` when that changes the answer.
    pub fn moved(&self, at: Option<(f64, f64)>) -> Option<bool> {
        self.at.set(at.filter(|p| p.0.is_finite() && p.1.is_finite()));
        self.look()
    }

    fn look(&self) -> Option<bool> {
        let over = match (self.frame.get(), self.at.get()) {
            (Some((x, y, w, h)), Some((px, py))) => px >= x && px < x + w && py >= y && py < y + h,
            _ => false,
        };
        (self.said.replace(over) != over).then_some(over)
    }
}

#[cfg(test)]
mod tests {
    use super::SidebarPointer;

    #[test]
    fn says_only_what_changes() {
        let s = SidebarPointer::default();
        assert_eq!(s.moved(Some((100.0, 300.0))), None, "no sidebar yet");
        assert_eq!(s.set_frame(Some((0.0, 0.0, 264.0, 800.0))), Some(true), "it slid in under a still pointer");
        assert_eq!(s.moved(Some((263.5, 799.0))), None, "still over it");
        assert_eq!(s.moved(Some((264.0, 400.0))), Some(false), "its right edge is the page's");
        assert_eq!(s.moved(Some((900.0, 400.0))), None);
        assert_eq!(s.moved(Some((0.0, 0.0))), Some(true), "every corner of it counts");
        assert_eq!(s.moved(None), Some(false), "out of the window");
        assert_eq!(s.moved(Some((20.0, 790.0))), Some(true), "and back");
        assert_eq!(s.set_frame(None), Some(false), "hidden");
        assert_eq!(s.moved(Some((20.0, 20.0))), None);
    }

    #[test]
    fn odd_values_are_no_place() {
        let s = SidebarPointer::default();
        assert_eq!(s.set_frame(Some((0.0, 0.0, f64::NAN, 800.0))), None);
        assert_eq!(s.moved(Some((10.0, 10.0))), None);
        assert_eq!(s.set_frame(Some((0.0, 0.0, 264.0, 800.0))), Some(true));
        assert_eq!(s.moved(Some((f64::INFINITY, 10.0))), Some(false));
        assert_eq!(s.set_frame(Some((0.0, 0.0, -5.0, 800.0))), None);
    }
}
