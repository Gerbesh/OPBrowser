//! Parser-inserted static modules. Link a complete acyclic graph before
//! running any of its bodies, then reuse the results for the rest of the page.
use super::{
    Document, MAX_SCRIPT_BYTES, MAX_SCRIPT_REQUESTS, MAX_SCRIPTS, NodeId, ParserScriptRunner,
    SCRIPT_LOAD_DEADLINE, collect_text, resolve_script_source,
};
use op_js::{CompiledModule, JsError, JsRuntime, ModuleId, compile_module};
use std::collections::HashMap;

pub(super) enum DeferredScript {
    Classic(usize),
    Module(ModuleEntry),
}

pub(super) enum ModuleEntry {
    Inline(String),
    External(String),
}

#[derive(Default)]
pub(super) struct ModuleMap {
    urls: HashMap<String, Link>,
    units: Vec<Unit>,
}

#[derive(Clone, Copy)]
enum Link {
    Linking,
    Failed,
    Ready(usize),
}

struct Unit {
    code: CompiledModule,
    children: Vec<Option<usize>>,
    base: Option<String>,
    evaluation: Evaluation,
}

#[derive(Clone, Copy)]
enum Evaluation {
    Pending,
    Done(ModuleId),
    Failed,
}

enum Failure {
    Policy(&'static str),
    Syntax(JsError, String),
    Runtime(JsError),
}

impl ParserScriptRunner<'_> {
    pub(super) fn queue_module(
        &mut self,
        document: &Document,
        node: NodeId,
        src: Option<&str>,
        asynchronous: bool,
    ) {
        let entry = if asynchronous {
            Err("skip:async_module_unsupported")
        } else if let Some(src) = src {
            if src.trim().is_empty() {
                Err("skip:empty_script_src")
            } else if self.page_base.is_none() || self.network.is_none() {
                Err("skip:no_external_script_context")
            } else {
                Ok(ModuleEntry::External(src.to_owned()))
            }
        } else {
            let code = collect_text(document, node, MAX_SCRIPT_BYTES + 1);
            if code.is_empty() || code.len() > MAX_SCRIPT_BYTES {
                Err("skip:empty_or_oversize_inline_script")
            } else {
                Ok(ModuleEntry::Inline(code))
            }
        };
        match entry {
            Ok(entry) => {
                self.accepted += 1;
                self.deferred_order.push(DeferredScript::Module(entry));
            }
            Err(reason) => {
                self.report.skipped += 1;
                self.record_failure(reason);
            }
        }
    }

    pub(super) fn evaluate_entry(
        &mut self,
        document: &mut Document,
        modules: &mut ModuleMap,
        entry: ModuleEntry,
    ) {
        let entry = match entry {
            ModuleEntry::Inline(code) => modules.link(self, self.page_base, code),
            ModuleEntry::External(src) => modules.external(self, self.page_base, &src, true),
        };
        let result = entry.and_then(|id| {
            if !self.prepare_runtime(document) {
                return Ok(());
            }
            let mut vm = self.runtime.take().expect("prepared page runtime");
            vm.enable_module_requests(MAX_SCRIPTS);
            let result = modules.evaluate(id, &mut vm, &mut self.report.executed);
            let _ = vm.drain_microtasks();
            // The VM only queues requests. The navigation worker retains
            // control of source policy, transfer limits and URL identity.
            while let Some(request) = vm.take_module_request() {
                let child = modules
                    .external(self, request.base.as_deref(), &request.specifier, false)
                    .and_then(|next| modules.evaluate(next, &mut vm, &mut self.report.executed));
                if let Err(failure) = vm.complete_module_request(request, child.ok()) {
                    self.record_error("module", &failure, "");
                }
                let _ = vm.drain_microtasks();
            }
            vm.close_module_requests();
            self.runtime = Some(vm);
            self.apply_mutations(document);
            result.map(|_| ())
        });
        if let Err(failure) = result {
            self.report.failed += 1;
            match failure {
                Failure::Policy(reason) => self.record_failure(reason),
                Failure::Syntax(error, source) => self.record_error("module", &error, &source),
                Failure::Runtime(error) => self.record_error("module", &error, ""),
            }
        }
    }

    fn fetch_module(&mut self, url: &str, entry: bool) -> Result<(String, String), Failure> {
        let (Some(network), Some(page)) = (self.network, self.page_base) else {
            return Err(Failure::Policy("module:no_external_context"));
        };
        if self.requests >= MAX_SCRIPT_REQUESTS
            || self.remaining_bytes == 0
            || self.started.elapsed() > SCRIPT_LOAD_DEADLINE
            || (!entry && self.accepted >= MAX_SCRIPTS)
        {
            return Err(Failure::Policy("module:budget_or_deadline"));
        }
        // Entry tags were charged while parsing. Imported resources share
        // the classic loader's counters and consume a slot only on a miss.
        if !entry {
            self.accepted += 1;
        }
        self.requests += 1;
        let (address, code) = network
            .load_module_for_page(url, page, self.remaining_bytes.min(MAX_SCRIPT_BYTES))
            .map_err(|_| Failure::Policy("module:load_failed"))?;
        self.remaining_bytes = self
            .remaining_bytes
            .checked_sub(code.len())
            .ok_or(Failure::Policy("module:byte_limit"))?;
        Ok((address, code))
    }
}

