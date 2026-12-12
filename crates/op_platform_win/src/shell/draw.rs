//! Resolution-independent GDI primitives for the window frame and start page.
use super::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED};

const BG: u32 = 0xf5f8fc;
const WHITE: u32 = 0xffffff;
const INK: u32 = 0x172b44;
const QUIET: u32 = 0x52647c;
const BLUE: u32 = 0x245dda;
const EDGE: u32 = 0xd7e0ec;
const STRIP: u32 = 0xe3eaf3;
const MDL: &str = "Segoe MDL2 Assets";

fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}

pub(super) fn font(size: i32, weight: i32, face: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            CLEARTYPE_QUALITY.into(),
            0,
            wide(face).as_ptr(),
        )
    }
}

struct Canvas(HDC);
impl Canvas {
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.0, rgb(color));
            FillRect(
                self.0,
                &RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                brush,
            );
        }
    }

    fn ink(&self, color: u32) {
        unsafe {
            SelectObject(self.0, GetStockObject(NULL_PEN));
            SelectObject(self.0, GetStockObject(DC_BRUSH));
            SetDCBrushColor(self.0, rgb(color));
        }
    }
    fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.ink(color);
        unsafe {
            RoundRect(self.0, x, y, x + w + 1, y + h + 1, r * 2, r * 2);
        }
    }
    fn circle(&self, x: i32, y: i32, r: i32, color: u32) {
        self.round(x - r, y - r, r * 2, r * 2, r, color);
    }
    fn poly(&self, points: &[(i32, i32)], color: u32) {
        let vertices: Vec<_> = points.iter().map(|&(x, y)| POINT { x, y }).collect();
        self.ink(color);
        unsafe {
            Polygon(self.0, vertices.as_ptr(), vertices.len() as i32);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        label: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        size: i32,
        weight: i32,
        color: u32,
        face: &str,
        center: bool,
    ) {
        if w < 1 {
            return;
        }
        let f = font(size, weight, face);
        let mut r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let utf = wide(label);
        unsafe {
            SetBkMode(self.0, TRANSPARENT as i32);
            SetTextColor(self.0, rgb(color));
            let old = SelectObject(self.0, f);
            DrawTextW(
                self.0,
                utf.as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { DT_LEFT },
            );
            SelectObject(self.0, old);
            DeleteObject(f);
        }
    }
    fn icon(&self, icon: &str, cx: i32, cy: i32, size: i32, color: u32) {
        self.text(icon, cx - 18, cy - 18, 36, 36, size, 400, color, MDL, true);
    }
    fn logo(&self, cx: i32, cy: i32, r: i32, bg: u32) {
        self.circle(cx, cy, r, BLUE);
        self.circle(cx, cy, r * 57 / 100, bg);
        let d = r * 3 / 4;
        let x = cx + d;
        let y = cy - d;
        let s = r * 51 / 100;
        self.circle(x, y, s, bg);
        self.poly(
            &[
                (x, y - s),
                (x + s / 3, y - s / 3),
                (x + s, y),
                (x + s / 3, y + s / 3),
                (x, y + s),
                (x - s / 3, y + s / 3),
                (x - s, y),
                (x - s / 3, y - s / 3),
            ],
            0x00ac9b,
        );
    }
}

pub(super) fn placeholder(hwnd: HWND, id: i32) {
    let dc = unsafe { GetDC(hwnd) };
    if dc.is_null() {
        return;
    }
    let (width, height) = bounds(hwnd);
    let hint = match id {
        SEARCH if width > 405 => "Поиск в DuckDuckGo или адрес сайта",
        SEARCH => "Поиск в DuckDuckGo",
        FIND => "Найти на странице",
        _ => "Введите адрес сайта или запрос",
    };
    Canvas(dc).text(
        hint,
        3,
        0,
        width - 6,
        height,
        if id == SEARCH { 17 } else { 15 },
        400,
        0x75859b,
        "Segoe UI",
        false,
    );
    unsafe {
        ReleaseDC(hwnd, dc);
    }
}

