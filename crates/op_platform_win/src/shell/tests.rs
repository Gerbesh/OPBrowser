use super::*;
use windows_sys::Win32::Graphics::Gdi::{GdiFlush, GetDC, ReleaseDC};

#[test]
fn option_labels_cannot_insert_menu_shortcuts_or_accelerators() {
    assert_eq!(option_label("a&b\tF5\n\0"), "a&&b F5  ");
    assert_eq!(option_label(&"⚙".repeat(900)).chars().count(), 160);
}

#[test]
fn shell_shortcuts_take_priority_over_page_input_and_preserve_numbering() {
    let key = |vk, shift| key_action(vk, true, shift, false, 2, 7);
    assert_eq!(
        key(84, false),
        Some(NavigationEvent::Shell(ShellAction::New))
    );
    assert_eq!(
        key(84, true),
        Some(NavigationEvent::Shell(ShellAction::Reopen))
    );
    assert_eq!(
        key(87, false),
        Some(NavigationEvent::Shell(ShellAction::Close(2)))
    );
    assert_eq!(
        key(57, false),
        Some(NavigationEvent::Shell(ShellAction::Select(6)))
    );
    assert_eq!(
        key(9, true),
        Some(NavigationEvent::Shell(ShellAction::Cycle(true)))
    );
    assert_eq!(
        key_action(37, false, false, true, 0, 1),
        Some(NavigationEvent::Back)
    );
    assert_eq!(key_action(84, false, false, false, 0, 1), None);
}

#[test]
fn narrow_strips_keep_active_tab_close_and_new_actions_visible() {
    let view = ShellView {
        titles: vec![String::from("Title"); 16],
        active: 15,
        ..Default::default()
    };
    for w in [300, 480, 940, 1272, 2160] {
        let g = Geometry::new(w, 660, 6);
        let (first, count, width) = g.tabs(&view);
        assert_eq!(first + count, 16);
        let right = 9 + count as i32 * width;
        assert!(right + 24 < w);
        assert_eq!(
            g.action(&view, right - 16, 23, false),
            Some(ShellAction::Close(15))
        );
        assert_eq!(
            g.action(&view, right - width + 15, 23, false),
            Some(ShellAction::Select(15))
        );
        assert_eq!(
            g.action(&view, right - width + 15, 23, true),
            Some(ShellAction::Close(15))
        );
        assert_eq!(
            g.action(&view, right + 16, 23, false),
            Some(ShellAction::New)
        );
    }
}

#[test]
fn native_start_page_controls_and_shell_pixels() {
    let _guard = crate::tests::WINDOW_TEST_LOCK.lock().unwrap();
    let window = NativeBrowserWindow::create("OPBrowser", DisplayList::default()).unwrap();
    let shortcuts = ["Википедия", "Хабр", "Пикабу", "MDN", "YouTube", "GitHub"]
        .into_iter()
        .map(|name| (name.to_string(), format!("https://example.test/{name}")))
        .collect();
    let view = ShellView {
        home: true,
        active: 0,
        loading: vec![false],
        titles: vec!["Новая вкладка".into()],
        shortcuts,
        ..Default::default()
    };
    window.show_shell(view.clone());
    window.focus_address();
    window.set_search_draft("проверка + 1");
    assert_eq!(window.search_draft(), "проверка + 1");
    window.set_search_draft("");
    window.repaint();
    let hwnd = window.hwnd;
    let (w, h) = bounds(hwnd);
    let g = Geometry::new(w, h, 6);
    let tile = g.tile(1);
    assert_eq!(
        g.action(&view, tile.left + 10, tile.top + 30, false),
        Some(ShellAction::Open(view.shortcuts[1].1.clone()))
    );
    assert!(unsafe { IsWindowVisible(GetDlgItem(hwnd, SEARCH)) } != 0);
    // Optional manual QA artifact of this test's own synthetic browser client.
    if let Some(prefix) = std::env::var_os("OPBROWSER_TEST_SHELL_DIB") {
        let dc = unsafe { GetDC(hwnd) };
        let surface = raster::Surface::new(dc, w, h).unwrap();
        unsafe {
            BitBlt(surface.dc, 0, 0, w, h, dc, 0, 0, SRCCOPY);
            GdiFlush();
            ReleaseDC(hwnd, dc);
        }
        let file = format!("{}-{w}x{h}.bgra", prefix.to_string_lossy());
        std::fs::write(file, surface.pixels()).unwrap();
    }
    window.show_shell(ShellView {
        home: false,
        ..view
    });
    assert_eq!(unsafe { IsWindowVisible(GetDlgItem(hwnd, SEARCH)) }, 0);
}