impl ModuleMap {
    fn external(
        &mut self,
        runner: &mut ParserScriptRunner<'_>,
        base: Option<&str>,
        specifier: &str,
        entry: bool,
    ) -> Result<usize, Failure> {
        // The script element's src is a URL. An import specifier without
        // a URL prefix would require an import map or a package resolver.
        if !entry
            && !["./", "../", "/", "https://", "http://"]
                .iter()
                .any(|prefix| specifier.starts_with(prefix))
        {
            return Err(Failure::Policy("module:unsupported_specifier"));
        }
        let base = base.ok_or(Failure::Policy("module:no_external_context"))?;
        let url = resolve_script_source(base, specifier)
            .map_err(|_| Failure::Policy("module:invalid_url"))?;
        let url = module_key(url);
        if let Some(link) = self.urls.get(&url) {
            return match link {
                Link::Ready(index) => Ok(*index),
                Link::Linking => Err(Failure::Policy("module:cycle_unsupported")),
                Link::Failed => Err(Failure::Policy("module:previous_failure")),
            };
        }
        self.urls.insert(url.clone(), Link::Linking);
        let result = runner
            .fetch_module(&url, entry)
            .and_then(|(effective, source)| self.link(runner, Some(&effective), source));
        self.urls.insert(
            url,
            match &result {
                Ok(index) => Link::Ready(*index),
                Err(_) => Link::Failed,
            },
        );
        result
    }

    fn link(
        &mut self,
        runner: &mut ParserScriptRunner<'_>,
        base: Option<&str>,
        source: String,
    ) -> Result<usize, Failure> {
        let code = compile_module(&source).map_err(|e| Failure::Syntax(e, source))?;
        let mut children = Vec::new();
        for (index, specifier) in code.specifiers().enumerate() {
            if code.imports_only_namespace(index)
                && let Some(base) = base
                && ["./", "../", "/", "https://", "http://"]
                    .iter()
                    .any(|prefix| specifier.starts_with(prefix))
                && resolve_script_source(base, specifier)
                    .is_ok_and(|url| module_key(url) == module_key(base.to_owned()))
                && matches!(
                    self.urls.get(&module_key(base.to_owned())),
                    Some(Link::Linking)
                )
            {
                children.push(None);
                continue;
            }
            let child = self.external(runner, base, specifier, false)?;
            code.check_import(index, &self.units[child].code)
                .map_err(|e| Failure::Syntax(e, String::new()))?;
            children.push(Some(child));
        }
        let index = self.units.len();
        self.units.push(Unit {
            code,
            base: base.map(str::to_owned),
            children,
            evaluation: Evaluation::Pending,
        });
        Ok(index)
    }

    fn evaluate(
        &mut self,
        index: usize,
        vm: &mut JsRuntime,
        executed: &mut usize,
    ) -> Result<ModuleId, Failure> {
        match self.units[index].evaluation {
            Evaluation::Done(id) => return Ok(id),
            Evaluation::Failed => return Err(Failure::Policy("module:previous_failure")),
            Evaluation::Pending => (),
        }
        // A throw poisons this evaluation and all its importers. Repeated
        // script tags must not replay side effects from a failed module.
        self.units[index].evaluation = Evaluation::Failed;
        let mut children = Vec::new();
        for child in self.units[index].children.clone() {
            children.push(
                child
                    .map(|child| self.evaluate(child, vm, executed))
                    .transpose()?,
            );
        }
        let id = vm
            .evaluate_linked_module(
                &self.units[index].code,
                &children,
                self.units[index].base.clone(),
            )
            .map_err(Failure::Runtime)?;
        self.units[index].evaluation = Evaluation::Done(id);
        *executed += 1;
        Ok(id)
    }
}

// Local link resolution retains dot components. Collapse them lexically so
// the same local file reached by a nested import has only one module record.
fn module_key(url: String) -> String {
    use std::path::{Component, Path, PathBuf};
    if url.contains("://") {
        return url;
    }
    let mut path = PathBuf::new();
    for part in Path::new(&url).components() {
        match part {
            Component::CurDir => (),
            Component::ParentDir if path.file_name().is_some() => {
                path.pop();
            }
            _ => path.push(part.as_os_str()),
        }
    }
    path.to_string_lossy().into_owned()
}
