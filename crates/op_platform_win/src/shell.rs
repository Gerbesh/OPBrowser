//! Native browser controls. Web content is always clipped below this surface.
//! All UI state is confined to the thread owning the Win32 message loop.
use super::*;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Gdi::{BitBlt, SRCCOPY};
use windows_sys::Win32::UI::Controls::{EM_LIMITTEXT, EM_SETSEL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, VK_MENU};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

mod draw;
mod find;
mod scroll;
pub(super) fn cancel_scroll(hwnd: HWND) {
    scroll::cancel(hwnd);
}
#[cfg(test)]
mod tests;
pub(super) use draw::overlays;
use find::{Find, find_next, start_find};
pub(super) use find::{cancel_find, refresh};

pub(super) const HOME: i32 = 107;
pub(super) const STAR: i32 = 108;
pub(super) const MENU: i32 = 109;
pub(super) const SEARCH: i32 = 110;
pub(super) const WAKE: u32 = WM_APP + 4;
pub(super) const FIND: i32 = 111;
const TAB_HEIGHT: i32 = 41;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellAction {
    New,
    Close(usize),
    Select(usize),
    ChooseOption(usize),
    Cycle(bool),
    Reopen,
    Bookmark,
    Home,
    RestoreAddress,
    Open(String),
    BackgroundLink { href: String, x: i32, y: i32 },
}

#[derive(Default, Clone, PartialEq, Eq)]
pub struct ShellView {
    pub titles: Vec<String>,
    pub active: usize,
    pub loading: Vec<bool>,
    pub home: bool,
    pub favorites: Vec<(String, String)>,
    pub shortcuts: Vec<(String, String)>,
    pub starred: bool,
    pub error: Option<String>,
    pub protocol: Option<String>,
    pub address: String,
}

#[derive(Default)]
struct Ui {
    view: ShellView,
    hover: Option<ShellAction>,
    hint: String,
    find: Option<Find>,
}

thread_local! {static UI:RefCell<Ui>=RefCell::new(Ui::default());}

fn read<T>(f: impl FnOnce(&Ui) -> T) -> T {
    UI.with(|ui| f(&ui.borrow()))
}
fn update(f: impl FnOnce(&mut Ui)) {
    UI.with(|ui| f(&mut ui.borrow_mut()));
}

pub(super) fn enabled() -> bool {
    read(|ui| !ui.view.titles.is_empty())
}
pub(super) fn reset() {
    update(|ui| *ui = Ui::default());
}

pub(super) fn control_text(hwnd: HWND, id: i32) -> String {
    let edit = unsafe { GetDlgItem(hwnd, id) };
    let len = unsafe { GetWindowTextLengthW(edit) }.max(0) as usize;
    let mut buffer = vec![0u16; len + 1];
    let actual = unsafe { GetWindowTextW(edit, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..actual.max(0) as usize])
}

fn focus(hwnd: HWND, id: i32) {
    unsafe {
        let control = GetDlgItem(hwnd, id);
        SetFocus(control);
        SendMessageW(control, EM_SETSEL, 0, -1);
    }
}

fn bounds(hwnd: HWND) -> (i32, i32) {
    let mut r: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(hwnd, &mut r) };
    (r.right, r.bottom)
}

fn redraw(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

// Draw a non-editable hint even on a Windows theme without EDIT cue
// banners. It is never a value, a selection or text sent to a provider.
unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        unsafe {
            RemoveWindowSubclass(hwnd, Some(edit_proc), id);
        }
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if msg == WM_PAINT && unsafe { GetWindowTextLengthW(hwnd) } == 0 {
        draw::placeholder(hwnd, id as i32);
    }
    result
}