fn button_inner(item: &DRAWITEMSTRUCT) {
    let dc = Canvas(item.hDC);
    let id = item.CtlID as i32;
    let (x, y) = (item.rcItem.right / 2, item.rcItem.bottom / 2);
    let (icon, size) = match id {
        BACK => ("\u{e72b}", 17),
        FORWARD => ("\u{e72a}", 17),
        RELOAD => ("\u{e72c}", 17),
        HOME => ("\u{e80f}", 17),
        STAR if read(|ui| ui.view.starred) => ("\u{e735}", 19),
        STAR => ("\u{e734}", 19),
        MENU => ("\u{e712}", 18),
        GO => ("\u{e72a}", 15),
        _ => return,
    };
    let disabled = item.itemState & ODS_DISABLED != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
        ScreenToClient(item.hwndItem, &mut pt);
    }
    let hover = !disabled && (0..x * 2).contains(&pt.x) && (0..y * 2).contains(&pt.y);
    let saved = unsafe { SaveDC(dc.0) };
    dc.rect(0, 0, x * 2, y * 2, WHITE);
    if pressed || hover || unsafe { GetFocus() } == item.hwndItem {
        dc.round(
            2,
            2,
            x * 2 - 4,
            y * 2 - 4,
            9,
            if pressed { EDGE } else { 0xeef3fd },
        );
    }
    dc.icon(
        icon,
        x,
        y,
        size,
        if disabled {
            0xb3bfce
        } else if id == GO || id == STAR && read(|ui| ui.view.starred) {
            BLUE
        } else {
            INK
        },
    );
    unsafe {
        RestoreDC(dc.0, saved);
    }
}

pub(crate) fn button(param: LPARAM) -> LRESULT {
    if param == 0 {
        return 0;
    }
    // SAFETY: WM_DRAWITEM supplies a valid structure for this callback.
    button_inner(unsafe { &*(param as *const DRAWITEMSTRUCT) });
    1
}

pub(super) fn shell(hdc: HDC, g: Geometry, ui: &Ui, hwnd: HWND) {
    let dc = Canvas(hdc);
    let w = g.width;
    let view = &ui.view;
    dc.rect(0, 0, w, TAB_HEIGHT, STRIP);
    let (first, count, width) = g.tabs(view);
    for i in first..first + count {
        let x = 9 + (i - first) as i32 * width;
        let active = i == view.active;
        let hover = matches!(ui.hover,Some(ShellAction::Select(n)|ShellAction::Close(n)) if i==n);
        let bg = if active {
            WHITE
        } else if hover {
            0xf0f4fc
        } else {
            STRIP
        };
        if active || hover {
            dc.round(x, 6, width - 2, 35, 10, bg);
            if active {
                dc.rect(x, 26, width - 2, 15, bg);
            }
        } else {
            dc.rect(x + width - 1, 15, 1, 18, 0xc7d2e0);
        }
        if view.loading.get(i).copied().unwrap_or(false) {
            dc.icon("\u{e895}", x + 19, 24, 15, BLUE);
        } else {
            dc.logo(x + 19, 24, 8, bg);
        }
        dc.text(
            &view.titles[i],
            x + 36,
            6,
            width - 69,
            35,
            14,
            if active { 600 } else { 400 },
            if active { INK } else { QUIET },
            "Segoe UI",
            false,
        );
        if ui.hover == Some(ShellAction::Close(i)) {
            dc.circle(x + width - 18, 24, 11, 0xdbe4f3);
        }
        dc.icon("\u{e8bb}", x + width - 18, 24, 10, QUIET);
    }
    let add = 9 + count as i32 * width + 18;
    if ui.hover == Some(ShellAction::New) {
        dc.circle(add, 23, 14, 0xf5f8fe);
    }
    dc.icon("\u{e710}", add, 23, 15, INK);
    dc.rect(0, TAB_HEIGHT, w, TOOLBAR_HEIGHT - TAB_HEIGHT, WHITE);
    dc.rect(0, TOOLBAR_HEIGHT - 1, w, 1, EDGE);
    let focused = unsafe { GetFocus() };
    let selected = focused == unsafe { GetDlgItem(hwnd, ADDRESS) };
    dc.round(
        g.left,
        48,
        g.right - g.left,
        38,
        12,
        if selected { BLUE } else { EDGE },
    );
    dc.round(g.left + 1, 49, g.right - g.left - 2, 36, 11, WHITE);
    if w >= 520 {
        let web = view.address.starts_with("https://")
            && !view.loading.get(view.active).copied().unwrap_or(false)
            && control_text(hwnd, ADDRESS) == view.address;
        dc.icon(
            if web { "\u{e72e}" } else { "\u{e774}" },
            g.left + 20,
            67,
            15,
            if web { 0x008975 } else { QUIET },
        );
    }
    if view.loading.get(view.active).copied().unwrap_or(false) {
        dc.rect(0, TOOLBAR_HEIGHT - 2, w / 3, 2, BLUE);
    }
    if view.home {
        start(&dc, g, ui, focused == unsafe { GetDlgItem(hwnd, SEARCH) });
    }
}

