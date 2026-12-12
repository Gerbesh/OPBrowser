use op_engine::Engine;
use op_paint::{DisplayList, PaintCommand};
use std::time::{Duration, Instant};

fn shows(list: &DisplayList, label: &str) -> bool {
    list.commands
        .iter()
        .any(|cmd| matches!(cmd,PaintCommand::Text {text,..} if text==label))
}

#[test]
fn canceled_frame_stays_silent_and_synthetic_event_repaints_on_next_tick() {
    let mut engine = Engine::new();
    let page = engine.set_html_page(
        r#"<p id="out">pending</p><script>
        var label=document.getElementById('out');
        var canceled=requestAnimationFrame(function(){label.textContent='wrong';});
        cancelAnimationFrame(canceled);
        var target=new EventTarget();
        target.addEventListener('click',function(e) {
            if (e instanceof MouseEvent && !e.isTrusted && e.clientX===7) {
                var entries=['cold','ready','old'];
                entries.splice(entries.indexOf('old'),1);
                label.textContent=entries.slice(-1)[0];
            }
        });
        requestAnimationFrame(function(stamp) {
            if(stamp>=0 && stamp<=performance.now()) {
                target.dispatchEvent(new MouseEvent('click',{clientX:7}));
            }
        });
    </script>"#,
        640,
        320,
    );
    assert!(shows(&page, "pending"));
    assert_eq!(engine.active_script_report().unwrap().failed, 0);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(page) = engine.tick_timers(640, 320) {
            assert!(
                shows(&page.display_list, "ready"),
                "{:?}",
                engine.active_script_diagnostics()
            );
            break;
        }
        assert!(Instant::now() < deadline, "no frame repaint");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(engine.next_timer_wait().is_none());
}