pub(super) fn setup(hwnd: HWND) -> Vec<*mut c_void> {
    let mut fonts = Vec::new();
    for (id, size) in [(ADDRESS, 16), (SEARCH, 18), (FIND, 15)] {
        let font = draw::font(size, 400, "Segoe UI");
        unsafe {
            let edit = GetDlgItem(hwnd, id);
            if !font.is_null() {
                fonts.push(font);
                SendMessageW(edit, WM_SETFONT, font as usize, 1);
            }
            SendMessageW(edit, EM_LIMITTEXT, if id == FIND { 256 } else { 16384 }, 0);
            SetWindowSubclass(edit, Some(edit_proc), id as usize, 0);
        }
    }
    fonts
}

#[derive(Copy, Clone)]
struct Geometry {
    width: i32,
    height: i32,
    field: i32,
    field_y: i32,
    field_width: i32,
    start: i32,
    step: i32,
    count: usize,
    left: i32,
    right: i32,
}
impl Geometry {
    fn new(w: i32, h: i32, links: usize) -> Self {
        let field_width = (w - 48).clamp(160, 644);
        let field_y = TOOLBAR_HEIGHT + ((h - TOOLBAR_HEIGHT) * 35 / 100).clamp(82, 320);
        let count = links.min(if w < 480 {
            3
        } else if w < 628 {
            4
        } else {
            6
        });
        let step = ((w - 24) / count.max(1) as i32).clamp(64, 105);
        Self {
            width: w,
            height: h,
            field: (w - field_width) / 2,
            field_y,
            field_width,
            start: (w - count as i32 * step) / 2,
            step,
            count,
            left: if w < 520 { 108 } else { 164 },
            right: w - if w < 520 { 44 } else { 92 },
        }
    }
    fn tile(self, i: usize) -> RECT {
        let cx = self.start + self.step * i as i32 + self.step / 2;
        RECT {
            left: cx - self.step / 2 + 2,
            top: self.field_y + 87,
            right: cx + self.step / 2 - 2,
            bottom: self.field_y + 173,
        }
    }
    fn tabs(self, view: &ShellView) -> (usize, usize, i32) {
        let n = view.titles.len();
        let capacity = ((self.width - 60) / 116).max(1) as usize;
        let count = capacity.min(n);
        let first = (view.active + 1).saturating_sub(count).min(n - count);
        let width = ((self.width - 56) / count.max(1) as i32).clamp(72, 235);
        (first, count, width)
    }
    fn action(self, view: &ShellView, x: i32, y: i32, middle: bool) -> Option<ShellAction> {
        if (4..TAB_HEIGHT).contains(&y) && x >= 9 {
            let (first, count, width) = self.tabs(view);
            let col = (x - 9) / width;
            if col < count as i32 {
                let index = first + col as usize;
                return Some(if middle || (x - 9) % width >= width - 32 {
                    ShellAction::Close(index)
                } else {
                    ShellAction::Select(index)
                });
            }
            if !middle && x < 9 + count as i32 * width + 39 {
                return Some(ShellAction::New);
            }
        }
        if view.home && !middle {
            for i in 0..self.count {
                let r = self.tile(i);
                if (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y) {
                    return Some(ShellAction::Open(view.shortcuts[i].1.clone()));
                }
            }
        }
        None
    }
}

