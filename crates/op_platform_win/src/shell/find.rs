//! Match painted text runs only. Keep positions in document coordinates.
use super::*;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, GetTextExtentExPointW, HDC, HFONT,
};

// One scratch DC per search, initialized only on the first matching run.
// Keep the most recent font across runs and release it after deselecting.
#[derive(Default)]
struct Metrics {
    dc: HDC,
    font: HFONT,
    style: Option<(i32, bool, bool)>,
    units: Vec<u16>,
    advances: Vec<i32>,
    // One interval per lowercase scalar, including case expansions.
    spans: Vec<(i32, i32)>,
}

impl Drop for Metrics {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

impl Metrics {
    fn select(&mut self, size: i32, bold: bool, italic: bool) -> bool {
        if self.style == Some((size, bold, italic)) {
            return true;
        }
        if self.dc.is_null() {
            self.dc = unsafe { CreateCompatibleDC(null_mut()) };
        }
        if self.dc.is_null() {
            return false;
        }
        let face = wide(op_paint::TEXT_FONT_FAMILY);
        let font = unsafe {
            CreateFontW(
                size.saturating_neg(),
                0,
                0,
                0,
                if bold { FW_BOLD } else { FW_NORMAL } as i32,
                u32::from(italic),
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_DONTCARE) as u32,
                face.as_ptr(),
            )
        };
        if font.is_null() {
            return false;
        }
        unsafe {
            if SelectObject(self.dc, font).is_null() {
                DeleteObject(font);
                return false;
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
        self.font = font;
        self.style = Some((size, bold, italic));
        true
    }

    // Mirror paint_text_segment, including independent link runs. One
    // cumulative GDI query replaces measuring every matching prefix.
    fn segment(&mut self, text: &str, x: i32, letter: i32, word: i32) -> i32 {
        if text.is_empty() {
            return x;
        }
        self.units.clear();
        self.units.extend(text.encode_utf16());
        self.advances.resize(self.units.len(), 0);
        let mut size: SIZE = unsafe { zeroed() };
        let mut fit = 0;
        let measured = unsafe {
            GetTextExtentExPointW(
                self.dc,
                self.units.as_ptr(),
                self.units.len() as i32,
                i32::MAX,
                &mut fit,
                self.advances.as_mut_ptr(),
                &mut size,
            )
        } != 0
            && fit as usize == self.units.len();
        let mut cursor = x;
        let mut index = 0;
        let mut extra = 0i32;
        for ch in text.chars() {
            let start = index;
            index += ch.len_utf16();
            let left = cursor;
            if measured && letter == 0 && word == 0 {
                cursor = x.saturating_add(self.advances[index - 1]);
            } else {
                // Spaced text is painted scalar by scalar in the renderer.
                let mut glyph: SIZE = unsafe { zeroed() };
                unsafe {
                    GetTextExtentPoint32W(
                        self.dc,
                        self.units[start..].as_ptr(),
                        ch.len_utf16() as i32,
                        &mut glyph,
                    );
                }
                cursor = cursor.saturating_add(glyph.cx);
                if ch == ' ' {
                    cursor = cursor.saturating_add(word);
                    extra = extra.saturating_add(word);
                }
            }
            self.spans.extend(ch.to_lowercase().map(|_| (left, cursor)));
            if index < self.units.len() {
                cursor = cursor.saturating_add(letter);
                extra = extra.saturating_add(letter);
            }
        }
        if measured {
            x.saturating_add(size.cx.saturating_add(extra).max(0))
        } else {
            cursor
        }
    }

    fn measure(&mut self, text: &str, links: &[op_paint::LinkSpan], letter: i32, word: i32) {
        self.spans.clear();
        let mut start = 0;
        let mut cursor = 0;
        for link in links {
            if link.start >= link.end {
                continue;
            }
            if let (Some(plain), Some(label)) =
                (text.get(start..link.start), text.get(link.start..link.end))
            {
                cursor = self.segment(plain, cursor, letter, word);
                cursor = self.segment(label, cursor, letter, word);
                start = link.end;
            }
        }
        self.segment(&text[start..], cursor, letter, word);
    }
}

#[derive(Default)]
pub(super) struct Find {
    pub query: String,
    pub hits: Vec<(i32, i32, i32, i32)>,
    pub current: usize,
}

fn hits(query: &str) -> Vec<(i32, i32, i32, i32)> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    let needle = query.to_lowercase();
    let Some(list) = DISPLAY_LIST.get().and_then(|list| list.read().ok()) else {
        return out;
    };
    let mut metrics = Metrics::default();
    for command in &list.commands {
        let mut item = command;
        let mut clip = None;
        while let PaintCommand::Clipped { rect, command } = item {
            clip = Some(*rect);
            item = command;
        }
        let PaintCommand::Text {
            x,
            y,
            text,
            font_size,
            bold,
            italic,
            letter_spacing,
            word_spacing,
            links,
            ..
        } = item
        else {
            continue;
        };
        let size = (*font_size).clamp(6, 250);
        if clip.is_some_and(|r| *y >= r.y.saturating_add(r.height) || y.saturating_add(size) <= r.y)
        {
            continue;
        }
        let lower = text.to_lowercase();
        let mut matches = lower.match_indices(&needle).peekable();
        if matches.peek().is_none() {
            continue;
        }
        {
            let _guard = op_paint::GDI_TEXT_LOCK
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !metrics.select(*font_size, *bold, *italic) {
                continue;
            }
            metrics.measure(text, links, *letter_spacing, *word_spacing);
        }
        let mut last = 0;
        let mut offset = 0;
        for (start, matched) in matches {
            offset += lower[last..start].chars().count();
            let first = offset;
            offset += matched.chars().count();
            last = start + matched.len();
            let Some(&(.., end)) = metrics.spans.get(offset - 1) else {
                break;
            };
            let left = x.saturating_add(metrics.spans[first].0);
            let right = x.saturating_add(end);
            if clip.is_some_and(|r| left >= r.x.saturating_add(r.width) || right <= r.x) {
                continue;
            }
            out.push((left, *y, right, size));
            if out.len() == 5000 {
                return out;
            }
        }
    }
    out
}

pub(crate) fn cancel_find(hwnd: HWND) {
    if read(|ui| ui.find.is_some()) {
        update(|ui| ui.find = None);
        unsafe {
            ShowWindow(GetDlgItem(hwnd, FIND), SW_HIDE);
        }
        redraw(hwnd);
    }
}

pub(super) fn start_find(hwnd: HWND) {
    if read(|ui| ui.view.home) {
        focus(hwnd, SEARCH);
        return;
    }
    if !read(|ui| ui.find.is_some()) {
        update(|ui| ui.find = Some(Find::default()));
        layout(hwnd);
        refresh(hwnd, true);
    }
    focus(hwnd, FIND);
    redraw(hwnd);
}

fn reveal(hwnd: HWND) {
    if let Some((_, y, _, _)) = read(|ui| {
        ui.find
            .as_ref()
            .and_then(|f| f.hits.get(f.current).copied())
    }) {
        let delta = y
            .saturating_sub((bounds(hwnd).1 - TOOLBAR_HEIGHT) / 3)
            .saturating_sub(SCROLL_Y.load(Ordering::SeqCst));
        scroll_document_delta(hwnd, delta);
    }
    redraw(hwnd);
}

pub(crate) fn refresh(hwnd: HWND, reveal_hit: bool) {
    if !read(|ui| ui.find.is_some()) {
        return;
    }
    let query = control_text(hwnd, FIND);
    let hits = hits(&query);
    update(|ui| {
        if let Some(f) = &mut ui.find {
            if f.query != query || f.current >= hits.len() {
                f.current = 0;
            }
            f.query = query;
            f.hits = hits;
        }
    });
    if reveal_hit {
        reveal(hwnd);
    }
}

pub(super) fn find_next(hwnd: HWND, backwards: bool) {
    update(|ui| {
        if let Some(f) = &mut ui.find
            && !f.hits.is_empty()
        {
            let n = f.hits.len();
            f.current = (f.current + if backwards { n - 1 } else { 1 }) % n;
        }
    });
    reveal(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_edges_match_unicode_paint_and_link_spacing() {
        let _guard = op_paint::GDI_TEXT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut metrics = Metrics::default();
        assert!(metrics.select(22, true, true));
        let prefix = "WWW iİ😊 ";
        let label = "Снег";
        let text = format!("{prefix}{label}");
        let links = [op_paint::LinkSpan {
            start: prefix.len(),
            end: text.len(),
            href: String::new(),
        }];
        metrics.measure(&text, &links, 0, 0);
        let x = crate::paint_text_segment(metrics.dc, 0, 0, prefix, Color::WHITE, 0, 0);
        let width = crate::paint_text_segment(metrics.dc, x, 0, label, Color::WHITE, 0, 0);
        let start = prefix.to_lowercase().chars().count();
        assert_eq!(metrics.spans.len(), text.to_lowercase().chars().count());
        assert_eq!(metrics.spans[start].0, x);
        assert_eq!(metrics.spans.last().unwrap().1, x + width);
        assert!(metrics.spans[0].1 > metrics.spans[4].1 - metrics.spans[4].0);
        metrics.measure(&text, &links, 3, 7);
        let spaced = crate::paint_text_segment(metrics.dc, 0, 0, prefix, Color::WHITE, 3, 7);
        assert_eq!(metrics.spans[start].0, spaced);
        assert_eq!(metrics.spans[1].0, metrics.spans[0].1 + 3);
    }

    #[test]
    fn search_counts_repeated_visible_text_and_does_not_change_url() {
        let _lock = crate::tests::WINDOW_TEST_LOCK.lock().unwrap();
        let window = NativeBrowserWindow::create(
            "Find",
            DisplayList {
                commands: vec![PaintCommand::Text {
                    x: 2,
                    y: 870,
                    text: "Снег и снег".into(),
                    font_size: 18,
                    bold: false,
                    italic: false,
                    underline: false,
                    line_through: false,
                    letter_spacing: 0,
                    word_spacing: 0,
                    color: Color::WHITE,
                    links: vec![],
                }],
            },
        )
        .unwrap();
        window.set_address("https://example.test");
        start_find(window.hwnd);
        unsafe {
            SetWindowTextW(GetDlgItem(window.hwnd, FIND), wide("снег").as_ptr());
        }
        assert_eq!(read(|ui| ui.find.as_ref().unwrap().hits.len()), 2);
        find_next(window.hwnd, true);
        assert_eq!(read(|ui| ui.find.as_ref().unwrap().current), 1);
        assert!(SCROLL_Y.load(Ordering::SeqCst) > 0);
        cancel_find(window.hwnd);
        assert_eq!(window.address(), "https://example.test");
    }
}
