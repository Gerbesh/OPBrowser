//! Tab lifetime, focus and presentation belong to the UI thread. A frame moves
//! between the selected window and the hidden tab without copying its pixels.
use super::*;
use bookmarks::Bookmarks;
use op_paint::DisplayList;
use op_platform_win::ShellView;
use std::collections::VecDeque;

const MAX_TABS: usize = 16;
const MAX_PENDING: usize = 512;
const SHORTCUTS: [(&str, &str); 6] = [
    ("Википедия", "https://ru.wikipedia.org/"),
    ("Хабр", "https://habr.com/ru/articles/"),
    ("Пикабу", "https://pikabu.ru/"),
    (
        "MDN",
        "https://developer.mozilla.org/en-US/docs/Web/JavaScript",
    ),
    ("YouTube", "https://www.youtube.com/"),
    ("GitHub", "https://github.com/"),
];

fn sites(saved: &[String]) -> Vec<(String, String)> {
    let mut list: Vec<_> = saved
        .iter()
        .take(6)
        .map(|url| (address::title(url), url.clone()))
        .collect();
    for (name, url) in SHORTCUTS {
        if list.len() < 6 && !list.iter().any(|(_, link)| link == url) {
            list.push((name.into(), url.into()));
        }
    }
    list
}

pub fn home_view() -> ShellView {
    ShellView {
        home: true,
        titles: vec![address::NEW_TAB.into()],
        shortcuts: sites(&[]),
        ..Default::default()
    }
}

struct Tab {
    id: u64,
    commands: mpsc::Sender<LoadCommand>,
    pending: VecDeque<NavigationEvent>,
    busy: bool,
    loading: bool,
    history: (bool, bool, bool),
    url: String,
    draft: String,
    search: String,
    submitted: Option<String>,
    title: String,
    protocol: Option<String>,
    error: Option<String>,
    viewport: (i32, i32),
    frame: DisplayList,
    scroll: i32,
}

impl Tab {
    fn new(replies: Replies, viewport: (i32, i32), seed_home: bool) -> std::io::Result<Self> {
        Ok(Self {
            id: replies.id,
            commands: page_worker(replies, viewport, seed_home)?,
            pending: VecDeque::new(),
            busy: false,
            loading: false,
            history: (false, false, false),
            url: address::HOME.into(),
            draft: String::new(),
            search: String::new(),
            submitted: None,
            title: address::NEW_TAB.into(),
            protocol: None,
            error: None,
            viewport,
            frame: DisplayList::default(),
            scroll: 0,
        })
    }

    fn send(&mut self, event: NavigationEvent, (width, height): (i32, i32)) {
        if self.busy {
            // Page input captured against the previous document must not be
            // replayed into a newly loaded document.
            if self.loading
                && !matches!(
                    event,
                    NavigationEvent::Resize
                        | NavigationEvent::Navigate(_)
                        | NavigationEvent::Back
                        | NavigationEvent::Forward
                        | NavigationEvent::Reload
                )
            {
                return;
            }
            if self.pending.len() < MAX_PENDING {
                queue_thumb_event(&mut self.pending, event);
            }
            return;
        }
        let loading = matches!(
            event,
            NavigationEvent::Navigate(_)
                | NavigationEvent::FollowLinkAt { .. }
                | NavigationEvent::Back
                | NavigationEvent::Forward
                | NavigationEvent::Reload
        );
        if self
            .commands
            .send(LoadCommand {
                event,
                width,
                height,
            })
            .is_ok()
        {
            self.busy = true;
            self.loading = loading;
            if loading {
                self.error = None;
            }
        } else {
            self.error = Some("Не удалось продолжить работу вкладки".into());
        }
    }
}

pub struct Browser<'a> {
    window: &'a NativeBrowserWindow,
    tabs: Vec<Tab>,
    selected: usize,
    next_id: u64,
    tx: mpsc::Sender<(u64, LoadResult)>,
    rx: mpsc::Receiver<(u64, LoadResult)>,
    closed: VecDeque<String>,
    bookmarks: Bookmarks,
    pub smoke: smoke::Smoke,
}