pub(super) fn layout(hwnd: HWND) {
    let (w, h) = bounds(hwnd);
    let g = read(|ui| Geometry::new(w, h, ui.view.shortcuts.len()));
    let compact = w < 520;
    let (home, find) = read(|ui| (ui.view.home, ui.find.is_some()));
    let unit = if compact { 32 } else { 38 };
    let inset = if compact { 9 } else { 38 };
    for (id, x, y, width, height, show) in [
        (BACK, 6, 49, unit, 36, true),
        (FORWARD, 6 + unit, 49, unit, 36, true),
        (RELOAD, 6 + 2 * unit, 49, unit, 36, true),
        (HOME, 6 + 3 * unit, 49, unit, 36, !compact),
        (
            ADDRESS,
            g.left + inset,
            56,
            (g.right - g.left - inset - 41).max(12),
            23,
            true,
        ),
        (GO, g.right - 36, 51, 32, 32, true),
        (STAR, w - 82, 49, 36, 36, !compact),
        (MENU, w - 44, 49, 36, 36, true),
        (
            SEARCH,
            g.field + 53,
            g.field_y + 16,
            g.field_width - 118,
            28,
            home && h > g.field_y + 55,
        ),
        (
            FIND,
            (w - 342).max(15),
            TOOLBAR_HEIGHT + 17,
            (w - 128).clamp(80, 204),
            22,
            find,
        ),
    ] {
        unsafe {
            let child = GetDlgItem(hwnd, id);
            if !child.is_null() {
                MoveWindow(child, x, y, width.max(1), height, 1);
                ShowWindow(child, if show { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }
}

fn option_label(text: &str) -> String {
    text.chars()
        .take(160)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .replace('&', "&&")
}

impl NativeBrowserWindow {
    /// Display a page's single-choice control only in the foreground window.
    /// Command ids are one-based so cancel never selects the first entry.
    pub fn select_option<'a>(
        &self,
        options: impl Iterator<Item = (&'a str, bool)>,
        selected: Option<usize>,
    ) -> Option<usize> {
        unsafe {
            let mut point = POINT { x: 0, y: 0 };
            if GetForegroundWindow() != self.hwnd || GetCursorPos(&mut point) == 0 {
                return None;
            }
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            for (index, (label, disabled)) in options.take(1024).enumerate() {
                let mut flags = MF_STRING;
                if disabled {
                    flags |= MF_GRAYED;
                }
                if Some(index) == selected {
                    flags |= MF_CHECKED;
                }
                AppendMenuW(menu, flags, index + 1, wide(&option_label(label)).as_ptr());
            }
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                point.x,
                point.y,
                0,
                self.hwnd,
                null(),
            );
            DestroyMenu(menu);
            (cmd as usize).checked_sub(1)
        }
    }

    pub fn show_shell(&self, view: ShellView) {
        let (same, home_changed, star_changed) = read(|ui| {
            (
                ui.view == view,
                ui.view.home != view.home,
                ui.view.starred != view.starred,
            )
        });
        if same {
            return;
        }
        let title = view.titles.get(view.active).cloned().unwrap_or_default();
        update(|ui| {
            ui.view = view;
            ui.hover = None;
            ui.hint.clear();
        });
        unsafe {
            SetWindowTextW(self.hwnd, wide(&format!("{title} — OPBrowser")).as_ptr());
            if star_changed {
                InvalidateRect(GetDlgItem(self.hwnd, STAR), null(), 0);
            }
        }
        if home_changed {
            layout(self.hwnd);
        }
        redraw(self.hwnd);
    }

    pub fn repaint(&self) {
        redraw(self.hwnd);
        unsafe {
            UpdateWindow(self.hwnd);
        }
    }
    pub fn focus_address(&self) {
        focus(self.hwnd, ADDRESS);
    }
    pub fn focus_page(&self) {
        unsafe {
            SetFocus(self.hwnd);
        }
    }
    pub fn search_draft(&self) -> String {
        control_text(self.hwnd, SEARCH)
    }
    pub fn set_search_draft(&self, text: &str) {
        unsafe {
            SetWindowTextW(GetDlgItem(self.hwnd, SEARCH), wide(text).as_ptr());
        }
    }

    pub fn take_frame(&self) -> (DisplayList, i32) {
        cancel_find(self.hwnd);
        scroll::cancel(self.hwnd);
        if THUMB_DRAG_ACTIVE.swap(false, Ordering::SeqCst)
            | POINTER_PRESS_CAPTURE.swap(false, Ordering::SeqCst)
        {
            unsafe {
                ReleaseCapture();
            }
        }
        PENDING_UTF16_HIGH.store(0, Ordering::SeqCst);
        let list = DISPLAY_LIST
            .get()
            .and_then(|store| {
                store
                    .write()
                    .ok()
                    .map(|mut list| std::mem::take(&mut *list))
            })
            .unwrap_or_default();
        (list, SCROLL_Y.load(Ordering::SeqCst))
    }

    pub fn restore_frame(&self, list: DisplayList, scroll: i32) {
        SCROLL_Y.store(scroll, Ordering::SeqCst);
        self.present_reflow(list);
    }
}

/// A worker holds only the integer identity of the UI window. No heap data
/// or pointers travel through the posted wake-up message.
pub fn wake_browser(owner: usize) {
    unsafe {
        PostMessageW(owner as HWND, WAKE, 0, 0);
    }
}

fn menu(hwnd: HWND) -> Option<NavigationEvent> {
    let view = read(|ui| ui.view.clone());
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (command, label) in [
            (1, "Новая вкладка\tCtrl+T"),
            (2, "Открыть закрытую вкладку\tCtrl+Shift+T"),
            (3, "Закрыть вкладку\tCtrl+W"),
            (4, "Найти на странице\tCtrl+F"),
            (
                5,
                if view.starred {
                    "Удалить из закладок\tCtrl+D"
                } else {
                    "Добавить в закладки\tCtrl+D"
                },
            ),
            (6, "Новая страница\tAlt+Home"),
        ] {
            AppendMenuW(menu, MF_STRING, command, wide(label).as_ptr());
        }
        if view.titles.len() > 1 {
            let tabs = CreatePopupMenu();
            if !tabs.is_null() {
                for (i, title) in view.titles.iter().enumerate() {
                    let flags = if i == view.active {
                        MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    let label = format!("{}    {}", i + 1, option_label(title));
                    AppendMenuW(tabs, flags, 10 + i, wide(&label).as_ptr());
                }
                if AppendMenuW(menu, MF_POPUP, tabs as usize, wide("Все вкладки").as_ptr()) == 0
                {
                    DestroyMenu(tabs);
                }
            }
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_GRAYED, 0, wide("Закладки").as_ptr());
        if view.favorites.is_empty() {
            AppendMenuW(menu, MF_GRAYED, 0, wide("Список пуст").as_ptr());
        }
        for (i, (name, url)) in view.favorites.iter().enumerate() {
            let label = format!("{}    {}", name, url)
                .replace('&', "&&")
                .chars()
                .take(105)
                .collect::<String>();
            AppendMenuW(menu, MF_STRING, 100 + i, wide(&label).as_ptr());
        }
        let mut point = POINT {
            x: bounds(hwnd).0 - 10,
            y: TOOLBAR_HEIGHT - 2,
        };
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut point);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        Some(NavigationEvent::Shell(match cmd {
            1 => ShellAction::New,
            2 => ShellAction::Reopen,
            3 => ShellAction::Close(view.active),
            4 => {
                start_find(hwnd);
                return None;
            }
            5 => ShellAction::Bookmark,
            6 => ShellAction::Home,
            10..=25 => ShellAction::Select(cmd as usize - 10),
            n if n >= 100 => ShellAction::Open(view.favorites.get(n as usize - 100)?.1.clone()),
            _ => return None,
        }))
    }
}

fn key_action(
    vk: usize,
    ctrl: bool,
    shift: bool,
    alt: bool,
    index: usize,
    len: usize,
) -> Option<NavigationEvent> {
    use ShellAction::*;
    Some(NavigationEvent::Shell(match (ctrl, alt, vk) {
        (true, false, 84) if shift => Reopen,
        (true, false, 84) => New,
        (true, false, 87 | 115) => Close(index),
        (true, false, 9) => Cycle(shift),
        (true, false, 68) => Bookmark,
        (true, false, 49..=56) => Select(vk - 49),
        (true, false, 57) => Select(len.saturating_sub(1)),
        (true, false, 82) => return Some(NavigationEvent::Reload),
        (false, true, 37) => return Some(NavigationEvent::Back),
        (false, true, 39) => return Some(NavigationEvent::Forward),
        (false, true, 36) => Home,
        _ => return None,
    }))
}

// Some(None) means the shell consumed the message without a worker command.
pub(super) fn intercept(
    window: &NativeBrowserWindow,
    message: &MSG,
) -> Option<Option<NavigationEvent>> {
    let hwnd = window.hwnd;
    let key = message.wParam;
    let x = message.lParam as u16 as i16 as i32;
    let y = (message.lParam >> 16) as u16 as i16 as i32;
    let (home, index, count) = read(|ui| (ui.view.home, ui.view.active, ui.view.titles.len()));
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
    let address = unsafe { GetDlgItem(hwnd, ADDRESS) };
    let search = unsafe { GetDlgItem(hwnd, SEARCH) };
    let find = unsafe { GetDlgItem(hwnd, FIND) };
    let edit = [address, search, find].contains(&message.hwnd);
    match message.message {
        WAKE if message.hwnd == hwnd => return Some(Some(NavigationEvent::Poll)),
        NAVIGATION_COMMAND => match key as i32 {
            HOME => return Some(Some(NavigationEvent::Shell(ShellAction::Home))),
            STAR => return Some(Some(NavigationEvent::Shell(ShellAction::Bookmark))),
            MENU => return Some(menu(hwnd)),
            _ => {}
        },
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(event) = key_action(key, ctrl, shift, alt, index, count) {
                return Some(Some(event));
            }
            if (ctrl && (key == 76 || key == 75)) || key == 117 || alt && key == 68 {
                focus(hwnd, ADDRESS);
                return Some(None);
            }
            if ctrl && key == 70 {
                start_find(hwnd);
                return Some(None);
            }
            if ctrl && key == 65 && edit {
                unsafe {
                    SendMessageW(message.hwnd, EM_SETSEL, 0, -1);
                }
                return Some(None);
            }
            if key == 27 && read(|ui| ui.find.is_some()) {
                cancel_find(hwnd);
                window.focus_page();
                return Some(None);
            }
            if key == 27 && edit {
                window.focus_page();
                return Some(Some(NavigationEvent::Shell(ShellAction::RestoreAddress)));
            }
            if message.hwnd == find && key == 13 {
                find_next(hwnd, shift);
                return Some(None);
            }
            if message.hwnd == search && key == 13 {
                return Some(Some(NavigationEvent::Navigate(window.search_draft())));
            }
            if edit && key == 9 {
                if home && message.hwnd != search {
                    focus(hwnd, SEARCH);
                } else {
                    window.focus_page();
                }
                return Some(None);
            }
            if key == 114 && read(|ui| ui.find.is_some()) {
                find_next(hwnd, shift);
                return Some(None);
            }
        }
        WM_XBUTTONUP => {
            return Some(Some(if key >> 16 == 1 {
                NavigationEvent::Back
            } else {
                NavigationEvent::Forward
            }));
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_LBUTTONUP | WM_MOUSEMOVE
            if message.hwnd == hwnd =>
        {
            if THUMB_DRAG_ACTIVE.load(Ordering::SeqCst)
                || POINTER_PRESS_CAPTURE.load(Ordering::SeqCst) && message.message != WM_LBUTTONUP
            {
                return None;
            }
            let (w, h) = bounds(hwnd);
            let g = read(|ui| Geometry::new(w, h, ui.view.shortcuts.len()));
            if !home
                && count > 0
                && !POINTER_PRESS_CAPTURE.load(Ordering::SeqCst)
                && matches!(
                    message.message,
                    WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE
                )
                && scroll::interact(hwnd, message.message, x, y, w, h)
            {
                return Some(None);
            }
            let nav = y < TOOLBAR_HEIGHT || home;
            let middle = matches!(message.message, WM_MBUTTONDOWN | WM_MBUTTONUP);
            let released = matches!(message.message, WM_MBUTTONUP | WM_LBUTTONUP);
            if POINTER_PRESS_CAPTURE.load(Ordering::SeqCst) && released {
                if !ctrl || nav || window.link_at_client_point(x, y).is_none() {
                    return None;
                }
                POINTER_PRESS_CAPTURE.store(false, Ordering::SeqCst);
                unsafe {
                    ReleaseCapture();
                }
            }
            if message.message == WM_MOUSEMOVE {
                let action = read(|ui| g.action(&ui.view, x, y, false));
                let hint = if !nav {
                    window.link_at_client_point(x, y).unwrap_or_default()
                } else if (TAB_HEIGHT..TOOLBAR_HEIGHT).contains(&y)
                    && (g.left..g.left + 35).contains(&x)
                {
                    read(|ui| {
                        match ui.view.protocol.as_deref() {
                            Some("h3") => "HTTP/3 · QUIC",
                            Some("h2") => "HTTP/2",
                            Some("http/1.x") => "HTTP/1.x",
                            _ => "",
                        }
                        .into()
                    })
                } else {
                    String::new()
                };
                if read(|ui| ui.hover != action || ui.hint != hint) {
                    update(|ui| {
                        ui.hover = action;
                        ui.hint = hint;
                    });
                    redraw(hwnd);
                }
                if nav {
                    if read(|ui| ui.hover.is_some()) {
                        unsafe {
                            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        }
                    }
                    return Some(None);
                }
            }
            if read(|ui| ui.find.is_some())
                && x >= (w - 356).max(5)
                && (TOOLBAR_HEIGHT + 6..TOOLBAR_HEIGHT + 50).contains(&y)
            {
                if released {
                    if x > w - 40 {
                        cancel_find(hwnd);
                        window.focus_page();
                    } else if x > w - 101 {
                        find_next(hwnd, x <= w - 70);
                    }
                }
                return Some(None);
            }
            if nav {
                let action = read(|ui| g.action(&ui.view, x, y, middle));
                if !released {
                    return Some(None);
                }
                if home
                    && (g.field_y..g.field_y + 58).contains(&y)
                    && (g.field..g.field + g.field_width).contains(&x)
                {
                    if x >= g.field + g.field_width - 53 {
                        return Some(Some(NavigationEvent::Navigate(window.search_draft())));
                    }
                    focus(hwnd, SEARCH);
                    return Some(None);
                }
                if (TAB_HEIGHT..TOOLBAR_HEIGHT).contains(&y) && (g.left..g.right).contains(&x) {
                    focus(hwnd, ADDRESS);
                }
                return Some(action.map(NavigationEvent::Shell));
            }
            if released
                && (middle || ctrl)
                && let Some(href) = window.link_at_client_point(x, y)
            {
                return Some(Some(NavigationEvent::Shell(ShellAction::BackgroundLink {
                    href,
                    x,
                    y: y - TOOLBAR_HEIGHT + SCROLL_Y.load(Ordering::SeqCst),
                })));
            }
        }
        WM_MOUSELEAVE
            if message.hwnd == hwnd && read(|ui| ui.hover.is_some() || !ui.hint.is_empty()) =>
        {
            update(|ui| {
                ui.hover = None;
                ui.hint.clear();
            });
            redraw(hwnd);
        }
        _ => {}
    }
    None
}

pub(super) fn toolbar_cursor(hwnd: HWND, x: i32, y: i32) -> bool {
    let (w, h) = bounds(hwnd);
    read(|ui| {
        let g = Geometry::new(w, h, ui.view.shortcuts.len());
        g.action(&ui.view, x, y, false).is_some()
            || ui.view.home
                && (g.field_y..g.field_y + 60).contains(&y)
                && (g.field + g.field_width - 53..g.field + g.field_width).contains(&x)
    })
}

pub(super) fn paint(hwnd: HWND, dc: *mut c_void, client: &RECT) -> bool {
    let (w, h) = (client.right, client.bottom);
    let home = read(|ui| ui.view.home);
    let height = if home { h } else { TOOLBAR_HEIGHT.min(h) };
    if let Some(surface) = raster::Surface::new(dc, w, height) {
        read(|ui| {
            draw::shell(
                surface.dc,
                Geometry::new(w, h, ui.view.shortcuts.len()),
                ui,
                hwnd,
            )
        });
        unsafe {
            BitBlt(dc, 0, 0, w, height, surface.dc, 0, 0, SRCCOPY);
        }
    }
    home
}

pub(super) use draw::button;