fn start(dc: &Canvas, g: Geometry, ui: &Ui, focused: bool) {
    let w = g.width;
    let h = g.height;
    let y = g.field_y;
    dc.rect(0, TOOLBAR_HEIGHT, w, h - TOOLBAR_HEIGHT, BG);
    if h > y + 215 {
        landscape(dc, w, h, y + 192);
    }
    let small = w < 500 || y - TOOLBAR_HEIGHT < 112;
    let (radius, fontsize, half, gap) = if small {
        (19, 31, 104, 48)
    } else {
        (27, 45, 147, 72)
    };
    dc.logo(w / 2 - half + radius, y - gap, radius, BG);
    dc.text(
        "OPBrowser",
        w / 2 - half + radius * 2 + 14,
        y - gap - 40,
        half * 2,
        80,
        fontsize,
        700,
        INK,
        "Segoe UI",
        false,
    );
    let (left, width) = (g.field, g.field_width);
    dc.round(left - 1, y + 5, width + 2, 59, 19, 0xe8eef7);
    dc.round(left - 1, y + 2, width + 2, 60, 19, 0xe0e8f4);
    dc.round(
        left,
        y,
        width,
        60,
        18,
        if focused { BLUE } else { 0xcad7e7 },
    );
    dc.round(left + 1, y + 1, width - 2, 58, 17, WHITE);
    dc.icon("\u{e721}", left + 28, y + 30, 20, QUIET);
    dc.round(left + width - 51, y + 10, 40, 40, 12, BLUE);
    dc.icon("\u{e72a}", left + width - 31, y + 30, 18, WHITE);
    for (i, (name, url)) in ui.view.shortcuts.iter().take(g.count).enumerate() {
        let tile = g.tile(i);
        let x = (tile.left + tile.right) / 2;
        let top = tile.top;
        let hover = matches!(&ui.hover,Some(ShellAction::Open(target)) if target==url);
        if hover {
            dc.round(tile.left, top, tile.right - tile.left, 86, 14, 0xe3ebf8);
        }
        let (bg, fg) = match i {
            0 => (0xdce9fe, 0x2353ad),
            1 => (0xcff1ea, 0x077767),
            2 => (0xffe6da, 0xc24e23),
            3 => (0xeae3ff, 0x6553bb),
            4 => (0xffdfe6, 0xc43e59),
            _ => (0xd8eef8, 0x247092),
        };
        dc.circle(x, top + 29, 24, bg);
        let initial = name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .collect::<String>();
        dc.text(
            &initial,
            x - 22,
            top + 5,
            44,
            46,
            22,
            650,
            fg,
            "Segoe UI",
            true,
        );
        dc.text(
            name,
            tile.left,
            top + 56,
            tile.right - tile.left,
            25,
            14,
            500,
            INK,
            "Segoe UI",
            true,
        );
    }
}

