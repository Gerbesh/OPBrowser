//! Native end-to-end startup checks. Use only in explicit diagnostic modes.
use super::*;

pub const FIRST: &str = "data:text/html,%3Ctitle%3EFirst%3C/title%3E%3Cp%3EFirst%3C/p%3E";
const SECOND: &str = "data:text/html,%3Ctitle%3ESecond%3C/title%3E%3Cp%3ESecond%3C/p%3E";

pub struct Smoke {
    navigation: bool,
    link: bool,
    image: bool,
    resize: bool,
    shell: bool,
    pub failed: bool,
    phase: usize,
    wide: usize,
    clicked: bool,
    _watch: mpsc::Sender<()>,
}
impl Smoke {
    pub fn new(navigation: bool, link: bool, image: bool, resize: bool, shell: bool) -> Self {
        let (done, watch) = mpsc::channel::<()>();
        if navigation || link || image || resize || shell {
            std::thread::spawn(move || {
                if watch.recv_timeout(std::time::Duration::from_secs(15))
                    == Err(mpsc::RecvTimeoutError::Timeout)
                {
                    eprintln!("Native navigation check timed out");
                    std::process::exit(4);
                }
            });
        }
        Self {
            navigation,
            link,
            image,
            resize,
            shell,
            failed: false,
            phase: 0,
            wide: 0,
            clicked: false,
            _watch: done,
        }
    }
    pub fn legacy(&self) -> bool {
        self.navigation || self.link || self.image || self.resize
    }
    pub fn enabled(&self) -> bool {
        self.legacy() || self.shell
    }

    pub fn progress(
        &mut self,
        window: &NativeBrowserWindow,
        text_count: usize,
        size: (i32, i32),
        back: bool,
        title: &str,
    ) -> Option<NavigationEvent> {
        if size != window.viewport_size() {
            return None;
        }
        if self.shell {
            match self.phase {
                0 if title == "First" => {
                    assert!(back);
                    assert_eq!(window.address(), "data:text/html");
                    self.phase = 1;
                    window.set_address("unfinished draft");
                    return Some(NavigationEvent::Shell(ShellAction::New));
                }
                1 if title == "Second" => {
                    self.phase = 2;
                    return Some(NavigationEvent::Back);
                }
                2 if title == address::NEW_TAB => {
                    self.phase = 3;
                    return Some(NavigationEvent::Forward);
                }
                3 if title == "Second" => {
                    self.phase = 4;
                    return Some(NavigationEvent::Shell(ShellAction::Close(1)));
                }
                _ => return None,
            }
        }
        if !window.painted_once()
            || ((self.image || (self.resize && self.phase < 2))
                && window.painted_image_count() == 0)
        {
            self.failed = true;
            window.close();
        } else if self.resize && self.phase == 0 {
            self.wide = text_count;
            self.phase = 1;
            window.resize_viewport(640, 500);
            window.resize_viewport(480, 500);
            window.resize_viewport(800, 500);
            return Some(NavigationEvent::Resize);
        } else if (self.link || (self.resize && self.phase == 1 && size.0 == 320)) && !self.clicked
        {
            if (self.resize && text_count <= self.wide) || !window.click_first_link() {
                self.failed = true;
                window.close();
            } else {
                self.clicked = true;
                self.phase = 2;
            }
        } else if self.navigation || self.image || should_close_link_smoke(self.clicked, back, 0) {
            window.close();
        }
        None
    }

    pub fn after_step(&mut self, window: &NativeBrowserWindow) {
        match (self.shell, self.phase) {
            (true, 1) => {
                assert_eq!(window.address(), "");
                window.submit_address(SECOND);
            }
            (true, 4) => {
                assert_eq!(window.address(), "unfinished draft");
                println!("Tab switch, independent Back/Forward, close and draft check passed");
                window.close();
            }
            (false, 1) if self.resize && window.viewport_size().0 == 800 => {
                window.resize_viewport(480, 500);
                window.resize_viewport(320, 500);
            }
            _ => {}
        }
    }
}