impl<'a> Browser<'a> {
    pub fn new(window: &'a NativeBrowserWindow, smoke: smoke::Smoke) -> Self {
        let (tx, rx) = mpsc::channel();
        let bookmarks = if smoke.enabled() {
            Bookmarks::default()
        } else {
            Bookmarks::load()
        };
        let mut browser = Self {
            window,
            tabs: Vec::new(),
            selected: 0,
            next_id: 1,
            tx,
            rx,
            closed: VecDeque::new(),
            bookmarks,
            smoke,
        };
        browser
            .create(true)
            .expect("start initial OPBrowser worker");
        browser
    }

    fn create(&mut self, activate: bool) -> Option<usize> {
        if self.tabs.len() >= MAX_TABS {
            self.error("Открыто 16 вкладок. Закройте одну из них");
            return None;
        }
        let replies = Replies {
            owner: self.window.clipboard_owner(),
            id: self.next_id,
            output: self.tx.clone(),
        };
        self.next_id += 1;
        let Ok(tab) = Tab::new(replies, self.window.viewport_size(), !self.smoke.legacy()) else {
            if !self.tabs.is_empty() {
                self.error("Недостаточно ресурсов для новой вкладки");
            }
            return None;
        };
        let index = self.tabs.len();
        if activate && index > 0 {
            self.stash();
        }
        self.tabs.push(tab);
        if activate {
            self.selected = index;
            self.restore();
        }
        Some(index)
    }

    fn stash(&mut self) {
        let t = &mut self.tabs[self.selected];
        t.draft = self.window.address();
        t.search = self.window.search_draft();
        (t.frame, t.scroll) = self.window.take_frame();
        if t.url != address::HOME {
            t.send(NavigationEvent::PointerCancel, self.window.viewport_size());
        }
    }

    fn restore(&mut self) {
        let t = &mut self.tabs[self.selected];
        let home = t.url == address::HOME;
        self.window.set_address(&t.draft);
        self.window.set_search_draft(&t.search);
        let frame = std::mem::take(&mut t.frame);
        let scroll = t.scroll;
        if t.viewport != self.window.viewport_size() && !home {
            t.send(NavigationEvent::Resize, self.window.viewport_size());
        }
        self.sync();
        self.window.restore_frame(frame, scroll);
        if home {
            self.window.focus_address();
        } else {
            self.window.focus_page();
        }
    }