// A low, layered shoreline built from screen-space vectors. Keep the centre
// clear for the query field, even when the window is unusually wide.
fn landscape(dc: &Canvas, w: i32, h: i32, top: i32) {
    let water = h - (h - top) * 29 / 100;
    let depth = water - top;
    if depth < 50 {
        return;
    }
    let to_screen = |sx: i32, sy: i32| (sx * w / 1000, water - sy * depth / 100);
    let shape = |vertices: &[(i32, i32)], color: u32| {
        let p: Vec<_> = vertices.iter().map(|&(sx, sy)| to_screen(sx, sy)).collect();
        dc.poly(&p, color);
    };
    let (sx, sy) = to_screen(764, 61);
    dc.circle(sx, sy, (depth / 5).min(42), 0xffd6a0);
    shape(
        &[
            (0, 67),
            (115, 56),
            (195, 69),
            (256, 52),
            (315, 58),
            (410, 39),
            (516, 45),
            (622, 28),
            (693, 42),
            (759, 36),
            (918, 72),
            (1000, 68),
            (1000, -2),
            (0, -2),
        ],
        0xe0eaf8,
    );
    shape(
        &[
            (0, 52),
            (130, 36),
            (215, 48),
            (320, 32),
            (395, 35),
            (521, 15),
            (637, 17),
            (685, 29),
            (746, 24),
            (899, 53),
            (1000, 44),
            (1000, -2),
            (0, -2),
        ],
        0xc9dcf1,
    );
    shape(
        &[
            (0, 49),
            (72, 45),
            (176, 30),
            (266, 26),
            (408, 9),
            (511, 3),
            (696, 9),
            (800, 22),
            (907, 27),
            (1000, 38),
            (1000, -1),
            (0, -1),
        ],
        0xabc8e5,
    );
    dc.rect(0, water, w, h - water, 0xd6e9f6);
    for i in 0..6 {
        let len = 62 - i * 8;
        dc.rect(
            sx - len / 2 + (i * 17 % 11),
            water + 7 + i * 8,
            len,
            2,
            0xfff0d7,
        );
    }
    for i in 0..27 {
        dc.rect(
            (i * 137 + 34) % w,
            water + 6 + i * 37 % (h - water),
            18 + (i * 37 % 61),
            2,
            0xc4deef,
        );
    }
    for side in 0..2 {
        let reflect = |x: i32| if side == 0 { x } else { w - x };
        let reach = if side == 0 {
            w * 34 / 100
        } else {
            w * 23 / 100
        };
        let mut points = vec![(reflect(0), water + 11)];
        for i in 0..=48 {
            let x = i * reach / 48;
            let y = water - depth * (48 - i) / 178;
            points.push((reflect(x), y));
            if i % 3 != 1 && i < 44 {
                let tall = (depth * (10 + i * 31 % 23) * (49 - i) / 4900).max(5);
                let wide = (tall / 4).max(2);
                dc.poly(
                    &[
                        (reflect(x), y - tall),
                        (reflect(x + wide), y + 3),
                        (reflect(x - wide), y + 3),
                    ],
                    0x739cbd,
                );
            }
        }
        points.push((reflect(reach), water + 3));
        dc.poly(&points, 0x739cbd);
    }
    let x = w * 54 / 100;
    let y = water + (h - water) / 3;
    dc.poly(
        &[(x - 17, y), (x + 18, y), (x + 11, y + 6), (x - 10, y + 6)],
        0x426b91,
    );
    dc.poly(&[(x - 1, y - 29), (x - 1, y - 2), (x - 15, y - 2)], WHITE);
    dc.poly(
        &[(x + 1, y - 20), (x + 1, y - 2), (x + 14, y - 2)],
        0xf5986e,
    );
}

pub(crate) fn overlays(dc: HDC, w: i32, h: i32) {
    let dc = Canvas(dc);
    read(|ui| {
        if !ui.view.home
            && !ui.view.titles.is_empty()
            && let Some((top, height)) = scroll::thumb(h)
        {
            dc.round(w - 8, top, 6, height, 6, 0x8999af);
        }
        if let Some(find) = &ui.find {
            let x = (w - 356).max(5);
            let y = TOOLBAR_HEIGHT + 6;
            dc.round(x, y, w - x - 7, 44, 10, EDGE);
            dc.round(x + 1, y + 1, w - x - 9, 42, 10, WHITE);
            if !find.query.is_empty() {
                let count = find.hits.len();
                let label = format!(
                    "{}/{}",
                    if count == 0 { 0 } else { find.current + 1 },
                    count
                );
                dc.text(
                    &label,
                    w - 150,
                    y,
                    53,
                    44,
                    13,
                    400,
                    if count > 0 { QUIET } else { 0xb13436 },
                    "Segoe UI",
                    true,
                );
            }
            for (at, glyph) in [(86, "\u{e70e}"), (56, "\u{e70d}"), (25, "\u{e8bb}")] {
                dc.icon(glyph, w - at, y + 22, 13, INK);
            }
            if let Some((x, y, end, size)) = find.hits.get(find.current) {
                let y = y + TOOLBAR_HEIGHT - SCROLL_Y.load(Ordering::SeqCst);
                if y >= TOOLBAR_HEIGHT {
                    dc.rect(*x, y + size + 2, (end - x).max(7), 3, 0xf18437);
                }
            }
        }
        let busy = ui
            .view
            .loading
            .get(ui.view.active)
            .copied()
            .unwrap_or(false);
        let status = if busy {
            Some("Загрузка…")
        } else {
            ui.view
                .error
                .as_deref()
                .or_else(|| (!ui.hint.is_empty()).then_some(ui.hint.as_str()))
        };
        if let Some(status) = status {
            let width = (status.chars().count() as i32 * 8 + 32).clamp(115, (w - 12).max(115));
            dc.round(
                6,
                h - 36,
                width,
                30,
                7,
                if ui.view.error.is_some() && !busy {
                    0x993844
                } else {
                    INK
                },
            );
            dc.text(
                status,
                17,
                h - 36,
                width - 22,
                30,
                14,
                400,
                WHITE,
                "Segoe UI",
                false,
            );
        }
    });
}
