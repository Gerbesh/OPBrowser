//! Overlay scrollbar for the root document. The track does not reduce layout width.
use super::*;
use std::cell::Cell;

const TRACK_WIDTH: i32 = 9;
const MIN_THUMB: i32 = 28;

#[derive(Clone, Copy)]
struct Track {
    viewport: i32,
    limit: i32,
    length: i32,
}

impl Track {
    fn new(height: i32, limit: i32) -> Option<Self> {
        let viewport = height.saturating_sub(TOOLBAR_HEIGHT);
        if viewport < 2 || limit <= 0 {
            return None;
        }
        let v = i64::from(viewport);
        let length = (v * v / (v + i64::from(limit))) as i32;
        Some(Self {
            viewport,
            limit,
            length: length.max(MIN_THUMB).min(viewport - 1),
        })
    }

    fn top(self, offset: i32) -> i32 {
        TOOLBAR_HEIGHT + scale(offset, self.limit, self.viewport - self.length)
    }

    fn offset(self, y: i32, grip: i32) -> i32 {
        scale(
            y.saturating_sub(TOOLBAR_HEIGHT).saturating_sub(grip),
            self.viewport - self.length,
            self.limit,
        )
    }

    fn page(self, y: i32, offset: i32) -> Option<i32> {
        let top = self.top(offset);
        let step = (self.viewport - self.viewport / 10).max(1);
        if y < top {
            Some(-step)
        } else if y >= top + self.length {
            Some(step)
        } else {
            None
        }
    }
}

fn scale(pos: i32, from: i32, to: i32) -> i32 {
    let value = i64::from(pos.clamp(0, from)) * i64::from(to);
    ((value + i64::from(from / 2)) / i64::from(from)) as i32
}

pub(super) fn thumb(h: i32) -> Option<(i32, i32)> {
    let track = Track::new(h, scroll_limit(h))?;
    Some((track.top(SCROLL_Y.load(Ordering::SeqCst)), track.length))
}

#[derive(Clone, Copy)]
struct Press {
    hwnd: HWND,
    // A track click also captures the mouse, so the page never sees its release.
    grip: Option<i32>,
    last_y: i32,
}

thread_local! {
    static PRESS: Cell<Option<Press>> = const { Cell::new(None) };
}

pub(super) fn cancel(hwnd: HWND) {
    if PRESS.get().is_some_and(|press| press.hwnd == hwnd) {
        PRESS.set(None);
        unsafe {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
        }
    }
}

pub(super) fn interact(hwnd: HWND, msg: u32, x: i32, y: i32, w: i32, h: i32) -> bool {
    if msg == WM_LBUTTONDOWN {
        cancel(hwnd);
        if x < (w - TRACK_WIDTH).max(0) || x >= w || y < TOOLBAR_HEIGHT || y >= h {
            return false;
        }
        let Some(track) = Track::new(h, scroll_limit(h)) else {
            return false;
        };
        let offset = SCROLL_Y.load(Ordering::SeqCst);
        let page = track.page(y, offset);
        unsafe { SetCapture(hwnd) };
        PRESS.set(Some(Press {
            hwnd,
            grip: page.is_none().then_some(y - track.top(offset)),
            last_y: y,
        }));
        if let Some(delta) = page {
            scroll_document_delta(hwnd, delta);
        }
        return true;
    }
    let Some(mut press) = PRESS.get().filter(|press| press.hwnd == hwnd) else {
        return false;
    };
    if !matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP) || unsafe { GetCapture() } != hwnd {
        cancel(hwnd);
        return false;
    }
    // Skip stationary moves. On very long pages a single thumb pixel
    // represents many document pixels and a plain click must not shift them.
    if let Some(grip) = press.grip
        && y != press.last_y
        && let Some(track) = Track::new(h, scroll_limit(h))
    {
        press.last_y = y;
        PRESS.set(Some(press));
        let target = track.offset(y, grip.min(track.length - 1));
        scroll_document_delta(hwnd, target.saturating_sub(SCROLL_Y.load(Ordering::SeqCst)));
    }
    if msg == WM_LBUTTONUP {
        cancel(hwnd);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_tracks_document_and_keeps_the_grip_offset() {
        let track = Track::new(TOOLBAR_HEIGHT + 400, 1200).unwrap();
        assert_eq!(track.length, 100);
        for (scroll, top) in [(0, 0), (600, 150), (1200, 300)] {
            assert_eq!(track.top(scroll), TOOLBAR_HEIGHT + top);
            assert_eq!(track.offset(track.top(scroll) + 35, 35), scroll);
        }
        let top = track.top(600);
        assert_eq!(track.page(top - 1, 600), Some(-360));
        assert_eq!(track.page(top, 600), None);
        assert_eq!(track.page(top + 99, 600), None);
        assert_eq!(track.page(top + 100, 600), Some(360));
    }

    #[test]
    fn no_overflow_or_usable_track_and_extreme_drag_bounds() {
        assert!(Track::new(TOOLBAR_HEIGHT + 800, 0).is_none());
        assert!(Track::new(TOOLBAR_HEIGHT + 1, 700).is_none());
        for viewport in [5, 800, 200_000] {
            let track = Track::new(TOOLBAR_HEIGHT + viewport, i32::MAX).unwrap();
            assert_eq!(track.length, MIN_THUMB.min(viewport - 1));
            assert_eq!(track.top(-1), TOOLBAR_HEIGHT);
            assert_eq!(
                track.top(i32::MAX) + track.length,
                TOOLBAR_HEIGHT + viewport
            );
            assert_eq!(track.offset(i32::MIN, 2), 0);
            assert_eq!(track.offset(i32::MAX, 2), i32::MAX);
        }
    }
}