    fn switch(&mut self, index: usize) {
        if index >= self.tabs.len() || self.selected == index {
            return;
        }
        self.stash();
        self.selected = index;
        self.restore();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.window.close();
            return;
        }
        let active = index == self.selected;
        if active {
            let _ = self.window.take_frame();
        }
        let tab = self.tabs.remove(index);
        // Never keep a body or data document in the closed-tab stack.
        if !matches!(tab.url.as_str(), address::HOME | address::BLANK)
            && !tab.url.to_ascii_lowercase().starts_with("data:")
        {
            if self.closed.len() == 10 {
                self.closed.pop_front();
            }
            self.closed.push_back(tab.url);
        }
        if self.selected > index || self.selected == self.tabs.len() {
            self.selected -= 1;
        }
        if active {
            self.restore();
        } else {
            self.sync();
        }
    }

    fn error(&mut self, message: &str) {
        self.tabs[self.selected].error = Some(message.to_owned());
        self.sync();
    }

    fn sync(&self) {
        let t = &self.tabs[self.selected];
        let (back, forward, reload) = t.history;
        self.window.show_shell(ShellView {
            active: self.selected,
            titles: self.tabs.iter().map(|t| t.title.clone()).collect(),
            loading: self.tabs.iter().map(|t| t.loading).collect(),
            home: t.url == address::HOME,
            favorites: self
                .bookmarks
                .urls
                .iter()
                .map(|url| (address::title(url), url.clone()))
                .collect(),
            shortcuts: sites(&self.bookmarks.urls),
            starred: self.bookmarks.urls.contains(&t.url),
            error: t.error.clone(),
            protocol: t.protocol.clone(),
            address: address::display(&t.url).into(),
        });
        self.window
            .set_navigation_state(back, forward, reload, t.loading);
    }

    pub fn open_source(&mut self, url: String) {
        let t = &mut self.tabs[self.selected];
        t.draft = address::display(&url).into();
        self.window.set_address(&t.draft);
        self.window.focus_page();
        t.submitted = Some(t.draft.clone());
        t.send(NavigationEvent::Navigate(url), self.window.viewport_size());
        self.sync();
    }

    fn command(&mut self, action: ShellAction) {
        use ShellAction::*;
        match action {
            New => {
                self.create(true);
            }
            Select(index) => self.switch(index),
            Cycle(prev) => {
                let n = self.tabs.len();
                self.switch((self.selected + if prev { n - 1 } else { 1 }) % n);
            }
            Close(index) => self.close_tab(index),
            Reopen => {
                if let Some(url) = self.closed.back().cloned()
                    && self.create(true).is_some()
                {
                    self.closed.pop_back();
                    self.open_source(url);
                }
            }
            Bookmark => {
                let t = &mut self.tabs[self.selected];
                t.error = self.bookmarks.toggle(&t.url).err().map(String::from);
                self.sync();
                self.window.focus_page();
            }
            Home => {
                if self.tabs[self.selected].url != address::HOME {
                    self.open_source(address::HOME.to_owned());
                } else {
                    self.window.focus_address();
                }
            }
            RestoreAddress => {
                let t = &mut self.tabs[self.selected];
                t.error = None;
                self.window.set_address(address::display(&t.url));
                self.window.set_search_draft("");
                self.sync();
            }
            Open(url) => self.open_source(url),
            BackgroundLink { .. } | ChooseOption(_) => self.tabs[self.selected]
                .send(NavigationEvent::Shell(action), self.window.viewport_size()),
        }
    }

    pub fn event(&mut self, event: NavigationEvent) {
        match event {
            NavigationEvent::Poll => {
                // Drain replies even after a nested menu loop consumed wake-ups.
                // Keep a bound so an animated page cannot starve native input.
                for _ in 0..32 {
                    let Ok((id, result)) = self.rx.try_recv() else {
                        return;
                    };
                    self.reply(id, result);
                }
                op_platform_win::wake_browser(self.window.clipboard_owner());
            }
            NavigationEvent::Shell(action) => self.command(action),
            NavigationEvent::Navigate(raw) => match address::submit(&raw) {
                Ok(url) => self.open_source(url),
                Err(message) => self.error(message),
            },
            event => {
                let t = &mut self.tabs[self.selected];
                let size = self.window.viewport_size();
                if t.url == address::HOME
                    && !matches!(
                        event,
                        NavigationEvent::Back
                            | NavigationEvent::Forward
                            | NavigationEvent::Reload
                            | NavigationEvent::Resize
                    )
                {
                    return;
                }
                if event == NavigationEvent::Resize && size == t.viewport {
                    return;
                }
                if matches!(
                    event,
                    NavigationEvent::Back | NavigationEvent::Forward | NavigationEvent::Reload
                ) {
                    self.window.focus_page();
                    t.submitted = Some(self.window.address());
                }
                let loading = t.loading;
                t.send(event, size);
                if loading != t.loading {
                    self.sync();
                }
            }
        }
    }

    fn reply(&mut self, id: u64, result: LoadResult) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let active = index == self.selected;
        let window = self.window;
        let t = &mut self.tabs[index];
        let was_loading = t.loading;
        if !result.timer {
            t.busy = false;
            t.loading = false;
        }
        t.history = (result.back, result.forward, result.reload);
        let mut changed = was_loading != t.loading;
        let mut painted = false;
        let mut text_count = 0;
        match result.page {
            Ok(Some(page)) => {
                let navigated = !result.reflow || t.url != page.address;
                if navigated {
                    changed = true;
                    t.url = page.address;
                    t.scroll = 0;
                    t.error = None;
                    let current = if active {
                        window.address()
                    } else {
                        t.draft.clone()
                    };
                    let keep = t.submitted.take().is_some_and(|s| s != current);
                    t.draft = if keep {
                        current
                    } else {
                        address::display(&t.url).into()
                    };
                    t.search.clear();
                    t.protocol = result.protocol;
                    if active {
                        window.set_search_draft("");
                        if !keep {
                            window.set_address(&t.draft);
                        }
                    }
                    t.pending.retain(|e| {
                        matches!(
                            e,
                            NavigationEvent::Resize
                                | NavigationEvent::Navigate(_)
                                | NavigationEvent::Back
                                | NavigationEvent::Forward
                                | NavigationEvent::Reload
                        )
                    });
                }
                let title = if t.url == address::HOME {
                    address::NEW_TAB.into()
                } else {
                    result
                        .title
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| address::title(&t.url))
                };
                if title != t.title {
                    t.title = title;
                    changed = true;
                }
                t.viewport = result.viewport;
                if active {
                    if self.smoke.enabled() {
                        text_count = page
                            .display_list
                            .commands
                            .iter()
                            .filter(|c| matches!(c, op_paint::PaintCommand::Text { .. }))
                            .count();
                    }
                    if navigated {
                        window.present(&t.draft, page.display_list);
                    } else {
                        window.present_reflow(page.display_list);
                    }
                    if let Some((top, bottom)) = result.focus_scroll_bounds {
                        window.reveal_document_bounds(top, bottom);
                    }
                    painted = true;
                } else {
                    t.frame = page.display_list;
                }
            }
            Ok(None) => {}
            Err(error) => {
                t.error = Some(format!("Не удалось открыть страницу · {error}"));
                // A failed navigation leaves the previous document visible.
                // Keep its origin in the bar unless the user has started a new edit.
                if let Some(sent) = t.submitted.take()
                    && t.url != address::HOME
                {
                    if active && window.address() == sent {
                        window.set_address(address::display(&t.url));
                    }
                    if t.draft == sent {
                        t.draft = address::display(&t.url).into();
                    }
                }
                changed = true;
                if self.smoke.enabled() {
                    eprintln!("Smoke load failed: {error}");
                    self.smoke.failed = true;
                    window.close();
                    return;
                }
            }
        }
        if active && let Some(delta) = result.fallback_scroll {
            window.scroll_document_by(delta);
        }
        if active
            && !t.busy
            && !t.pending.iter().any(|e| {
                matches!(
                    e,
                    NavigationEvent::Navigate(_)
                        | NavigationEvent::Back
                        | NavigationEvent::Forward
                        | NavigationEvent::Reload
                        | NavigationEvent::Click { .. }
                        | NavigationEvent::FollowLinkAt { .. }
                )
            })
            && let Some(select) = result.select
            && let Some(index) = window.select_option(
                select
                    .options
                    .iter()
                    .map(|o| (o.label.as_str(), o.disabled)),
                select.selected,
            )
        {
            t.send(
                NavigationEvent::Shell(ShellAction::ChooseOption(index)),
                window.viewport_size(),
            );
        }
        if !t.busy {
            let size = window.viewport_size();
            if active && t.viewport != size && result.viewport != size {
                t.send(NavigationEvent::Resize, size);
            } else if let Some(next) = t.pending.pop_front() {
                t.send(next, size);
                changed |= t.loading;
            }
        }
        if let Some(url) = result.open
            && let Some(index) = self.create(false)
        {
            self.tabs[index].send(NavigationEvent::Navigate(url), window.viewport_size());
            changed = true;
        }
        if changed {
            self.sync();
        }
        // Switching away from the home surface changes the paint path.
        if changed && active && painted {
            window.repaint();
        }
        if active && painted && self.smoke.enabled() {
            let back = self.tabs[index].history.0;
            let action = self.smoke.progress(
                window,
                text_count,
                result.viewport,
                back,
                &self.tabs[index].title,
            );
            if let Some(event) = action {
                self.event(event);
                self.smoke.after_step(window);
            }
        }
    }

    pub fn start_shell_test(&mut self) {
        // Exercise two real engines, tab-local drafts and history without network I/O.
        self.open_source(smoke::FIRST.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_favorites_displace_fixed_tiles() {
        let url = "https://pikabu.ru/".to_owned();
        let list = sites(std::slice::from_ref(&url));
        assert_eq!(list.len(), 6);
        assert_eq!(list[0].1, url);
        assert_eq!(list.iter().filter(|(_, u)| u == &url).count(), 1);
    }
}
