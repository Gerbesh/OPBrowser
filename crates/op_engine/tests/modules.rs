use op_engine::Engine;
use op_paint::{DisplayList, PaintCommand};
use std::path::{Path, PathBuf};

fn text(list: &DisplayList) -> String {
    list.commands
        .iter()
        .filter_map(|command| match command {
            PaintCommand::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str, html: &str, files: &[(&str, &str)]) -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "opbrowser-modules-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("index.html"), html).unwrap();
        for (path, code) in files {
            std::fs::write(root.join(path), code).unwrap();
        }
        Self(root)
    }
    fn run(&self, engine: &mut Engine) -> String {
        text(
            &engine
                .navigate(self.0.join("index.html").to_str().unwrap(), 840, 480)
                .unwrap()
                .display_list,
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn shared_imports_update_the_late_dom_once_and_reset_on_navigation() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/js/modules/index.html");
    let mut engine = Engine::new();
    for _ in 0..2 {
        let page = engine.navigate(source.to_str().unwrap(), 840, 480).unwrap();
        let report = engine.active_script_report().unwrap();
        assert_eq!(
            (report.executed, report.failed, report.skipped),
            (3, 0, 0),
            "{:?}",
            engine.active_script_diagnostics()
        );
        let shown = text(&page.display_list);
        for expected in [
            "1. Heron on the breakwater",
            "2. Sandpipers at the inlet",
            "2 observations saved in this page",
        ] {
            assert!(shown.contains(expected), "{shown}");
        }
    }
}

#[test]
fn modules_interleave_with_defer_before_dom_content_loaded() {
    let fixture = Fixture::new(
        "order",
        r#"
        <script>var trace='';</script>
        <script defer src="before.js"></script>
        <script type="Module" src="entry.js"></script>
        <script type="module" src="./entry.js"></script>
        <script type="module">
            if (document.readyState!=='interactive' || typeof privateVar!=='undefined') throw 'scope';
            trace+='I';
            document.addEventListener('DOMContentLoaded',function(){document.getElementById('out').textContent=trace+'D'});
        </script>
        <script defer src="after.js"></script>
        <script nomodule>trace+='X';</script>
        <script>trace+='C';</script><div id="out">pending</div>
    "#,
        &[
            ("before.js", "trace+='B';"),
            (
                "entry.js",
                "import label from './dep.js'; var privateVar=1; trace+=label;",
            ),
            ("dep.js", "trace+='S'; export default 'E';"),
            ("after.js", "trace+='A';"),
        ],
    );
    let mut engine = Engine::new();
    let shown = fixture.run(&mut engine);
    let r = engine.active_script_report().unwrap();
    assert_eq!(
        (r.executed, r.failed, r.skipped),
        (7, 0, 1),
        "{:?}",
        engine.active_script_diagnostics()
    );
    assert!(shown.contains("CBSEIAD"), "{shown}");
}

#[test]
fn bad_graphs_have_no_partial_effects_and_failed_evaluation_is_cached() {
    let fixture = Fixture::new(
        "failure",
        r#"
        <p id="out">pending</p><script>var trace='';</script>
        <script type="module">import './side.js'; import {bad} from './other.js';</script>
        <script type="module" src="cycle.js"></script>
        <script type="module">trace+='N'; import();</script>
        <script type="module">trace+='N'; import 'bare';</script>
        <script type="module" src="throws.js"></script>
        <script type="module" src="throws.js"></script>
        <script type="module">document.getElementById('out').textContent=trace+'OK';</script>
    "#,
        &[
            ("side.js", "trace+='N';"),
            ("other.js", "export const x=0;"),
            ("cycle.js", "import './cycle.js'; trace+='N';"),
            ("throws.js", "trace+='T'; throw 'failed';"),
        ],
    );
    let mut engine = Engine::new();
    let shown = fixture.run(&mut engine);
    let r = engine.active_script_report().unwrap();
    assert_eq!(
        (r.executed, r.failed, r.skipped),
        (2, 6, 0),
        "{:?}",
        engine.active_script_diagnostics()
    );
    assert_eq!(shown.trim(), "TOK");
}

#[test]
fn graph_requests_use_the_same_budget_as_classic_scripts() {
    let mut html = String::from("<p id='out'>unchanged</p>");
    for _ in 0..7 {
        html.push_str("<script src='classic.js'></script>");
    }
    html.push_str("<script type='module' src='entry.js'></script>");
    let fixture = Fixture::new(
        "limit",
        &html,
        &[
            ("classic.js", "var classic=1;"),
            (
                "entry.js",
                "import './extra.js'; document.getElementById('out').textContent='unexpected'",
            ),
            ("extra.js", "export const bonus=1;"),
        ],
    );
    let mut engine = Engine::new();
    assert_eq!(fixture.run(&mut engine).trim(), "unchanged");
    assert!(
        engine
            .active_script_diagnostics()
            .unwrap()
            .iter()
            .any(|d| d == "module:budget_or_deadline")
    );
}

#[test]
fn unsupported_entry_modes_and_inert_templates_never_fall_back_to_classic_execution() {
    let mut engine = Engine::new();
    let page=engine.set_html_page(r#"<p id="out">unchanged</p>
        <script async type="module">document.getElementById("out").textContent='async';</script>
        <script type="module" src="x.js" integrity="invalid"></script>
        <template><script type="module">document.getElementById("out").textContent='inert';</script></template>
        <script type="module">var local=1; accidental=1;</script>
        <script type="module">if (typeof accidental==='undefined' && typeof local==='undefined')
            document.getElementById('out').textContent='isolated';</script>"#,600,300);
    let r = engine.active_script_report().unwrap();
    assert_eq!(
        (r.executed, r.failed, r.skipped),
        (1, 1, 3),
        "{:?}",
        engine.active_script_diagnostics()
    );
    assert_eq!(text(&page).trim(), "isolated");
}

#[test]
fn dynamic_import_resolves_live_namespaces_and_rejects_bare_requests() {
    let fixture = Fixture::new(
        "dynamic",
        r#"<p id="out">pending</p><script>var trace='';</script>
        <script type="module">
        import * as data from './lib.js';
        import {current} from './bridge.js';
        trace+=data.n;
        import('./lib.js').then(ns=>{ns.bump();trace+=ns===data;trace+=current;});
        import('./new.js').then(ns=>{trace+=ns.label});
        import('bare').catch(e=>{trace+=e.name});
        trace+='S';
        </script>
        <script type="module">document.getElementById('out').textContent=trace</script>"#,
        &[
            ("lib.js", "export let n=1;export function bump(){n++}"),
            ("bridge.js", "export {n as current} from './lib.js'"),
            ("new.js", "export const label='D';"),
        ],
    );
    let mut engine = Engine::new();
    let shown = fixture.run(&mut engine);
    assert_eq!(
        shown.trim(),
        "1Strue2DTypeError",
        "{:?}",
        engine.active_script_diagnostics()
    );
    assert_eq!(engine.active_script_report().unwrap().failed, 0);
}

#[test]
fn self_namespace_and_terminal_await_do_not_run_the_entry_twice() {
    let fixture = Fixture::new(
        "self",
        r#"<p id="out">pending</p><script>var n=0;</script>
        <script type="module" src="entry.js"></script>
        <script type="module" src="entry.js"></script>
        <script type="module">document.getElementById('out').textContent=n</script>"#,
        &[(
            "entry.js",
            "export const count=3; import * as self from './entry.js'; if(import.meta.url.includes('entry.js')) n+=self.count; await Promise.resolve(7);",
        )],
    );
    let mut engine = Engine::new();
    let shown = fixture.run(&mut engine);
    assert_eq!(
        shown.trim(),
        "3",
        "{:?}",
        engine.active_script_diagnostics()
    );
    assert_eq!(engine.active_script_report().unwrap().failed, 0);
}

#[test]
fn departures_example_repaints_on_keyboard_activation() {
    let mut engine = Engine::new();
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/js/departures/index.html");
    let page = engine.navigate(path.to_str().unwrap(), 840, 530).unwrap();
    let initial = text(&page.display_list);
    assert!(
        initial.contains("Boarding now at pier 2 for North Ferry"),
        "{initial}"
    );
    assert_eq!(engine.active_script_report().unwrap().failed, 0);
    engine.focus_next(false, 840, 530).unwrap();
    let next = engine.activate_focused(840, 530).unwrap().unwrap();
    let updated = text(&next.display_list);
    assert!(
        updated.contains("Boarding now at pier 1 for Glassworks"),
        "{updated}"
    );
    assert!(!updated.contains("North Ferry"));
    assert_eq!(engine.active_script_report().unwrap().failed, 0);
}
