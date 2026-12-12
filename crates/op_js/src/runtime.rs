use crate::{
    BinaryOp, CompiledScript, JsError, JsErrorKind, JsValue, ObjectId, ObjectPropertyKind, UnaryOp,
    UpdateOp, VariableKind,
    bytecode::{FunctionTemplate, Instruction, TryTemplate},
    compile_script,
    value::JsSymbol,
};
use std::{
    collections::{HashMap, VecDeque},
    hash::{BuildHasher, Hasher},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod bigint;
mod choices;
mod dynamic;
mod json_methods;
pub(crate) mod modules;

const DEFAULT_INSTRUCTION_BUDGET: usize = 1_000_000;
const DEFAULT_OBJECT_BUDGET: usize = 100_000;
const DEFAULT_ENVIRONMENT_BUDGET: usize = 100_000;
const DEFAULT_CALL_DEPTH_BUDGET: usize = 32;
const MAX_CALL_ARGUMENTS: usize = 4096;
const MAX_PENDING_TIMERS: usize = 64;
const MAX_TOTAL_TIMERS: u32 = 512;
const MAX_TIMER_DELAY_MS: u64 = 60_000;
const MIN_INTERVAL_DELAY_MS: u64 = 4;
// Frame callbacks run on the page worker. There is no compositor vsync
// signal yet, so use a nominal 60 Hz cadence with the existing timer limits.
const FRAME_INTERVAL: Duration = Duration::from_nanos(16_666_667);
const MAX_PENDING_MICROTASKS: usize = 256;
const MAX_TOTAL_MICROTASKS: u32 = 1024;
const MAX_PENDING_TEXT_REQUESTS: usize = 8;
const MAX_TOTAL_TEXT_REQUESTS: u32 = 32;
const MAX_HTTP_HEADERS: usize = 32;
const MAX_HTTP_HEADER_BYTES: usize = 8192;

#[cfg(test)]
mod browser_api_tests;
mod buffers;
mod classes;
mod collections;
mod fragment;
mod generator;
mod inert;
mod iteration;
mod lists;
mod mouse;
mod node;
mod observer;
mod pattern;
mod proxy;
mod realms;
mod selectors;
mod standard;
mod tail;
mod url;
mod walker;
mod with_scope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct EnvironmentId(usize);

// Reserved internal identity, analogous to the derived-constructor this slot.
const UNINITIALIZED_PARAMETER: u64 = u64::MAX - 1;

impl EnvironmentId {
    const INDEX_BITS: u32 = usize::BITS / 2;
    const INDEX_MASK: usize = (1usize << Self::INDEX_BITS) - 1;

    fn new(slot: usize, generation: usize) -> Self {
        assert!(slot <= Self::INDEX_MASK && generation <= Self::INDEX_MASK);
        Self((generation << Self::INDEX_BITS) | slot)
    }

    fn slot(self) -> usize {
        self.0 & Self::INDEX_MASK
    }

    fn generation(self) -> usize {
        self.0 >> Self::INDEX_BITS
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvironmentKind {
    Global,
    Module,
    Function,
    Block,
    With(ObjectId),
}

#[derive(Debug, Clone)]
struct Binding {
    value: JsValue,
    mutable: bool,
    declaration_kind: VariableKind,
}

#[derive(Debug, Clone)]
struct Environment {
    parent: Option<EnvironmentId>,
    kind: EnvironmentKind,
    strict: bool,
    has_with: bool,
    bindings: HashMap<String, Binding>,
    alive: bool,
    generation: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectKind {
    Generator,
    Proxy(Option<(ObjectId, ObjectId)>),
    Revoker(Option<ObjectId>),
    Ordinary,
    ArrayBuffer,
    TypedArray,
    Url,
    Arguments,
    ModuleNamespace(EnvironmentId),
    AccessorDescriptor,
    Array,
    RegExp,
    Date,
    Function,
    DomElement(usize),
    DomCharacterData(usize),
    DomFragment(usize),
    DomImplementation,
    InertNode,
    DomTreeWalker(bool),
    DomClassList(usize),
    DomNodeList(usize),
    DomHtmlCollection(usize),
    DomTagCollection,
    DomQueryNodeList,
    DomEvent,
    EventTarget,
    AbortController,
    AbortSignal,
    DomException,
    DomStyle(usize),
    Headers,
    Performance,
    Location,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MathBuiltin {
    Abs,
    Floor,
    Ceil,
    Round,
    Trunc,
    Sqrt,
    Pow,
    Max,
    Min,
    Random,
    Sign,
    Log,
    Exp,
    Sin,
    Cos,
    Tan,
    Atan2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinFunction {
    Generator(generator::Op),
    Proxy(proxy::Op),
    Standard(standard::Standard),
    Collection(collections::Op),
    Url(url::Op),
    Buffer(buffers::Op),
    Observer(observer::Method),
    Walker(walker::Method),
    Error,
    TypeError,
    ReferenceError,
    SyntaxError,
    RangeError,
    BigInt,
    StringCharAt,
    StringIndexOf,
    StringIncludes,
    StringConcat,
    StringReplace,
    StringMatch,
    StringSplit,
    RegExpConstructor,
    SymbolConstructor,
    SymbolFor,
    SymbolKeyFor,
    SymbolToString,
    SymbolValueOf,
    RegExpTest,
    RegExpExec,
    ArrayIncludes,
    ArrayIndexOf,
    ArraySlice,
    ArraySplice,
    ArrayConcat,
    ArrayForEach,
    ArrayMap,
    ArrayFilter,
    ArraySort,
    ArrayPush,
    ArrayPop,
    ArrayShift,
    ArrayUnshift,
    Eval,
    FunctionConstructor,
    Test262CreateRealm,
    FunctionPrototype,
    FunctionCall,
    FunctionApply,
    FunctionBind,
    DomGetElementById,
    DomGetElementsByTagName,
    DomQuerySelector,
    DomQuerySelectorAll,
    DomMatches,
    DomClosest,
    DomHasAttribute,
    DomHasAttributes,
    DomCreateElement,
    DomCreateElementNS,
    ImageConstructor,
    DomCreateTextNode,
    DomCreateComment,
    DomAppendChild,
    DomAppend,
    DomInsertBefore,
    DomRemoveChild,
    DomReplaceChild,
    DomRemoveSelf,
    DomClassAdd,
    DomClassRemove,
    DomClassContains,
    DomClassToggle,
    DomNodeListItem,
    DomHtmlCollectionNamedItem,
    DomContains,
    DomClick,
    DomFocus,
    DomBlur,
    DomSetSelectionRange,
    DomDispatchEvent,
    CanvasGetContext,
    CanvasFillRect,
    CanvasClearRect,
    DomEventConstructor,
    DomElementConstructor,
    DomNodeConstructor,
    DomTextConstructor,
    DomCommentConstructor,
    DomFragmentConstructor,
    DomCreateFragment,
    DomCreateHtmlDocument,
    DomGetRootNode,
    DomCharacterData(node::CharacterMethod),
    DomCustomEventConstructor,
    DomMouseEventConstructor,
    DomCreateEvent,
    DomInitEvent,
    DomStyleSetProperty,
    DomStyleGetPropertyValue,
    DomStyleRemoveProperty,
    DomSetAttribute,
    DomGetAttribute,
    DomRemoveAttribute,
    DomAddEventListener,
    DomRemoveEventListener,
    EventStopPropagation,
    EventStopImmediatePropagation,
    EventPreventDefault,
    EventComposedPath,
    LifecycleAddEventListener,
    LifecycleRemoveEventListener,
    LifecycleDispatchEvent,
    EventTargetConstructor,
    AbortControllerConstructor,
    AbortControllerAbort,
    AbortSignalConstructor,
    AbortSignalAbortStatic,
    AbortSignalThrowIfAborted,
    AbortSignalTimeoutStatic,
    AbortSignalAnyStatic,
    DomExceptionConstructor,
    DomExceptionToString,
    SetTimeout,
    RequestAnimationFrame,
    CancelAnimationFrame,
    ClearTimeout,
    SetInterval,
    ClearInterval,
    QueueMicrotask,
    OpFetchText,
    HeadersConstructor,
    HeadersGet,
    HeadersHas,
    HeadersSet,
    HeadersAppend,
    HeadersDelete,
    JsonParse,
    JsonStringify,
    ObjectConstructor,
    ObjectCreate,
    ObjectGetOwnPropertyDescriptor,
    ObjectHasOwn,
    ObjectHasOwnProperty,
    ObjectDefineProperty,
    ArrayConstructor,
    BooleanConstructor,
    NumberConstructor,
    StringConstructor,
    IsNaN,
    IsFinite,
    Math(MathBuiltin),
    DateConstructor,
    DateNow,
    DateParse,
    DateUtc,
    DateGetTime,
    DateToISOString,
    DateToUTCString,
    DateUtcField(usize),
    DateWeekday,
    DateTimezoneOffset,
    DateSetTime,
    DateSetField(usize),
    PerformanceNow,
    Console(usize),
    ArrayIsArray,
    ArrayOf,
    NumberIsNaN,
    NumberIsFinite,
    ObjectIs,
    ObjectPrototypeValueOf,
    ObjectPrototypeToString,
    BoxedPrimitiveValueOf(&'static str),
    BoxedPrimitiveToString(&'static str),
}

#[derive(Debug, Clone)]
enum FunctionImplementation {
    Class {
        template: Arc<crate::bytecode::classes::ClassTemplate>,
        closure: EnvironmentId,
    },
    User {
        template: Arc<FunctionTemplate>,
        closure: EnvironmentId,
    },
    Bound {
        target: JsValue,
        receiver: JsValue,
        arguments: Vec<JsValue>,
    },
    Builtin(BuiltinFunction),
}

#[derive(Debug, Clone)]
struct FunctionObject {
    implementation: FunctionImplementation,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum PropertyKey {
    Name(String),
    Symbol(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PropertyAttributes {
    writable: bool,
    enumerable: bool,
    configurable: bool,
}

impl Default for PropertyAttributes {
    fn default() -> Self {
        Self {
            writable: true,
            enumerable: true,
            configurable: true,
        }
    }
}

#[derive(Debug, Clone)]
struct JsObject {
    extensible: bool,
    properties: HashMap<String, JsValue>,
    // Sparse metadata: normal properties carry no extra allocation.
    #[allow(clippy::box_collection)]
    attributes: Option<Box<HashMap<PropertyKey, PropertyAttributes>>>,
    // Sparse JS symbols: pay for a hash table only on first symbol property.
    // This saves the inlined HashMap header for every ordinary object.
    #[allow(clippy::box_collection)]
    symbol_properties: Option<Box<HashMap<u64, JsValue>>>,
    prototype: Option<ObjectId>,
    kind: ObjectKind,
    function: Option<FunctionObject>,
    alive: bool,
    generation: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum RunOutcome {
    Complete(JsValue),
    Returned(JsValue),
    Thrown(JsValue),
    Break(Option<String>),
    Continue(Option<String>),
}

enum CallOutcome {
    Value(JsValue),
    Thrown(JsValue),
}

/// A bounded, detached DOM view supplied by OPBrowser's page engine.
#[derive(Debug, Clone)]
pub struct DomElementSnapshot {
    pub node: usize,
    pub id: String,
    pub text_content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimerKind {
    Timeout,
    Interval(Duration),
    AnimationFrame,
}

#[derive(Debug, Clone)]
struct PendingTimer {
    id: u32,
    due: Instant,
    callback: JsValue,
    arguments: Vec<JsValue>,
    kind: TimerKind,
}

#[derive(Debug, Clone, Copy)]
struct PendingAbortDeadline {
    signal: ObjectId,
    due: Instant,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimerReport {
    pub fired: usize,
    pub failed: usize,
}

/// A bounded resource request detached from the live JS heap. The page
/// engine uses its own page identity to discard stale completions.
#[derive(Debug, Clone)]
pub struct TextRequest {
    pub id: u32,
    pub url: String,
    /// True for standard fetch, false for legacy callback status errors.
    pub include_http_errors: bool,
    pub request_headers: Vec<(String, String)>,
    pub reject_redirect: bool,
}

/// Detached text-response metadata delivered on the original page worker.
#[derive(Debug, Clone)]
pub struct TextResponse {
    pub text: String,
    pub address: String,
    pub status: u32,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub redirected: bool,
}

/// Page-owned canvas pixels in top-down premultiplied BGRA order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasFrame {
    pub node: usize,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
struct CanvasSurface {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl CanvasSurface {
    fn create(width: u32, height: u32) -> Result<Self, JsError> {
        if width == 0
            || height == 0
            || width > 1024
            || height > 1024
            || width.saturating_mul(height) > 512 * 512
        {
            return Err(JsError::execution_limit(
                "canvas surface pixel budget exceeded",
            ));
        }
        Ok(Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        })
    }

    fn rect(&mut self, values: &[JsValue], color: Option<[u8; 4]>) {
        let args = [0, 1, 2, 3].map(|n| values.get(n).unwrap_or(&JsValue::Undefined).to_number());
        if args.iter().any(|v| !v.is_finite()) || args[2] == 0.0 || args[3] == 0.0 {
            return;
        }
        let x1 = args[0]
            .min(args[0] + args[2])
            .floor()
            .max(0.0)
            .min(self.width as f64) as usize;
        let y1 = args[1]
            .min(args[1] + args[3])
            .floor()
            .max(0.0)
            .min(self.height as f64) as usize;
        let x2 = args[0]
            .max(args[0] + args[2])
            .ceil()
            .max(0.0)
            .min(self.width as f64) as usize;
        let y2 = args[1]
            .max(args[1] + args[3])
            .ceil()
            .max(0.0)
            .min(self.height as f64) as usize;
        for y in y1..y2 {
            for x in x1..x2 {
                let at = (y * self.width as usize + x) * 4;
                let pixel = &mut self.pixels[at..at + 4];
                if let Some(src) = color {
                    let a = u16::from(src[3]);
                    let inverse = 255 - a;
                    for channel in 0..3 {
                        let premul = (u16::from(src[channel]) * a + 127) / 255;
                        pixel[channel] = (premul
                            + (u16::from(pixel[channel]) * inverse + 127) / 255)
                            .min(255) as u8;
                    }
                    pixel[3] = (a + (u16::from(pixel[3]) * inverse + 127) / 255).min(255) as u8;
                } else {
                    pixel.copy_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
    }
}

fn canvas_fill_color(value: &str) -> Option<[u8; 4]> {
    let color = value.trim().to_ascii_lowercase();
    let rgba = match color.as_str() {
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [0, 0, 255, 255],
        "green" => [0, 128, 0, 255],
        "blue" => [255, 0, 0, 255],
        "transparent" => [0, 0, 0, 0],
        _ if color.starts_with('#') && color.len() == 7 => {
            let r = u8::from_str_radix(&color[1..3], 16).ok()?;
            let g = u8::from_str_radix(&color[3..5], 16).ok()?;
            let b = u8::from_str_radix(&color[5..7], 16).ok()?;
            [b, g, r, 255]
        }
        _ => return None,
    };
    Some(rgba)
}

/// A host mutation applied by the browser only after VM execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomTextMutation {
    pub node: usize,
    pub text_content: String,
}

/// DOM operations are detached from the authoritative op_dom Document and
/// replayed by the page engine in script order. Synthetic IDs are bounded,
/// and never treated as op_dom NodeIds until the host resolves them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomOperation {
    CreateElement {
        node: usize,
        tag: String,
    },
    CreateElementNS {
        node: usize,
        qualified_name: String,
        namespace_uri: Option<String>,
    },
    CreateText {
        node: usize,
        text: String,
    },
    CreateComment {
        node: usize,
        data: String,
    },
    AppendChild {
        parent: usize,
        child: usize,
    },
    InsertBefore {
        parent: usize,
        child: usize,
        reference: Option<usize>,
    },
    RemoveChild {
        parent: usize,
        child: usize,
    },
    ReplaceChild {
        parent: usize,
        new_child: usize,
        old_child: usize,
    },
    SetAttribute {
        node: usize,
        name: String,
        value: String,
    },
    RemoveAttribute {
        node: usize,
        name: String,
    },
    SetId {
        node: usize,
        id: String,
    },
    SetText(DomTextMutation),
}

#[derive(Debug, Clone, Copy, Default)]
struct DomListenerOptions {
    once: bool,
    passive: bool,
    signal: Option<ObjectId>,
    registration_id: u64,
}

/// Observable allocation totals for the original non-collecting VM.
/// These counts are not a live-object measurement until a GC exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsHeapUsage {
    pub object_slots: usize,
    pub environment_slots: usize,
    pub object_budget: usize,
    pub environment_budget: usize,
}

/// Non-destructive reachability at a safe Rust host checkpoint.
/// This is NOT a garbage collector, and does not release memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsHeapReachability {
    pub object_slots: usize,
    pub reachable_objects: usize,
    pub unreachable_objects: usize,
    pub environment_slots: usize,
    pub reachable_environments: usize,
    pub unreachable_environments: usize,
}

/// Results of an explicit idle mark-and-sweep pass. Reserved arena slots are
/// the high-water mark, not the count of live JS allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsGcReport {
    pub freed_objects: usize,
    pub freed_environments: usize,
    pub live_objects: usize,
    pub live_environments: usize,
    pub reserved_object_slots: usize,
    pub reserved_environment_slots: usize,
}

/// Fixed-size distribution of every successful automatic collection pause.
/// Bucket bounds are powers of two nanoseconds; the final bucket is unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsGcPauseHistogram {
    buckets: [u64; 64],
    pub samples: u64,
}

impl Default for JsGcPauseHistogram {
    fn default() -> Self {
        Self {
            buckets: [0; 64],
            samples: 0,
        }
    }
}

impl JsGcPauseHistogram {
    fn record(&mut self, pause: Duration) {
        let nanos = pause.as_nanos().max(1);
        let bucket = (128 - (nanos - 1).leading_zeros()).min(63) as usize;
        self.buckets[bucket] = self.buckets[bucket].saturating_add(1);
        self.samples = self.samples.saturating_add(1);
    }

    /// Upper bound of the nearest-rank percentile (1..=100), not an exact
    /// duration. Returns None for an empty histogram or an invalid percentile.
    pub fn percentile_upper_bound(&self, percentile: u8) -> Option<Duration> {
        if self.samples == 0 || !(1..=100).contains(&percentile) {
            return None;
        }
        let rank = (u128::from(self.samples) * u128::from(percentile)).div_ceil(100);
        let mut cumulative = 0u128;
        for (index, count) in self.buckets.iter().enumerate() {
            cumulative += u128::from(*count);
            if cumulative >= rank {
                return Some(if index == 63 {
                    Duration::MAX
                } else {
                    Duration::from_nanos(1u64 << index)
                });
            }
        }
        None
    }
}

/// Browser-visible collection diagnostics and arena counters.
/// Reserved slots are a high-water mark, not process memory usage.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct JsGcPhaseTimings {
    /// Validated root graph construction and reachability walk.
    pub mark: Duration,
    /// Weak host metadata pruning, including native DOM records.
    pub metadata: Duration,
    /// Returning dead object and environment slots to free lists.
    pub sweep: Duration,
}

/// Timings use wall-clock time and can include operating-system preemption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsGcTelemetry {
    pub successful: usize,
    pub failed: usize,
    pub last_report: Option<JsGcReport>,
    pub last_pause: Option<Duration>,
    pub max_pause: Duration,
    pub pause_histogram: JsGcPauseHistogram,
    pub max_pause_phases: Option<JsGcPhaseTimings>,
    pub pauses_over_16ms: usize,
    pub pauses_over_50ms: usize,
    pub heap: JsHeapUsage,
    pub live_objects: usize,
    pub live_environments: usize,
}

#[derive(Debug, Clone, Copy)]
enum TraceWork {
    Object(ObjectId),
    Symbol(u64),
    Environment(EnvironmentId),
}

fn trace_js_value(work: &mut Vec<TraceWork>, value: &JsValue) {
    match value {
        JsValue::Object(id) => work.push(TraceWork::Object(*id)),
        JsValue::Symbol(symbol) => work.push(TraceWork::Symbol(symbol.id)),
        _ => {}
    }
}

/// Barrier for recursive Rust interpreter and built-in callback frames.
/// Refuse heap tracing while any local operand can be an unregistered root.
struct ActiveExecutionGuard(Arc<AtomicUsize>);

impl ActiveExecutionGuard {
    fn enter(depth: Arc<AtomicUsize>) -> Self {
        depth.fetch_add(1, Ordering::Relaxed);
        Self(depth)
    }
}

impl Drop for ActiveExecutionGuard {
    fn drop(&mut self) {
        let depth = self.0.fetch_sub(1, Ordering::Relaxed);
        debug_assert!(depth > 0);
    }
}

/// Result of a native (or programmatic) click listener dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DomClickDispatch {
    pub handled: bool,
    pub default_prevented: bool,
}

/// Native keyboard metadata used for trusted browser-originated events.
#[derive(Debug, Clone, Copy)]
pub struct NativeKeyboardInput<'a> {
    pub key: &'a str,
    pub code: &'a str,
    pub down: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub repeat: bool,
}

enum NativeEventData<'a> {
    Keyboard(NativeKeyboardInput<'a>),
    Submit(Option<usize>),
    Toggle(bool),
}

#[derive(Debug)]
pub struct JsRuntime {
    test_realms: Option<Box<realms::Registry>>,
    heap: Vec<JsObject>,
    environments: Vec<Environment>,
    free_objects: Vec<usize>,
    free_environments: Vec<usize>,
    next_gc_live_trigger: usize,
    automatic_gc_runs: usize,
    automatic_gc_failures: usize,
    last_gc_report: Option<JsGcReport>,
    last_gc_pause: Option<Duration>,
    max_gc_pause: Duration,
    last_gc_phase_timings: JsGcPhaseTimings,
    max_gc_pause_phases: Option<JsGcPhaseTimings>,
    gc_pauses_over_16ms: usize,
    gc_pauses_over_50ms: usize,
    gc_pause_histogram: JsGcPauseHistogram,
    global_env: EnvironmentId,
    key_order: HashMap<ObjectId, HashMap<String, usize>>,
    symbol_order: HashMap<(ObjectId, u64), usize>,
    key_serial: usize,
    modules: HashMap<EnvironmentId, modules::ModuleBindings>,
    imports: modules::ImportQueue,
    object_prototype: ObjectId,
    function_prototype: ObjectId,
    event_target_prototype: ObjectId,
    array_prototype: ObjectId,
    error_prototype: ObjectId,
    type_error_prototype: ObjectId,
    reference_error_prototype: ObjectId,
    syntax_error_prototype: ObjectId,
    range_error_prototype: ObjectId,
    global_object: ObjectId,
    performance_origin: Instant,
    performance_time_origin_ms: f64,
    response_start_ms: f64,
    response_end_ms: f64,
    instruction_budget: usize,
    object_budget: usize,
    environment_budget: usize,
    call_depth_budget: usize,
    active_execution_depth: Arc<AtomicUsize>,
    active_json_depth: usize,
    dom_ids: HashMap<String, usize>,
    dom_text: HashMap<usize, String>,
    dom_mutations: Vec<DomTextMutation>,
    dom_operations: Vec<DomOperation>,
    dom_node_objects: HashMap<usize, ObjectId>,
    dom_node_aliases: HashMap<usize, usize>,
    dom_pending_ids: HashMap<usize, String>,
    dom_pending_parents: HashMap<usize, usize>,
    dom_document_root: Option<usize>,
    dom_attributes: HashMap<usize, HashMap<String, String>>,
    dom_checked: HashMap<usize, bool>,
    dom_changed_checks: std::collections::HashSet<usize>,
    // UTF-16 indices. Direction: 0=none, 1=forward, 2=backward.
    dom_text_selections: HashMap<usize, (usize, usize, u8)>,
    dom_class_lists: HashMap<usize, ObjectId>,
    dom_node_lists: HashMap<usize, ObjectId>,
    dom_html_collections: HashMap<usize, ObjectId>,
    dom_tag_collections: HashMap<ObjectId, (usize, String)>,
    dom_query_lists: HashMap<ObjectId, Vec<usize>>,
    dom_styles: HashMap<usize, ObjectId>,
    canvas_surfaces: HashMap<usize, CanvasSurface>,
    canvas_contexts: HashMap<usize, ObjectId>,
    canvas_dirty: bool,
    dom_scroll_tops: HashMap<usize, i32>,
    dom_scroll_limits: HashMap<usize, i32>,
    dom_scroll_limits_known: bool,
    scroll_dirty: bool,
    dom_children: HashMap<usize, Vec<usize>>,
    dom_text_nodes: std::collections::HashSet<usize>,
    dom_comment_nodes: std::collections::HashSet<usize>,
    dom_tags: HashMap<usize, String>,
    dom_namespaces: HashMap<usize, Option<String>>,
    dom_attached: std::collections::HashSet<usize>,
    next_virtual_dom_node: usize,
    dom_click_listeners: HashMap<usize, Vec<JsValue>>,
    dom_click_capture_listeners: HashMap<usize, Vec<JsValue>>,
    dom_onclick: HashMap<usize, JsValue>,
    dom_onclick_registration: HashMap<usize, u64>,
    dom_typed_listeners: HashMap<(usize, String, bool), Vec<JsValue>>,
    dom_listener_options: HashMap<(usize, String, bool, ObjectId), DomListenerOptions>,
    next_listener_registration_id: u64,
    event_listener_errors: Vec<String>,
    console_records: VecDeque<(String, String)>,
    event_paths: HashMap<ObjectId, Vec<ObjectId>>,
    dom_dispatch_depth: usize,
    dom_programmatic_click_depth: usize,
    dom_focused_node: Option<usize>,
    dom_focus_dirty: bool,
    dom_focus_depth: usize,
    dom_document: Option<ObjectId>,
    lifecycle_listeners: HashMap<(ObjectId, String, bool), Vec<JsValue>>,
    lifecycle_listener_options: HashMap<(ObjectId, String, bool, ObjectId), DomListenerOptions>,
    lifecycle_property_registration: HashMap<(ObjectId, String), u64>,
    abort_deadlines: Vec<PendingAbortDeadline>,
    abort_followers: HashMap<ObjectId, Vec<ObjectId>>,
    timers: Vec<PendingTimer>,
    next_timer_id: u32,
    microtasks: VecDeque<JsValue>,
    observers: Vec<observer::Observer>,
    inert: inert::State,
    microtasks_scheduled: u32,
    text_requests: VecDeque<TextRequest>,
    text_callbacks: HashMap<u32, JsValue>,
    text_request_signals: HashMap<u32, ObjectId>,
    header_values: HashMap<ObjectId, HashMap<String, String>>,
    template_sites: HashMap<usize, (Arc<crate::TemplateStrings>, ObjectId)>,
    boxed_values: HashMap<ObjectId, JsValue>,
    url_params: HashMap<ObjectId, url::Params>,
    buffers: buffers::State,
    generators: HashMap<ObjectId, Option<generator::State>>,
    async_generator_factory: JsValue,
    async_from_sync: JsValue,
    collections: collections::State,
    symbol_registry: HashMap<String, JsValue>,
    next_symbol_id: u64,
    next_text_request_id: u32,
}

impl Default for JsRuntime {
    fn default() -> Self {
        // Keep elapsed time monotonic even if the OS wall clock changes.
        let performance_time_origin_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
            * 1000.0;
        let performance_origin = Instant::now();
        let object_prototype = ObjectId(0);
        let array_prototype = ObjectId(1);
        let error_prototype = ObjectId(2);
        let type_error_prototype = ObjectId(3);
        let reference_error_prototype = ObjectId(4);
        let global_object = ObjectId(5);
        let syntax_error_prototype = ObjectId(6);
        let event_target_prototype = ObjectId(7);
        let function_prototype = ObjectId(8);
        let range_error_prototype = ObjectId(9);

        let ordinary = |prototype, properties| JsObject {
            extensible: true,
            properties,
            attributes: None,
            symbol_properties: None,
            prototype,
            kind: ObjectKind::Ordinary,
            function: None,
            alive: true,
            generation: 0,
        };

        let mut error_properties = HashMap::new();
        error_properties.insert("name".into(), JsValue::String("Error".into()));
        error_properties.insert("message".into(), JsValue::String(String::new()));

        let mut type_error_properties = HashMap::new();
        type_error_properties.insert("name".into(), JsValue::String("TypeError".into()));
        type_error_properties.insert("message".into(), JsValue::String(String::new()));

        let mut reference_error_properties = HashMap::new();
        reference_error_properties.insert("name".into(), JsValue::String("ReferenceError".into()));
        reference_error_properties.insert("message".into(), JsValue::String(String::new()));

        let heap = vec![
            ordinary(None, HashMap::new()),
            ordinary(Some(object_prototype), HashMap::new()),
            ordinary(Some(object_prototype), error_properties),
            ordinary(Some(error_prototype), type_error_properties),
            ordinary(Some(error_prototype), reference_error_properties),
            ordinary(Some(object_prototype), HashMap::new()),
            ordinary(
                Some(error_prototype),
                HashMap::from([
                    ("name".into(), JsValue::String("SyntaxError".into())),
                    ("message".into(), JsValue::String(String::new())),
                ]),
            ),
            ordinary(Some(object_prototype), HashMap::new()),
            ordinary(Some(object_prototype), HashMap::new()),
            ordinary(
                Some(error_prototype),
                HashMap::from([
                    ("name".into(), JsValue::String("RangeError".into())),
                    ("message".into(), JsValue::String(String::new())),
                ]),
            ),
        ];

        let global_env = EnvironmentId(0);
        let environments = vec![Environment {
            parent: None,
            kind: EnvironmentKind::Global,
            strict: false,
            has_with: false,
            bindings: HashMap::new(),
            alive: true,
            generation: 0,
        }];

        let mut runtime = Self {
            heap,
            environments,
            free_objects: Vec::new(),
            free_environments: Vec::new(),
            next_gc_live_trigger: 512,
            automatic_gc_runs: 0,
            automatic_gc_failures: 0,
            last_gc_report: None,
            last_gc_pause: None,
            max_gc_pause: Duration::ZERO,
            last_gc_phase_timings: JsGcPhaseTimings::default(),
            max_gc_pause_phases: None,
            gc_pauses_over_16ms: 0,
            gc_pauses_over_50ms: 0,
            gc_pause_histogram: JsGcPauseHistogram::default(),
            global_env,
            test_realms: None,
            key_order: HashMap::new(),
            symbol_order: HashMap::new(),
            key_serial: 0,
            modules: HashMap::new(),
            imports: Default::default(),
            object_prototype,
            function_prototype,
            event_target_prototype,
            array_prototype,
            error_prototype,
            type_error_prototype,
            reference_error_prototype,
            syntax_error_prototype,
            range_error_prototype,
            global_object,
            performance_origin,
            performance_time_origin_ms,
            response_start_ms: 0.0,
            response_end_ms: 0.0,
            instruction_budget: DEFAULT_INSTRUCTION_BUDGET,
            object_budget: DEFAULT_OBJECT_BUDGET,
            environment_budget: DEFAULT_ENVIRONMENT_BUDGET,
            call_depth_budget: DEFAULT_CALL_DEPTH_BUDGET,
            active_execution_depth: Arc::new(AtomicUsize::new(0)),
            active_json_depth: 0,
            dom_ids: HashMap::new(),
            dom_text: HashMap::new(),
            dom_mutations: Vec::new(),
            dom_operations: Vec::new(),
            dom_node_objects: HashMap::new(),
            dom_node_aliases: HashMap::new(),
            dom_pending_ids: HashMap::new(),
            dom_pending_parents: HashMap::new(),
            dom_document_root: None,
            dom_attributes: HashMap::new(),
            dom_checked: HashMap::new(),
            dom_changed_checks: std::collections::HashSet::new(),
            dom_text_selections: HashMap::new(),
            dom_class_lists: HashMap::new(),
            dom_node_lists: HashMap::new(),
            dom_html_collections: HashMap::new(),
            dom_tag_collections: HashMap::new(),
            dom_query_lists: HashMap::new(),
            dom_styles: HashMap::new(),
            canvas_surfaces: HashMap::new(),
            canvas_contexts: HashMap::new(),
            canvas_dirty: false,
            dom_scroll_tops: HashMap::new(),
            dom_scroll_limits: HashMap::new(),
            dom_scroll_limits_known: false,
            scroll_dirty: false,
            dom_children: HashMap::new(),
            dom_text_nodes: std::collections::HashSet::new(),
            dom_comment_nodes: std::collections::HashSet::new(),
            dom_tags: HashMap::new(),
            dom_namespaces: HashMap::new(),
            dom_attached: std::collections::HashSet::new(),
            next_virtual_dom_node: 1,
            dom_click_listeners: HashMap::new(),
            dom_click_capture_listeners: HashMap::new(),
            dom_onclick: HashMap::new(),
            dom_onclick_registration: HashMap::new(),
            dom_typed_listeners: HashMap::new(),
            dom_listener_options: HashMap::new(),
            next_listener_registration_id: 1,
            event_listener_errors: Vec::new(),
            console_records: VecDeque::new(),
            event_paths: HashMap::new(),
            dom_dispatch_depth: 0,
            dom_programmatic_click_depth: 0,
            dom_focused_node: None,
            dom_focus_dirty: false,
            dom_focus_depth: 0,
            dom_document: None,
            lifecycle_listeners: HashMap::new(),
            lifecycle_listener_options: HashMap::new(),
            lifecycle_property_registration: HashMap::new(),
            abort_deadlines: Vec::new(),
            abort_followers: HashMap::new(),
            timers: Vec::new(),
            next_timer_id: 1,
            microtasks: VecDeque::new(),
            observers: Vec::new(),
            inert: inert::State::default(),
            microtasks_scheduled: 0,
            text_requests: VecDeque::new(),
            text_callbacks: HashMap::new(),
            text_request_signals: HashMap::new(),
            header_values: HashMap::new(),
            template_sites: HashMap::new(),
            boxed_values: HashMap::new(),
            url_params: HashMap::new(),
            buffers: buffers::State::default(),
            generators: HashMap::new(),
            async_generator_factory: JsValue::Undefined,
            async_from_sync: JsValue::Undefined,
            collections: collections::State::default(),
            symbol_registry: HashMap::new(),
            next_symbol_id: 16,
            next_text_request_id: 1,
        };

        runtime.install_global_binding(
            "this",
            JsValue::Object(global_object),
            false,
            VariableKind::Const,
        );
        // Expose the real Window identity via globalThis in classic scripts.
        // A Window property (not a lexical binding) permits local shadowing.
        runtime
            .object_mut(global_object)
            .expect("global Window exists")
            .properties
            .insert("globalThis".into(), JsValue::Object(global_object));
        runtime
            .install_error_constructor("Error", BuiltinFunction::Error, error_prototype)
            .expect("built-in Error constructor must fit initial runtime budgets");
        runtime
            .install_error_constructor(
                "TypeError",
                BuiltinFunction::TypeError,
                type_error_prototype,
            )
            .expect("built-in TypeError constructor must fit initial runtime budgets");
        let event_ctor = runtime
            .allocate_lifecycle_method("Event", BuiltinFunction::DomEventConstructor)
            .expect("Event constructor fits VM initial budget");
        runtime
            .object_mut(event_ctor)
            .expect("Event constructor exists")
            .properties
            .extend([
                ("NONE".into(), JsValue::Number(0.0)),
                ("CAPTURING_PHASE".into(), JsValue::Number(1.0)),
                ("AT_TARGET".into(), JsValue::Number(2.0)),
                ("BUBBLING_PHASE".into(), JsValue::Number(3.0)),
            ]);
        runtime.install_global_binding(
            "Event",
            JsValue::Object(event_ctor),
            false,
            VariableKind::Const,
        );
        let event_prototype = runtime
            .allocate_object(
                ObjectKind::Ordinary,
                Some(object_prototype),
                HashMap::from([("constructor".into(), JsValue::Object(event_ctor))]),
            )
            .expect("Event.prototype fits initial VM budget");
        runtime
            .object_mut(event_ctor)
            .expect("Event constructor exists")
            .properties
            .insert("prototype".into(), JsValue::Object(event_prototype));
        // A single owned EventTarget prototype is shared by custom targets,
        // window/document, Elements and AbortSignal. The original VM still
        // owns dispatch and callback metadata; no browser engine is embedded.
        let function_call = runtime
            .allocate_lifecycle_method("call", BuiltinFunction::FunctionCall)
            .expect("Function.prototype.call fits VM initial budget");
        runtime
            .object_mut(function_prototype)
            .expect("original Function prototype exists")
            .properties
            .insert("call".into(), JsValue::Object(function_call));
        let function_apply = runtime
            .allocate_lifecycle_method("apply", BuiltinFunction::FunctionApply)
            .expect("Function.prototype.apply fits VM initial budget");
        runtime
            .object_mut(function_apply)
            .expect("Function.prototype.apply exists")
            .properties
            .insert("length".into(), JsValue::Number(2.0));
        runtime
            .object_mut(function_prototype)
            .expect("original Function prototype exists")
            .properties
            .insert("apply".into(), JsValue::Object(function_apply));
        let function_bind = runtime
            .allocate_lifecycle_method("bind", BuiltinFunction::FunctionBind)
            .expect("Function.prototype.bind fits VM initial budget");
        runtime
            .object_mut(function_bind)
            .expect("Function.prototype.bind exists")
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        runtime
            .object_mut(function_prototype)
            .expect("original Function prototype exists")
            .properties
            .insert("bind".into(), JsValue::Object(function_bind));
        let target_constructor = runtime
            .allocate_lifecycle_method("EventTarget", BuiltinFunction::EventTargetConstructor)
            .expect("EventTarget constructor fits VM initial budget");
        let target_add = runtime
            .allocate_lifecycle_method(
                "addEventListener",
                BuiltinFunction::LifecycleAddEventListener,
            )
            .expect("EventTarget.addEventListener fits VM initial budget");
        let target_remove = runtime
            .allocate_lifecycle_method(
                "removeEventListener",
                BuiltinFunction::LifecycleRemoveEventListener,
            )
            .expect("EventTarget.removeEventListener fits VM initial budget");
        let target_dispatch = runtime
            .allocate_lifecycle_method("dispatchEvent", BuiltinFunction::LifecycleDispatchEvent)
            .expect("EventTarget.dispatchEvent fits VM initial budget");
        runtime
            .object_mut(target_dispatch)
            .expect("EventTarget.dispatchEvent function is valid")
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        runtime
            .object_mut(target_constructor)
            .expect("EventTarget constructor is valid")
            .properties
            .extend([
                ("prototype".into(), JsValue::Object(event_target_prototype)),
                ("length".into(), JsValue::Number(0.0)),
            ]);
        runtime
            .object_mut(event_target_prototype)
            .expect("EventTarget prototype is valid")
            .properties
            .extend([
                ("constructor".into(), JsValue::Object(target_constructor)),
                ("addEventListener".into(), JsValue::Object(target_add)),
                ("removeEventListener".into(), JsValue::Object(target_remove)),
                ("dispatchEvent".into(), JsValue::Object(target_dispatch)),
            ]);
        runtime.install_global_binding(
            "EventTarget",
            JsValue::Object(target_constructor),
            false,
            VariableKind::Const,
        );
        runtime
            .install_node_interfaces()
            .expect("DOM node interfaces fit the initial VM budget");
        runtime
            .install_observer()
            .expect("MutationObserver fits the initial VM budget");
        runtime
            .install_tree_walker()
            .expect("TreeWalker fits the initial VM budget");
        let custom_event_ctor = runtime
            .allocate_lifecycle_method("CustomEvent", BuiltinFunction::DomCustomEventConstructor)
            .expect("CustomEvent constructor fits VM budget");
        let custom_event_prototype = runtime
            .allocate_object(
                ObjectKind::Ordinary,
                Some(event_prototype),
                HashMap::from([("constructor".into(), JsValue::Object(custom_event_ctor))]),
            )
            .expect("CustomEvent.prototype fits VM budget");
        runtime
            .object_mut(custom_event_ctor)
            .expect("CustomEvent constructor exists")
            .properties
            .insert("prototype".into(), JsValue::Object(custom_event_prototype));
        runtime.install_global_binding(
            "CustomEvent",
            JsValue::Object(custom_event_ctor),
            false,
            VariableKind::Const,
        );
        runtime
            .install_mouse_event_constructor(event_prototype)
            .expect("MouseEvent fits the initial VM budget");
        runtime
            .install_error_constructor(
                "ReferenceError",
                BuiltinFunction::ReferenceError,
                reference_error_prototype,
            )
            .expect("built-in ReferenceError constructor must fit initial runtime budgets");
        runtime
            .install_error_constructor(
                "SyntaxError",
                BuiltinFunction::SyntaxError,
                syntax_error_prototype,
            )
            .expect("built-in SyntaxError constructor must fit VM budgets");
        runtime
            .install_error_constructor(
                "RangeError",
                BuiltinFunction::RangeError,
                range_error_prototype,
            )
            .expect("built-in RangeError constructor must fit VM budgets");
        let abort_ctor = runtime
            .allocate_lifecycle_method(
                "AbortController",
                BuiltinFunction::AbortControllerConstructor,
            )
            .expect("AbortController constructor fits VM initial budget");
        runtime.install_global_binding(
            "AbortController",
            JsValue::Object(abort_ctor),
            false,
            VariableKind::Const,
        );
        let signal_ctor = runtime
            .allocate_lifecycle_method("AbortSignal", BuiltinFunction::AbortSignalConstructor)
            .expect("AbortSignal function fits VM initial budget");
        let static_abort = runtime
            .allocate_lifecycle_method("abort", BuiltinFunction::AbortSignalAbortStatic)
            .expect("AbortSignal.abort function fits VM initial budget");
        let static_timeout = runtime
            .allocate_lifecycle_method("timeout", BuiltinFunction::AbortSignalTimeoutStatic)
            .expect("AbortSignal.timeout function fits VM initial budget");
        let static_any = runtime
            .allocate_lifecycle_method("any", BuiltinFunction::AbortSignalAnyStatic)
            .expect("AbortSignal.any function fits VM initial budget");
        runtime
            .object_mut(signal_ctor)
            .expect("AbortSignal function is valid")
            .properties
            .extend([
                ("abort".into(), JsValue::Object(static_abort)),
                ("timeout".into(), JsValue::Object(static_timeout)),
                ("any".into(), JsValue::Object(static_any)),
            ]);
        runtime.install_global_binding(
            "AbortSignal",
            JsValue::Object(signal_ctor),
            false,
            VariableKind::Const,
        );
        let dom_exception_to_string = runtime
            .allocate_lifecycle_method("toString", BuiltinFunction::DomExceptionToString)
            .expect("DOMException.toString function fits VM initial budget");
        let dom_exception_proto = runtime
            .allocate_object(
                ObjectKind::Ordinary,
                Some(error_prototype),
                HashMap::from([
                    ("name".into(), JsValue::String("Error".into())),
                    ("message".into(), JsValue::String(String::new())),
                    ("code".into(), JsValue::Number(0.0)),
                    ("toString".into(), JsValue::Object(dom_exception_to_string)),
                ]),
            )
            .expect("DOMException prototype fits VM initial budget");
        runtime
            .install_error_constructor(
                "DOMException",
                BuiltinFunction::DomExceptionConstructor,
                dom_exception_proto,
            )
            .expect("DOMException constructor fits VM initial budget");
        runtime
            .install_standard_primitives()
            .expect("standard primitive builtins must fit initial VM budgets");
        runtime.install_library().expect("bounded standard library");
        runtime.install_proxy().expect("proxy constructor");
        runtime
            .install_dynamic_builtins()
            .expect("dynamic builtins must fit initial VM budgets");
        // Keep console output in a bounded page-local diagnostic queue.
        // Web content is not printed to the application process or the network.
        let mut console_methods = HashMap::new();
        for (index, name) in ["log", "info", "warn", "error", "debug"]
            .into_iter()
            .enumerate()
        {
            let function = runtime
                .allocate_lifecycle_method(name, BuiltinFunction::Console(index))
                .expect("console method fits VM initial budget");
            console_methods.insert(name.into(), JsValue::Object(function));
        }
        let console = runtime
            .allocate_object(
                ObjectKind::Ordinary,
                Some(object_prototype),
                console_methods,
            )
            .expect("console object fits VM initial budget");
        runtime.install_global_binding(
            "console",
            JsValue::Object(console),
            false,
            VariableKind::Const,
        );
        // Promise reactions use the original FIFO microtask queue.
        let microtask = runtime
            .allocate_lifecycle_method("queueMicrotask", BuiltinFunction::QueueMicrotask)
            .expect("built-in microtask function must fit runtime budgets");
        runtime.install_global_binding(
            "queueMicrotask",
            JsValue::Object(microtask),
            false,
            VariableKind::Const,
        );
        runtime
            .install_collections()
            .expect("native collections fit the initial VM budget");
        runtime
            .install_urls()
            .expect("URL methods fit the initial VM budget");
        runtime
            .install_buffers()
            .expect("buffer methods fit the initial VM budget");
        runtime
            .install_json_methods()
            .expect("built-in JSON methods must fit runtime budgets");
        runtime
            .eval_script(include_str!("async_promise.js"))
            .expect("bundled Promise bootstrap must compile and run");
        runtime.async_generator_factory = runtime
            .eval_script(include_str!("async_generator.js"))
            .expect("async generator wrapper");
        runtime.async_from_sync = runtime.eval_script(
            "(function(P) {return function(r){var done = !!r.done; return P.resolve(r.value).then(function(value){return {done:done,value:value};});};})(Promise)"
        ).expect("async-from-sync iterator adapter");
        runtime.imports.factory=Some(runtime.eval_script("(function(P){return function(){let pair={};pair.promise=new P(function(resolve,reject){pair.resolve=resolve;pair.reject=reject});return pair}})(Promise)").expect("module promise capability"));

        runtime
    }
}

impl JsRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_instruction_budget(instruction_budget: usize) -> Self {
        Self {
            instruction_budget,
            ..Self::default()
        }
    }

    /// Start a page clock at the host's document-load boundary, before scripts run.
    /// The paired wall-clock value is exposed as timeOrigin; elapsed time uses
    /// the monotonic instant so subsequent wall-clock corrections do not affect it.
    pub fn with_instruction_budget_and_time_origin(
        instruction_budget: usize,
        origin: Instant,
        wall_origin: SystemTime,
    ) -> Self {
        Self {
            instruction_budget,
            performance_origin: origin,
            performance_time_origin_ms: wall_origin
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64()
                * 1000.0,
            ..Self::default()
        }
    }

    /// Supply the document transport's header and EOF observations before
    /// installing the DOM. File, data and in-memory pages retain zeroes.
    pub fn set_document_response_timing(
        &mut self,
        headers_received: Instant,
        body_finished: Instant,
    ) {
        if headers_received < self.performance_origin || body_finished < headers_received {
            return;
        }
        let timestamp = |instant: Instant| {
            let elapsed = instant.duration_since(self.performance_origin);
            (self.performance_time_origin_ms + elapsed.as_secs_f64() * 1000.0).floor()
        };
        self.response_start_ms = timestamp(headers_received);
        self.response_end_ms = timestamp(body_finished);
    }

    fn install_navigation_timing(&mut self, performance: ObjectId) -> Result<(), JsError> {
        let timing = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                (
                    "navigationStart".into(),
                    JsValue::Number(self.performance_time_origin_ms.floor()),
                ),
                (
                    "responseStart".into(),
                    JsValue::Number(self.response_start_ms),
                ),
                ("responseEnd".into(), JsValue::Number(self.response_end_ms)),
            ]),
        )?;
        self.object_mut(performance)?
            .properties
            .insert("timing".into(), JsValue::Object(timing));
        for (id, name) in [
            (performance, "timing"),
            (timing, "navigationStart"),
            (timing, "responseStart"),
            (timing, "responseEnd"),
        ] {
            self.set_property_attributes(
                id,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    writable: false,
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }

    /// Expose the loaded HTTP(S) page URL without simulating navigation.
    pub fn set_page_location(&mut self, page_url: Option<&str>) -> Result<(), JsError> {
        let href = page_url
            .filter(|s| s.len() <= 8192 && (s.starts_with("http://") || s.starts_with("https://")))
            .unwrap_or("about:blank");
        let mut values = HashMap::from([
            ("href".into(), JsValue::String(href.into())),
            ("protocol".into(), JsValue::String("about:".into())),
            ("host".into(), JsValue::String(String::new())),
            ("hostname".into(), JsValue::String(String::new())),
            ("port".into(), JsValue::String(String::new())),
            ("origin".into(), JsValue::String("null".into())),
            ("pathname".into(), JsValue::String("blank".into())),
            ("search".into(), JsValue::String(String::new())),
            ("hash".into(), JsValue::String(String::new())),
        ]);
        if let Some((scheme, rest)) = href.split_once("://") {
            let at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let host = rest[..at].to_ascii_lowercase();
            let (hostname, port) = if host.starts_with('[') {
                let end = host.find(']').unwrap_or(host.len().saturating_sub(1));
                (
                    host[..=end].to_owned(),
                    host[end + 1..].strip_prefix(':').unwrap_or("").to_owned(),
                )
            } else if let Some((name, port)) = host.rsplit_once(':') {
                (name.to_owned(), port.to_owned())
            } else {
                (host.clone(), String::new())
            };
            let rest = &rest[at..];
            let (rest, hash) = rest
                .split_once('#')
                .map_or((rest, String::new()), |(a, b)| (a, format!("#{b}")));
            let (path, search) = rest
                .split_once('?')
                .map_or((rest, String::new()), |(a, b)| (a, format!("?{b}")));
            for (name, value) in [
                ("protocol", format!("{scheme}:")),
                ("host", host.clone()),
                ("hostname", hostname),
                ("port", port),
                ("origin", format!("{scheme}://{host}")),
                ("pathname", if path.is_empty() { "/" } else { path }.into()),
                ("search", search),
                ("hash", hash),
            ] {
                values.insert(name.into(), JsValue::String(value));
            }
        }
        let location = match self.global("location").cloned() {
            Some(JsValue::Object(id)) => id,
            _ => return Err(JsError::type_error("location is not initialized")),
        };
        self.object_mut(location)?.properties = values;
        if let Some(document) = self.dom_document {
            for name in ["URL", "documentURI", "baseURI"] {
                self.object_mut(document)?
                    .properties
                    .insert(name.into(), JsValue::String(href.into()));
            }
        }
        Ok(())
    }

    /// Install a deliberately minimal document host object. DOM identities are
    /// detached snapshots, never borrowed pointers into the live tree.
    pub fn install_dom_snapshot(
        &mut self,
        elements: impl IntoIterator<Item = DomElementSnapshot>,
    ) -> Result<(), JsError> {
        self.dom_ids.clear();
        self.dom_text.clear();
        self.dom_mutations.clear();
        self.dom_operations.clear();
        self.dom_node_objects.clear();
        self.dom_node_aliases.clear();
        self.dom_pending_ids.clear();
        self.dom_pending_parents.clear();
        self.dom_document_root = None;
        self.dom_attributes.clear();
        self.dom_checked.clear();
        self.dom_changed_checks.clear();
        self.dom_class_lists.clear();
        self.dom_node_lists.clear();
        self.dom_html_collections.clear();
        self.dom_tag_collections.clear();
        self.dom_query_lists.clear();
        self.dom_styles.clear();
        self.canvas_surfaces.clear();
        self.canvas_contexts.clear();
        self.canvas_dirty = false;
        self.dom_children.clear();
        self.dom_text_nodes.clear();
        self.dom_comment_nodes.clear();
        self.dom_tags.clear();
        self.dom_namespaces.clear();
        self.dom_attached.clear();
        self.next_virtual_dom_node = 1;
        self.dom_click_listeners.clear();
        self.dom_click_capture_listeners.clear();
        self.dom_onclick.clear();
        self.dom_onclick_registration.clear();
        self.dom_typed_listeners.clear();
        self.dom_listener_options.clear();
        self.next_listener_registration_id = 1;
        self.event_listener_errors.clear();
        self.console_records.clear();
        self.event_paths.clear();
        self.dom_dispatch_depth = 0;
        self.dom_programmatic_click_depth = 0;
        self.dom_focused_node = None;
        self.dom_focus_dirty = false;
        self.dom_focus_depth = 0;
        self.lifecycle_listeners.clear();
        self.lifecycle_listener_options.clear();
        self.lifecycle_property_registration.clear();
        self.abort_deadlines.clear();
        self.abort_followers.clear();
        self.timers.clear();
        self.next_timer_id = 1;
        self.microtasks.clear();
        self.observers.clear();
        self.microtasks_scheduled = 0;
        self.text_requests.clear();
        self.text_callbacks.clear();
        self.text_request_signals.clear();
        self.header_values.clear();
        self.next_text_request_id = 1;
        for element in elements.into_iter().take(4096) {
            self.dom_ids.entry(element.id).or_insert(element.node);
            self.dom_text.insert(element.node, element.text_content);
            self.dom_attached.insert(element.node);
        }
        let function = self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.object_prototype),
            HashMap::from([
                ("name".to_owned(), JsValue::String("getElementById".into())),
                ("length".to_owned(), JsValue::Number(1.0)),
            ]),
            Some(FunctionObject {
                implementation: FunctionImplementation::Builtin(BuiltinFunction::DomGetElementById),
            }),
        )?;
        let get_by_tag = self.allocate_lifecycle_method(
            "getElementsByTagName",
            BuiltinFunction::DomGetElementsByTagName,
        )?;
        self.object_mut(get_by_tag)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let query =
            self.allocate_lifecycle_method("querySelector", BuiltinFunction::DomQuerySelector)?;
        let query_all = self
            .allocate_lifecycle_method("querySelectorAll", BuiltinFunction::DomQuerySelectorAll)?;
        self.object_mut(query)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        self.object_mut(query_all)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let create =
            self.allocate_lifecycle_method("createElement", BuiltinFunction::DomCreateElement)?;
        let create_ns =
            self.allocate_lifecycle_method("createElementNS", BuiltinFunction::DomCreateElementNS)?;
        self.object_mut(create_ns)?
            .properties
            .insert("length".into(), JsValue::Number(2.0));
        let create_event =
            self.allocate_lifecycle_method("createEvent", BuiltinFunction::DomCreateEvent)?;
        let create_text =
            self.allocate_lifecycle_method("createTextNode", BuiltinFunction::DomCreateTextNode)?;
        let add_listener = self.allocate_lifecycle_method(
            "addEventListener",
            BuiltinFunction::LifecycleAddEventListener,
        )?;
        let remove_listener = self.allocate_lifecycle_method(
            "removeEventListener",
            BuiltinFunction::LifecycleRemoveEventListener,
        )?;
        let dispatch_listener = self
            .allocate_lifecycle_method("dispatchEvent", BuiltinFunction::LifecycleDispatchEvent)?;
        let document = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.node_interface_prototype("Document")?),
            HashMap::from([
                ("nodeType".into(), JsValue::Number(9.0)),
                ("nodeName".into(), JsValue::String("#document".into())),
                ("ownerDocument".into(), JsValue::Null),
                ("parentNode".into(), JsValue::Null),
                ("isConnected".into(), JsValue::Boolean(true)),
                ("getElementById".into(), JsValue::Object(function)),
                ("getElementsByTagName".into(), JsValue::Object(get_by_tag)),
                ("querySelector".into(), JsValue::Object(query)),
                ("querySelectorAll".into(), JsValue::Object(query_all)),
                ("createElement".into(), JsValue::Object(create)),
                ("createElementNS".into(), JsValue::Object(create_ns)),
                ("createTextNode".into(), JsValue::Object(create_text)),
                ("createEvent".into(), JsValue::Object(create_event)),
                ("dispatchEvent".into(), JsValue::Object(dispatch_listener)),
                ("body".into(), JsValue::Null),
                ("head".into(), JsValue::Null),
                ("cookie".into(), JsValue::String(String::new())),
                ("documentElement".into(), JsValue::Null),
                ("activeElement".into(), JsValue::Null),
                ("addEventListener".into(), JsValue::Object(add_listener)),
                (
                    "removeEventListener".into(),
                    JsValue::Object(remove_listener),
                ),
                ("readyState".into(), JsValue::String("loading".into())),
                ("onreadystatechange".into(), JsValue::Null),
            ]),
        )?;
        self.dom_document = Some(document);
        self.install_document_implementation(document)?;
        // Share one original Location object between window and document.
        // Navigation setters reject until the host can perform real navigation.
        let location = self.allocate_object(
            ObjectKind::Location,
            Some(self.object_prototype),
            HashMap::new(),
        )?;
        self.install_global_binding(
            "location",
            JsValue::Object(location),
            false,
            VariableKind::Const,
        );
        self.object_mut(document)?
            .properties
            .insert("location".into(), JsValue::Object(location));
        self.set_page_location(None)?;
        // The navigator only advertises implemented capabilities. Cookies
        // are deliberately disabled by op_net, and unsupported APIs remain
        // absent so feature detection does not promise fake browser behavior.
        let language = "en-US";
        let languages = self.js_array_from_values(vec![JsValue::String(language.into())])?;
        let cores = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(64);
        let navigator = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                (
                    "userAgent".into(),
                    JsValue::String("OPBrowser/0.1 (Windows)".into()),
                ),
                ("appName".into(), JsValue::String("OPBrowser".into())),
                ("appVersion".into(), JsValue::String("0.1".into())),
                ("platform".into(), JsValue::String("Win32".into())),
                ("language".into(), JsValue::String(language.into())),
                ("languages".into(), languages),
                ("vendor".into(), JsValue::String(String::new())),
                ("cookieEnabled".into(), JsValue::Boolean(false)),
                ("hardwareConcurrency".into(), JsValue::Number(cores as f64)),
            ]),
        )?;
        self.install_global_binding(
            "navigator",
            JsValue::Object(navigator),
            false,
            VariableKind::Const,
        );
        // Image() creates a real detached img node in the browser-owned DOM.
        // Network completion and image load/error events are not simulated.
        let image = self.allocate_lifecycle_method("Image", BuiltinFunction::ImageConstructor)?;
        self.object_mut(image)?
            .properties
            .insert("length".into(), JsValue::Number(2.0));
        self.install_global_binding("Image", JsValue::Object(image), false, VariableKind::Const);
        self.object_mut(self.global_object)?
            .properties
            .insert("addEventListener".into(), JsValue::Object(add_listener));
        self.object_mut(self.global_object)?.properties.insert(
            "removeEventListener".into(),
            JsValue::Object(remove_listener),
        );
        self.object_mut(self.global_object)?
            .properties
            .insert("dispatchEvent".into(), JsValue::Object(dispatch_listener));
        self.object_mut(self.global_object)?
            .properties
            .insert("onload".into(), JsValue::Null);
        self.install_global_binding(
            "window",
            JsValue::Object(self.global_object),
            false,
            VariableKind::Const,
        );
        self.install_global_binding(
            "self",
            JsValue::Object(self.global_object),
            false,
            VariableKind::Const,
        );
        self.install_global_binding(
            "document",
            JsValue::Object(document),
            false,
            VariableKind::Const,
        );
        let now = self.allocate_lifecycle_method("now", BuiltinFunction::PerformanceNow)?;
        self.object_mut(now)?
            .properties
            .insert("length".into(), JsValue::Number(0.0));
        let performance = self.allocate_object(
            ObjectKind::Performance,
            Some(self.object_prototype),
            HashMap::from([
                ("now".into(), JsValue::Object(now)),
                (
                    "timeOrigin".into(),
                    JsValue::Number(self.performance_time_origin_ms),
                ),
            ]),
        )?;
        self.install_navigation_timing(performance)?;
        self.install_global_binding(
            "performance",
            JsValue::Object(performance),
            false,
            VariableKind::Const,
        );
        for (name, builtin) in [
            (
                "requestAnimationFrame",
                BuiltinFunction::RequestAnimationFrame,
            ),
            (
                "cancelAnimationFrame",
                BuiltinFunction::CancelAnimationFrame,
            ),
        ] {
            let function = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(function)?
                .properties
                .insert("length".into(), JsValue::Number(1.0));
            // A wrapper installed on window must also be seen by bare calls.
            self.install_global_binding(name, JsValue::Object(function), true, VariableKind::Var);
        }
        for (name, builtin) in [
            ("setTimeout", BuiltinFunction::SetTimeout),
            ("clearTimeout", BuiltinFunction::ClearTimeout),
            ("setInterval", BuiltinFunction::SetInterval),
            ("clearInterval", BuiltinFunction::ClearInterval),
            ("opFetchText", BuiltinFunction::OpFetchText),
        ] {
            let function = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(self.global_object)?
                .properties
                .insert(name.into(), JsValue::Object(function));
            self.install_global_binding(
                name,
                JsValue::Object(function),
                false,
                VariableKind::Const,
            );
        }
        let headers_ctor =
            self.allocate_lifecycle_method("Headers", BuiltinFunction::HeadersConstructor)?;
        self.install_global_binding(
            "Headers",
            JsValue::Object(headers_ctor),
            false,
            VariableKind::Const,
        );
        // Standards-shaped host facade; no networking work is done in JS.
        self.eval_script(include_str!("async_fetch.js"))?;
        self.eval_script(include_str!("xhr.js"))?;
        self.eval_script(include_str!("window_message.js"))?;
        Ok(())
    }
    /// Drain only requests, never JS closures, to the network dispatcher.
    pub fn take_text_requests(&mut self) -> Vec<TextRequest> {
        self.text_requests.drain(..).collect()
    }

    pub fn has_text_requests(&self) -> bool {
        !self.text_requests.is_empty()
    }

    /// Execute the callback on the page-owning worker after a validated
    /// network completion. Failed callbacks do not stop other tasks.
    pub fn complete_text_request(&mut self, id: u32, result: Result<String, String>) -> bool {
        self.complete_text_response_request(
            id,
            result.map(|text| TextResponse {
                text,
                address: String::new(),
                status: 200,
                status_text: "OK".into(),
                headers: Vec::new(),
                redirected: false,
            }),
        )
    }

    pub fn complete_text_response_request(
        &mut self,
        id: u32,
        result: Result<TextResponse, String>,
    ) -> bool {
        self.text_request_signals.remove(&id);
        let Some(callback) = self.text_callbacks.remove(&id) else {
            return false;
        };
        let arguments = match result {
            Ok(response) => match self.build_response_metadata(&response) {
                Ok(metadata) => vec![
                    JsValue::String(response.text),
                    JsValue::Null,
                    JsValue::Object(metadata),
                ],
                Err(_) => vec![
                    JsValue::Null,
                    JsValue::String("response metadata budget exceeded".into()),
                    JsValue::Null,
                ],
            },
            Err(error) => vec![JsValue::Null, JsValue::String(error), JsValue::Null],
        };
        let mut steps = 0;
        let failed = !matches!(
            self.call_value(
                callback,
                JsValue::Object(self.global_object),
                arguments,
                &mut steps,
                0,
            ),
            Ok(CallOutcome::Value(_))
        );
        self.drain_microtasks();
        failed
    }

    fn build_response_metadata(&mut self, response: &TextResponse) -> Result<ObjectId, JsError> {
        let headers = self.make_headers(response.headers.iter().cloned().collect())?;
        self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("status".into(), JsValue::Number(f64::from(response.status))),
                (
                    "statusText".into(),
                    JsValue::String(response.status_text.clone()),
                ),
                ("url".into(), JsValue::String(response.address.clone())),
                ("redirected".into(), JsValue::Boolean(response.redirected)),
                ("headers".into(), JsValue::Object(headers)),
            ]),
        )
    }

    fn install_date_primitives(&mut self) -> Result<(), JsError> {
        let constructor =
            self.allocate_lifecycle_method("Date", BuiltinFunction::DateConstructor)?;
        self.object_mut(constructor)?
            .properties
            .insert("length".into(), JsValue::Number(7.0));
        let prototype = self.allocate_object(
            ObjectKind::Date,
            Some(self.object_prototype),
            HashMap::from([("constructor".into(), JsValue::Object(constructor))]),
        )?;
        self.boxed_values
            .insert(prototype, JsValue::Number(f64::NAN));
        for (name, builtin, length) in [
            ("getTime", BuiltinFunction::DateGetTime, 0.0),
            ("valueOf", BuiltinFunction::DateGetTime, 0.0),
            ("toISOString", BuiltinFunction::DateToISOString, 0.0),
            ("toUTCString", BuiltinFunction::DateToUTCString, 0.0),
            ("toString", BuiltinFunction::DateToUTCString, 0.0),
            ("getUTCFullYear", BuiltinFunction::DateUtcField(0), 0.0),
            ("getUTCMonth", BuiltinFunction::DateUtcField(1), 0.0),
            ("getUTCDate", BuiltinFunction::DateUtcField(2), 0.0),
            ("getUTCHours", BuiltinFunction::DateUtcField(3), 0.0),
            ("getUTCMinutes", BuiltinFunction::DateUtcField(4), 0.0),
            ("getUTCSeconds", BuiltinFunction::DateUtcField(5), 0.0),
            ("getUTCMilliseconds", BuiltinFunction::DateUtcField(6), 0.0),
            ("getFullYear", BuiltinFunction::DateUtcField(0), 0.0),
            ("getMonth", BuiltinFunction::DateUtcField(1), 0.0),
            ("getDate", BuiltinFunction::DateUtcField(2), 0.0),
            ("getHours", BuiltinFunction::DateUtcField(3), 0.0),
            ("getMinutes", BuiltinFunction::DateUtcField(4), 0.0),
            ("getSeconds", BuiltinFunction::DateUtcField(5), 0.0),
            ("getMilliseconds", BuiltinFunction::DateUtcField(6), 0.0),
            ("getDay", BuiltinFunction::DateWeekday, 0.0),
            ("getUTCDay", BuiltinFunction::DateWeekday, 0.0),
            (
                "getTimezoneOffset",
                BuiltinFunction::DateTimezoneOffset,
                0.0,
            ),
            ("setTime", BuiltinFunction::DateSetTime, 1.0),
            ("setFullYear", BuiltinFunction::DateSetField(0), 3.0),
            ("setUTCFullYear", BuiltinFunction::DateSetField(0), 3.0),
            ("setMonth", BuiltinFunction::DateSetField(1), 2.0),
            ("setUTCMonth", BuiltinFunction::DateSetField(1), 2.0),
            ("setDate", BuiltinFunction::DateSetField(2), 1.0),
            ("setUTCDate", BuiltinFunction::DateSetField(2), 1.0),
            ("setHours", BuiltinFunction::DateSetField(3), 4.0),
            ("setUTCHours", BuiltinFunction::DateSetField(3), 4.0),
            ("setMinutes", BuiltinFunction::DateSetField(4), 3.0),
            ("setUTCMinutes", BuiltinFunction::DateSetField(4), 3.0),
            ("setSeconds", BuiltinFunction::DateSetField(5), 2.0),
            ("setUTCSeconds", BuiltinFunction::DateSetField(5), 2.0),
            ("setMilliseconds", BuiltinFunction::DateSetField(6), 1.0),
            ("setUTCMilliseconds", BuiltinFunction::DateSetField(6), 1.0),
        ] {
            let method = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            self.object_mut(prototype)?
                .properties
                .insert(name.into(), JsValue::Object(method));
        }
        self.object_mut(constructor)?
            .properties
            .insert("prototype".into(), JsValue::Object(prototype));
        for (name, builtin, length) in [
            ("now", BuiltinFunction::DateNow, 0.0),
            ("parse", BuiltinFunction::DateParse, 1.0),
            ("UTC", BuiltinFunction::DateUtc, 7.0),
        ] {
            let method = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            self.object_mut(constructor)?
                .properties
                .insert(name.into(), JsValue::Object(method));
        }
        self.install_global_binding(
            "Date",
            JsValue::Object(constructor),
            true,
            VariableKind::Var,
        );
        Ok(())
    }

    fn date_milliseconds(&self, receiver: &JsValue) -> Result<f64, JsError> {
        let JsValue::Object(id) = receiver else {
            return Err(JsError::type_error("Date method requires Date receiver"));
        };
        if self.object(*id)?.kind != ObjectKind::Date {
            return Err(JsError::type_error("Date method requires Date receiver"));
        }
        match self.boxed_values.get(id) {
            Some(JsValue::Number(ms)) => Ok(*ms),
            _ => Err(JsError::type_error("invalid Date backing value")),
        }
    }

    fn date_constructor_milliseconds(&self, arguments: &[JsValue]) -> f64 {
        match arguments {
            [] => Self::epoch_milliseconds(),
            [JsValue::String(text)] => crate::date::parse_iso(text),
            [JsValue::Object(id)] if self.object(*id).is_ok_and(|o| o.kind == ObjectKind::Date) => {
                match self.boxed_values.get(id) {
                    Some(JsValue::Number(ms)) => *ms,
                    _ => f64::NAN,
                }
            }
            [single] => crate::date::clip(single.to_number()),
            multiple => Self::date_fields_from_arguments(multiple),
        }
    }

    fn date_fields_from_arguments(arguments: &[JsValue]) -> f64 {
        let mut fields = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        for (field, value) in fields.iter_mut().zip(arguments.iter()) {
            *field = value.to_number();
        }
        crate::date::from_fields(fields, true)
    }

    fn epoch_milliseconds() -> f64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or_else(
            |err| -(err.duration().as_millis() as f64),
            |duration| duration.as_millis() as f64,
        )
    }

    fn install_standard_primitives(&mut self) -> Result<(), JsError> {
        let value_of =
            self.allocate_lifecycle_method("valueOf", BuiltinFunction::ObjectPrototypeValueOf)?;
        let to_string =
            self.allocate_lifecycle_method("toString", BuiltinFunction::ObjectPrototypeToString)?;
        let has_own = self
            .allocate_lifecycle_method("hasOwnProperty", BuiltinFunction::ObjectHasOwnProperty)?;
        self.object_mut(has_own)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        self.object_mut(self.object_prototype)?.properties.extend([
            ("hasOwnProperty".into(), JsValue::Object(has_own)),
            ("valueOf".into(), JsValue::Object(value_of)),
            ("toString".into(), JsValue::Object(to_string)),
        ]);
        self.set_property_attributes(
            self.object_prototype,
            PropertyKey::Name("hasOwnProperty".into()),
            PropertyAttributes {
                enumerable: false,
                ..Default::default()
            },
        )?;
        for (name, builtin, length) in [
            ("includes", BuiltinFunction::ArrayIncludes, 1.0),
            ("indexOf", BuiltinFunction::ArrayIndexOf, 1.0),
            ("slice", BuiltinFunction::ArraySlice, 2.0),
            ("splice", BuiltinFunction::ArraySplice, 2.0),
            ("concat", BuiltinFunction::ArrayConcat, 1.0),
            ("forEach", BuiltinFunction::ArrayForEach, 1.0),
            ("map", BuiltinFunction::ArrayMap, 1.0),
            ("filter", BuiltinFunction::ArrayFilter, 1.0),
            ("sort", BuiltinFunction::ArraySort, 1.0),
            ("push", BuiltinFunction::ArrayPush, 1.0),
            ("pop", BuiltinFunction::ArrayPop, 0.0),
            ("shift", BuiltinFunction::ArrayShift, 0.0),
            ("unshift", BuiltinFunction::ArrayUnshift, 1.0),
        ] {
            let method = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            self.object_mut(self.array_prototype)?
                .properties
                .insert(name.into(), JsValue::Object(method));
        }
        for (name, builtin) in [
            ("Object", BuiltinFunction::ObjectConstructor),
            ("Array", BuiltinFunction::ArrayConstructor),
            ("Boolean", BuiltinFunction::BooleanConstructor),
            ("Number", BuiltinFunction::NumberConstructor),
            ("BigInt", BuiltinFunction::BigInt),
            ("String", BuiltinFunction::StringConstructor),
            ("isNaN", BuiltinFunction::IsNaN),
            ("isFinite", BuiltinFunction::IsFinite),
        ] {
            let id = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(id)?
                .properties
                .insert("length".into(), JsValue::Number(1.0));
            if name == "Object" {
                let prototype = self.object_prototype;
                self.object_mut(id)?
                    .properties
                    .insert("prototype".into(), JsValue::Object(prototype));
            } else if name == "Array" {
                let prototype = self.array_prototype;
                self.object_mut(id)?
                    .properties
                    .insert("prototype".into(), JsValue::Object(prototype));
            } else if matches!(name, "Boolean" | "Number" | "String" | "BigInt") {
                let primitive_value = self.allocate_lifecycle_method(
                    "valueOf",
                    BuiltinFunction::BoxedPrimitiveValueOf(name),
                )?;
                self.object_mut(primitive_value)?
                    .properties
                    .insert("length".into(), JsValue::Number(0.0));
                let primitive_string = self.allocate_lifecycle_method(
                    "toString",
                    BuiltinFunction::BoxedPrimitiveToString(name),
                )?;
                let proto = self.allocate_object(
                    ObjectKind::Ordinary,
                    Some(self.object_prototype),
                    HashMap::from([
                        ("constructor".into(), JsValue::Object(id)),
                        ("valueOf".into(), JsValue::Object(primitive_value)),
                        ("toString".into(), JsValue::Object(primitive_string)),
                    ]),
                )?;
                self.object_mut(id)?
                    .properties
                    .insert("prototype".into(), JsValue::Object(proto));
                if name != "BigInt" {
                    let intrinsic = match name {
                        "String" => JsValue::String(String::new()),
                        "Number" => JsValue::Number(0.0),
                        "Boolean" => JsValue::Boolean(false),
                        _ => unreachable!("primitive constructor"),
                    };
                    self.boxed_values.insert(proto, intrinsic);
                }
                if name == "String" {
                    let char_at =
                        self.allocate_lifecycle_method("charAt", BuiltinFunction::StringCharAt)?;
                    self.object_mut(char_at)?
                        .properties
                        .insert("length".into(), JsValue::Number(1.0));
                    self.object_mut(proto)?
                        .properties
                        .insert("charAt".into(), JsValue::Object(char_at));
                    for (method, builtin, length) in [
                        ("indexOf", BuiltinFunction::StringIndexOf, 1.0),
                        ("concat", BuiltinFunction::StringConcat, 1.0),
                        ("includes", BuiltinFunction::StringIncludes, 1.0),
                        ("replace", BuiltinFunction::StringReplace, 2.0),
                        ("match", BuiltinFunction::StringMatch, 1.0),
                        ("split", BuiltinFunction::StringSplit, 2.0),
                    ] {
                        let id = self.allocate_lifecycle_method(method, builtin)?;
                        self.object_mut(id)?
                            .properties
                            .insert("length".into(), JsValue::Number(length));
                        self.object_mut(proto)?
                            .properties
                            .insert(method.into(), JsValue::Object(id));
                    }
                }
            }
            self.install_global_binding(name, JsValue::Object(id), true, VariableKind::Var);
        }
        if let Some(JsValue::Object(number_id)) = self.global("Number").cloned() {
            // The Date constructor and prototype are original Rust VM intrinsics,
            // not a delegated JavaScript engine or a fabricated clock.
            self.install_date_primitives()?;
            self.object_mut(number_id)?
                .properties
                .extend(HashMap::from([
                    ("MAX_VALUE".into(), JsValue::Number(f64::MAX)),
                    ("MIN_VALUE".into(), JsValue::Number(f64::from_bits(1))),
                    ("POSITIVE_INFINITY".into(), JsValue::Number(f64::INFINITY)),
                    (
                        "NEGATIVE_INFINITY".into(),
                        JsValue::Number(f64::NEG_INFINITY),
                    ),
                    ("NaN".into(), JsValue::Number(f64::NAN)),
                    ("EPSILON".into(), JsValue::Number(f64::EPSILON)),
                    (
                        "MAX_SAFE_INTEGER".into(),
                        JsValue::Number(9_007_199_254_740_991.0),
                    ),
                    (
                        "MIN_SAFE_INTEGER".into(),
                        JsValue::Number(-9_007_199_254_740_991.0),
                    ),
                ]));
        }
        for (constructor, method, builtin, length) in [
            ("Array", "isArray", BuiltinFunction::ArrayIsArray, 1.0),
            ("Array", "of", BuiltinFunction::ArrayOf, 0.0),
            ("Number", "isNaN", BuiltinFunction::NumberIsNaN, 1.0),
            ("Number", "isFinite", BuiltinFunction::NumberIsFinite, 1.0),
            ("Object", "is", BuiltinFunction::ObjectIs, 2.0),
            ("Object", "hasOwn", BuiltinFunction::ObjectHasOwn, 2.0),
            (
                "Object",
                "defineProperty",
                BuiltinFunction::ObjectDefineProperty,
                3.0,
            ),
            ("Object", "create", BuiltinFunction::ObjectCreate, 2.0),
            (
                "Object",
                "getOwnPropertyDescriptor",
                BuiltinFunction::ObjectGetOwnPropertyDescriptor,
                2.0,
            ),
        ] {
            let method_id = self.allocate_lifecycle_method(method, builtin)?;
            self.object_mut(method_id)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            if let Some(JsValue::Object(constructor_id)) = self.global(constructor).cloned() {
                self.object_mut(constructor_id)?
                    .properties
                    .insert(method.into(), JsValue::Object(method_id));
                self.set_property_attributes(
                    constructor_id,
                    PropertyKey::Name(method.into()),
                    PropertyAttributes {
                        enumerable: false,
                        ..Default::default()
                    },
                )?;
            }
        }
        let mut math_props = HashMap::from([
            ("E".into(), JsValue::Number(std::f64::consts::E)),
            ("PI".into(), JsValue::Number(std::f64::consts::PI)),
            ("LN2".into(), JsValue::Number(std::f64::consts::LN_2)),
            ("LN10".into(), JsValue::Number(std::f64::consts::LN_10)),
            ("LOG2E".into(), JsValue::Number(std::f64::consts::LOG2_E)),
            ("LOG10E".into(), JsValue::Number(std::f64::consts::LOG10_E)),
            ("SQRT2".into(), JsValue::Number(std::f64::consts::SQRT_2)),
            (
                "SQRT1_2".into(),
                JsValue::Number(std::f64::consts::FRAC_1_SQRT_2),
            ),
        ]);
        for (name, method, length) in [
            ("abs", MathBuiltin::Abs, 1.0),
            ("floor", MathBuiltin::Floor, 1.0),
            ("ceil", MathBuiltin::Ceil, 1.0),
            ("round", MathBuiltin::Round, 1.0),
            ("trunc", MathBuiltin::Trunc, 1.0),
            ("sqrt", MathBuiltin::Sqrt, 1.0),
            ("pow", MathBuiltin::Pow, 2.0),
            ("max", MathBuiltin::Max, 2.0),
            ("min", MathBuiltin::Min, 2.0),
            ("random", MathBuiltin::Random, 0.0),
            ("sign", MathBuiltin::Sign, 1.0),
            ("log", MathBuiltin::Log, 1.0),
            ("exp", MathBuiltin::Exp, 1.0),
            ("sin", MathBuiltin::Sin, 1.0),
            ("cos", MathBuiltin::Cos, 1.0),
            ("tan", MathBuiltin::Tan, 1.0),
            ("atan2", MathBuiltin::Atan2, 2.0),
        ] {
            let id = self.allocate_lifecycle_method(name, BuiltinFunction::Math(method))?;
            self.object_mut(id)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            math_props.insert(name.into(), JsValue::Object(id));
        }
        let math = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            math_props,
        )?;
        self.install_global_binding("Math", JsValue::Object(math), true, VariableKind::Var);
        let test = self.allocate_lifecycle_method("test", BuiltinFunction::RegExpTest)?;
        let exec = self.allocate_lifecycle_method("exec", BuiltinFunction::RegExpExec)?;
        let regexp_prototype = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("test".into(), JsValue::Object(test)),
                ("exec".into(), JsValue::Object(exec)),
            ]),
        )?;
        let regexp =
            self.allocate_lifecycle_method("RegExp", BuiltinFunction::RegExpConstructor)?;
        self.object_mut(regexp)?.properties.extend([
            ("length".into(), JsValue::Number(2.0)),
            ("prototype".into(), JsValue::Object(regexp_prototype)),
        ]);
        self.object_mut(regexp_prototype)?
            .properties
            .insert("constructor".into(), JsValue::Object(regexp));
        self.install_global_binding("RegExp", JsValue::Object(regexp), true, VariableKind::Var);
        let symbol_to_string =
            self.allocate_lifecycle_method("toString", BuiltinFunction::SymbolToString)?;
        let symbol_value_of =
            self.allocate_lifecycle_method("valueOf", BuiltinFunction::SymbolValueOf)?;
        let symbol_prototype = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("toString".into(), JsValue::Object(symbol_to_string)),
                ("valueOf".into(), JsValue::Object(symbol_value_of)),
            ]),
        )?;
        let symbol_constructor =
            self.allocate_lifecycle_method("Symbol", BuiltinFunction::SymbolConstructor)?;
        self.object_mut(symbol_constructor)?.properties.extend([
            ("length".into(), JsValue::Number(0.0)),
            ("prototype".into(), JsValue::Object(symbol_prototype)),
        ]);
        self.object_mut(symbol_prototype)?
            .properties
            .insert("constructor".into(), JsValue::Object(symbol_constructor));
        for (name, builtin) in [
            ("for", BuiltinFunction::SymbolFor),
            ("keyFor", BuiltinFunction::SymbolKeyFor),
        ] {
            let id = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(id)?
                .properties
                .insert("length".into(), JsValue::Number(1.0));
            self.object_mut(symbol_constructor)?
                .properties
                .insert(name.into(), JsValue::Object(id));
        }
        for (id, name) in [
            (1, "iterator"),
            (2, "toStringTag"),
            (3, "toPrimitive"),
            (4, "match"),
            (5, "replace"),
            (6, "species"),
            (7, "hasInstance"),
            (8, "asyncIterator"),
            (9, "dispose"),
            (10, "asyncDispose"),
            (11, "unscopables"),
        ] {
            self.object_mut(symbol_constructor)?.properties.insert(
                name.into(),
                JsValue::Symbol(JsSymbol {
                    id,
                    description: Some(format!("Symbol.{name}")),
                }),
            );
        }
        self.install_global_binding(
            "Symbol",
            JsValue::Object(symbol_constructor),
            true,
            VariableKind::Var,
        );
        self.install_global_binding("NaN", JsValue::Number(f64::NAN), false, VariableKind::Const);
        self.install_global_binding(
            "Infinity",
            JsValue::Number(f64::INFINITY),
            false,
            VariableKind::Const,
        );
        Ok(())
    }

    fn next_symbol(&mut self, description: Option<String>) -> Result<JsValue, JsError> {
        if self.next_symbol_id >= 1_000_000 {
            return Err(JsError::execution_limit(
                "Symbol allocation budget exceeded",
            ));
        }
        let id = self.next_symbol_id;
        self.next_symbol_id += 1;
        Ok(JsValue::Symbol(JsSymbol { id, description }))
    }

    fn allocate_regexp_object(&mut self, pattern: &str, flags: &str) -> Result<ObjectId, JsError> {
        let mut seen = std::collections::HashSet::new();
        for flag in flags.chars() {
            if !matches!(flag, 'g' | 'i' | 'm' | 's' | 'u' | 'y') || !seen.insert(flag) {
                return Err(JsError::syntax(0, "invalid regular expression flags"));
            }
        }
        let source = if pattern.is_empty() { "(?:)" } else { pattern };
        build_js_regex(source, flags)?;
        let test = self.allocate_lifecycle_method("test", BuiltinFunction::RegExpTest)?;
        let exec = self.allocate_lifecycle_method("exec", BuiltinFunction::RegExpExec)?;
        let prototype = match self.global("RegExp").cloned() {
            Some(JsValue::Object(constructor)) => {
                match self.get_object_property(constructor, "prototype")? {
                    JsValue::Object(id) => id,
                    _ => self.object_prototype,
                }
            }
            _ => self.object_prototype,
        };
        self.allocate_object(
            ObjectKind::RegExp,
            Some(prototype),
            HashMap::from([
                ("source".into(), JsValue::String(source.into())),
                (
                    "flags".into(),
                    JsValue::String("gimsuy".chars().filter(|c| flags.contains(*c)).collect()),
                ),
                ("sticky".into(), JsValue::Boolean(flags.contains('y'))),
                ("multiline".into(), JsValue::Boolean(flags.contains('m'))),
                ("dotAll".into(), JsValue::Boolean(flags.contains('s'))),
                ("unicode".into(), JsValue::Boolean(flags.contains('u'))),
                ("global".into(), JsValue::Boolean(flags.contains('g'))),
                ("ignoreCase".into(), JsValue::Boolean(flags.contains('i'))),
                ("lastIndex".into(), JsValue::Number(0.0)),
                ("test".into(), JsValue::Object(test)),
                ("exec".into(), JsValue::Object(exec)),
            ]),
        )
    }

    fn box_primitive(
        &mut self,
        primitive: JsValue,
        constructor_name: &str,
    ) -> Result<JsValue, JsError> {
        let constructor = self.global(constructor_name).cloned();
        let prototype = if let Some(JsValue::Object(id)) = constructor {
            match self.get_object_property(id, "prototype")? {
                JsValue::Object(proto) => proto,
                _ => self.object_prototype,
            }
        } else {
            self.object_prototype
        };
        let boxed = self.allocate_object(ObjectKind::Ordinary, Some(prototype), HashMap::new())?;
        self.boxed_values.insert(boxed, primitive);
        Ok(JsValue::Object(boxed))
    }

    fn coerce_to_primitive(
        &mut self,
        value: JsValue,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        self.coerce_with_methods(value, ["valueOf", "toString"], steps, call_depth)
    }

    fn coerce_with_methods(
        &mut self,
        value: JsValue,
        methods: [&str; 2],
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let JsValue::Object(id) = value.clone() else {
            return Ok(CallOutcome::Value(value));
        };
        // Call user functions with the actual receiver;
        // throwing valueOf/toString must propagate to try/catch unchanged.
        for method in methods {
            let candidate = self.get_object_property(id, method)?;
            let JsValue::Object(method_id) = candidate.clone() else {
                continue;
            };
            if self.object(method_id)?.function.is_none() {
                continue;
            }
            match self.call_value(candidate, value.clone(), Vec::new(), steps, call_depth + 1)? {
                CallOutcome::Value(primitive) if !matches!(primitive, JsValue::Object(_)) => {
                    return Ok(CallOutcome::Value(primitive));
                }
                CallOutcome::Thrown(thrown) => return Ok(CallOutcome::Thrown(thrown)),
                _ => {}
            }
        }
        Err(JsError::type_error(
            "cannot convert object to primitive value",
        ))
    }

    fn typeof_value(&self, value: &JsValue) -> Result<JsValue, JsError> {
        let category = match value {
            JsValue::Undefined => "undefined",
            JsValue::Null => "object",
            JsValue::Boolean(_) => "boolean",
            JsValue::Number(_) => "number",
            JsValue::BigInt(_) => "bigint",
            JsValue::String(_) | JsValue::Utf16(_) => "string",
            JsValue::Symbol(_) => "symbol",
            JsValue::Object(id) if self.object(*id)?.function.is_some() => "function",
            JsValue::Object(_) => "object",
        };
        Ok(JsValue::String(category.into()))
    }

    /// Bounded HasProperty for the initial original JS in operator.
    /// Includes original DOM live accessors not stored as own properties.
    fn has_property(&self, start: ObjectId, key: &str) -> Result<bool, JsError> {
        if self.object(start)?.kind == ObjectKind::TypedArray
            && let Some(i) = buffers::element(key)
        {
            return Ok(!matches!(self.buffers.get(start, i), JsValue::Undefined));
        }
        let mut current = Some(start);
        let mut remaining = self.heap.len().saturating_add(1);
        while let Some(id) = current {
            if remaining == 0 {
                return Err(JsError::type_error("cyclic prototype chain"));
            }
            remaining -= 1;
            let obj = self.object(id)?;
            match obj.kind {
                ObjectKind::DomElement(_)
                    if matches!(
                        key,
                        "childElementCount"
                            | "firstElementChild"
                            | "lastElementChild"
                            | "previousElementSibling"
                            | "nextElementSibling"
                            | "children"
                            | "parentNode"
                            | "childNodes"
                            | "firstChild"
                            | "lastChild"
                            | "nodeType"
                            | "nodeName"
                            | "tagName"
                            | "isConnected"
                            | "nodeValue"
                            | "ownerDocument"
                            | "className"
                            | "classList"
                            | "style"
                            | "previousSibling"
                            | "nextSibling"
                    ) =>
                {
                    return Ok(true);
                }
                ObjectKind::DomCharacterData(_)
                    if matches!(
                        key,
                        "parentNode"
                            | "childNodes"
                            | "firstChild"
                            | "lastChild"
                            | "nodeType"
                            | "nodeName"
                            | "isConnected"
                            | "ownerDocument"
                            | "previousSibling"
                            | "nextSibling"
                            | "length"
                    ) =>
                {
                    return Ok(true);
                }
                ObjectKind::DomNodeList(parent) => {
                    if key == "length" {
                        return Ok(true);
                    }
                    if let Ok(index) = key.parse::<usize>()
                        && self
                            .dom_children
                            .get(&parent)
                            .is_some_and(|c| index < c.len())
                    {
                        return Ok(true);
                    }
                }
                ObjectKind::DomHtmlCollection(parent) => {
                    if key == "length" {
                        return Ok(true);
                    }
                    if let Ok(index) = key.parse::<usize>()
                        && index < self.html_collection_nodes(parent).len()
                    {
                        return Ok(true);
                    }
                    if self.html_collection_named(parent, key).is_some() {
                        return Ok(true);
                    }
                }
                ObjectKind::DomQueryNodeList => {
                    if key == "length" {
                        return Ok(true);
                    }
                    if let Ok(index) = key.parse::<usize>()
                        && self
                            .dom_query_lists
                            .get(&id)
                            .is_some_and(|nodes| index < nodes.len())
                    {
                        return Ok(true);
                    }
                }
                ObjectKind::DomTagCollection => {
                    if key == "length" {
                        return Ok(true);
                    }
                    if let Some((root, tag)) = self.dom_tag_collections.get(&id)
                        && let Ok(index) = key.parse::<usize>()
                        && index < self.elements_by_tag(*root, tag).len()
                    {
                        return Ok(true);
                    }
                }
                ObjectKind::DomClassList(_) if key == "length" || key == "value" => {
                    return Ok(true);
                }
                ObjectKind::DomStyle(_) if key == "cssText" => return Ok(true),
                _ => {}
            }
            if obj.properties.contains_key(key) {
                return Ok(true);
            }
            current = obj.prototype;
        }
        Ok(false)
    }

    fn binary_with_coercion(
        &mut self,
        op: BinaryOp,
        left: JsValue,
        right: JsValue,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if op == BinaryOp::In {
            let JsValue::Object(rhs) = right else {
                return Err(JsError::type_error("right operand of in must be an object"));
            };
            if matches!(self.object(rhs)?.kind, ObjectKind::Proxy(_)) {
                return self.proxy_op(rhs, "has", &[left], steps, call_depth);
            }
            // Symbol keys are stored separately, not converted to string names.
            let exists = if let JsValue::Symbol(symbol) = &left {
                self.has_symbol_property(rhs, symbol)?
            } else {
                self.has_property(rhs, &left.to_js_string())?
            };
            return Ok(CallOutcome::Value(JsValue::Boolean(exists)));
        }
        if op == BinaryOp::InstanceOf {
            let JsValue::Object(function_id) = right else {
                return Err(JsError::type_error(
                    "instanceof right operand is not callable",
                ));
            };
            if self.object(function_id)?.function.is_none() {
                return Err(JsError::type_error(
                    "instanceof right operand is not callable",
                ));
            }
            let JsValue::Object(object) = left else {
                return Ok(CallOutcome::Value(JsValue::Boolean(false)));
            };
            let prototype = match self.accessor_at(function_id, "prototype", "get")? {
                Some(Some(getter)) => match self.call_value(
                    getter,
                    JsValue::Object(function_id),
                    Vec::new(),
                    steps,
                    call_depth + 1,
                )? {
                    CallOutcome::Value(value) => value,
                    CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                },
                Some(None) => JsValue::Undefined,
                None => self.get_object_property(function_id, "prototype")?,
            };
            let JsValue::Object(prototype) = prototype else {
                return Err(JsError::type_error(
                    "instanceof constructor has invalid prototype",
                ));
            };
            let parent = self.object(object)?.prototype;
            let matches = if let Some(parent) = parent {
                self.prototype_chain_contains(parent, prototype)?
            } else {
                false
            };
            return Ok(CallOutcome::Value(JsValue::Boolean(matches)));
        }
        if (matches!(&left, JsValue::Symbol(_)) || matches!(&right, JsValue::Symbol(_)))
            && !matches!(
                op,
                BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::StrictEqual
                    | BinaryOp::StrictNotEqual
            )
        {
            return Err(JsError::type_error(
                "cannot convert Symbol to a number or string",
            ));
        }
        let needs_left = matches!(left, JsValue::Object(_));
        let needs_right = matches!(right, JsValue::Object(_));
        let coerce = match op {
            BinaryOp::StrictEqual
            | BinaryOp::StrictNotEqual
            | BinaryOp::InstanceOf
            | BinaryOp::In => (false, false),
            BinaryOp::Equal | BinaryOp::NotEqual => {
                // Objects compare by identity, but object-to-primitive
                // conversion is required for loose equality vs scalars.
                (needs_left && !needs_right, needs_right && !needs_left)
            }
            _ => (needs_left, needs_right),
        };
        let convert = |vm: &mut Self, value: JsValue, steps: &mut usize| {
            if matches!(op, BinaryOp::Add | BinaryOp::Equal | BinaryOp::NotEqual)
                && matches!(value,JsValue::Object(id) if vm.object(id)?.kind==ObjectKind::Date)
            {
                vm.coerce_with_methods(value, ["toString", "valueOf"], steps, call_depth)
            } else {
                vm.coerce_to_primitive(value, steps, call_depth)
            }
        };
        let left = if coerce.0 {
            match convert(self, left, steps)? {
                CallOutcome::Value(v) => v,
                CallOutcome::Thrown(v) => return Ok(CallOutcome::Thrown(v)),
            }
        } else {
            left
        };
        let right = if coerce.1 {
            match convert(self, right, steps)? {
                CallOutcome::Value(v) => v,
                CallOutcome::Thrown(v) => return Ok(CallOutcome::Thrown(v)),
            }
        } else {
            right
        };
        if matches!(left, JsValue::BigInt(_)) || matches!(right, JsValue::BigInt(_)) {
            return self.bigint_binary(op, left, right);
        }
        Ok(CallOutcome::Value(apply_binary(op, left, right)))
    }

    fn iterable_snapshot(&mut self, iterable: &JsValue) -> Result<Vec<JsValue>, JsError> {
        if let JsValue::Object(id) = iterable
            && self.object(*id)?.kind == ObjectKind::TypedArray
        {
            return self.buffers.values(*id);
        }
        if let JsValue::Object(id) = iterable
            && self.url_params.contains_key(id)
        {
            return self.params_entries(*id);
        }
        Ok(match iterable {
            JsValue::Utf16(units) => {
                let mut values = Vec::new();
                for item in char::decode_utf16(units.iter().copied()) {
                    if values.len() == 4096 {
                        return Err(JsError::execution_limit("for-of iteration budget exceeded"));
                    }
                    values.push(match item {
                        Ok(c) => JsValue::String(c.to_string()),
                        Err(e) => JsValue::Utf16(vec![e.unpaired_surrogate()]),
                    });
                }
                values
            }
            JsValue::String(text) => {
                let values = text
                    .chars()
                    .take(4097)
                    .map(|character| JsValue::String(character.to_string()))
                    .collect::<Vec<_>>();
                if values.len() > 4096 {
                    return Err(JsError::execution_limit("for-of iteration budget exceeded"));
                }
                values
            }
            JsValue::Object(id)
                if matches!(
                    self.object(*id)?.kind,
                    ObjectKind::Array
                        | ObjectKind::Arguments
                        | ObjectKind::DomNodeList(_)
                        | ObjectKind::DomHtmlCollection(_)
                        | ObjectKind::DomTagCollection
                        | ObjectKind::DomQueryNodeList
                ) =>
            {
                let length = self.get_property(iterable, "length")?.to_number();
                if !length.is_finite() || length < 0.0 || length > 4096.0 {
                    return Err(JsError::execution_limit("for-of iteration budget exceeded"));
                }
                let mut values = Vec::with_capacity(length as usize);
                for index in 0..(length as usize) {
                    values.push(self.get_property(iterable, &index.to_string())?);
                }
                values
            }
            JsValue::Object(id) => self
                .collection_values(*id)?
                .ok_or_else(|| JsError::type_error("value is not iterable"))?,
            _ => return Err(JsError::type_error("value is not iterable")),
        })
    }

    fn array_length(&self, id: ObjectId) -> Result<usize, JsError> {
        let obj = self.object(id)?;
        let value = obj.properties.get("length");
        match value {
            Some(JsValue::Number(n))
                if n.is_finite() && *n >= 0.0 && *n <= 4096.0 && n.fract() == 0.0 =>
            {
                Ok(*n as usize)
            }
            _ => Err(JsError::type_error("invalid array length")),
        }
    }

    // Splice uses throwing writes/deletes. A hole deletes the destination
    // property instead of writing undefined over it.
    fn write_splice_slot(
        &mut self,
        id: ObjectId,
        index: usize,
        value: Option<JsValue>,
    ) -> Result<(), JsError> {
        let key = index.to_string();
        let property = PropertyKey::Name(key.clone());
        let flags = self.own_property_attributes(id, &property)?;
        if let Some(value) = value {
            let writable = match self.accessor_at(id, &key, "set")? {
                Some(setter) => setter.is_some(),
                None => flags.writable,
            };
            if !writable {
                return Err(JsError::type_error("cannot overwrite read-only array slot"));
            }
            self.set_property(&JsValue::Object(id), &key, value)
        } else {
            if !flags.configurable {
                return Err(JsError::type_error(
                    "cannot delete non-configurable array slot",
                ));
            }
            self.object_mut(id)?.properties.remove(&key);
            self.set_property_attributes(id, property, PropertyAttributes::default())
        }
    }

    fn splice_array(
        &mut self,
        id: ObjectId,
        length: usize,
        start: usize,
        end: usize,
        insert: impl ExactSizeIterator<Item = JsValue>,
    ) -> Result<(), JsError> {
        let tail = start + insert.len();
        let retained = length - end;
        let new_length = tail + retained;
        // Move overlapping ranges away from the unread part of the tail.
        let move_slot = |offset: usize| {
            let source = (end + offset).to_string();
            let value = if self.has_property(id, &source)? {
                Some(self.get_property(&JsValue::Object(id), &source)?)
            } else {
                None
            };
            self.write_splice_slot(id, tail + offset, value)
        };
        if tail < end {
            (0..retained).try_for_each(move_slot)?;
            for index in (new_length..length).rev() {
                self.write_splice_slot(id, index, None)?;
            }
        } else if tail > end {
            (0..retained).rev().try_for_each(move_slot)?;
        }
        for (offset, item) in insert.enumerate() {
            self.write_splice_slot(id, start + offset, Some(item))?;
        }
        self.set_property(
            &JsValue::Object(id),
            "length",
            JsValue::Number(new_length as f64),
        )
    }

    fn install_json_methods(&mut self) -> Result<(), JsError> {
        let parse = self.allocate_lifecycle_method("parse", BuiltinFunction::JsonParse)?;
        let stringify =
            self.allocate_lifecycle_method("stringify", BuiltinFunction::JsonStringify)?;
        let object = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("parse".into(), JsValue::Object(parse)),
                ("stringify".into(), JsValue::Object(stringify)),
            ]),
        )?;
        self.object_mut(stringify)?
            .properties
            .insert("length".into(), JsValue::Number(3.0));
        for name in ["parse", "stringify"] {
            self.set_property_attributes(
                object,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    enumerable: false,
                    ..Default::default()
                },
            )?;
        }
        self.install_global_binding("JSON", JsValue::Object(object), false, VariableKind::Const);
        Ok(())
    }

    fn json_to_value(
        &mut self,
        value: crate::json::JsonValue,
        depth: usize,
    ) -> Result<JsValue, JsError> {
        if depth > crate::json::MAX_DEPTH {
            return Err(JsError::execution_limit("JSON nesting budget exceeded"));
        }
        use crate::json::JsonValue;
        Ok(match value {
            JsonValue::Null => JsValue::Null,
            JsonValue::Boolean(flag) => JsValue::Boolean(flag),
            JsonValue::Number(number) => JsValue::Number(number),
            JsonValue::String(text) => JsValue::String(text),
            JsonValue::Array(elements) => {
                let mut props = HashMap::new();
                props.insert("length".into(), JsValue::Number(elements.len() as f64));
                for (index, element) in elements.into_iter().enumerate() {
                    props.insert(index.to_string(), self.json_to_value(element, depth + 1)?);
                }
                let object =
                    self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)?;
                JsValue::Object(object)
            }
            JsonValue::Object(fields) => {
                let object = self.allocate_object(
                    ObjectKind::Ordinary,
                    Some(self.object_prototype),
                    HashMap::new(),
                )?;
                for (key, entry) in fields {
                    // Always write JSON keys as own data properties, including
                    // "__proto__", never through JS's prototype setter.
                    let value = self.json_to_value(entry, depth + 1)?;
                    self.note_key(object, &key);
                    self.object_mut(object)?.properties.insert(key, value);
                }
                JsValue::Object(object)
            }
        })
    }

    fn header_name(value: &JsValue) -> Result<String, JsError> {
        let key = value.to_js_string().to_ascii_lowercase();
        if key.is_empty()
            || key.len() > 128
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_|~".contains(&b))
        {
            return Err(JsError::type_error("invalid HTTP header name"));
        }
        Ok(key)
    }

    fn header_value(value: &JsValue) -> Result<String, JsError> {
        let text = value.to_js_string();
        let text = text.trim().to_owned();
        if text.len() > 4096 || text.chars().any(|c| c.is_control()) {
            return Err(JsError::type_error("invalid HTTP header value"));
        }
        Ok(text)
    }

    fn check_header_budget(values: &HashMap<String, String>) -> Result<(), JsError> {
        if values.len() > MAX_HTTP_HEADERS
            || values.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>() > MAX_HTTP_HEADER_BYTES
        {
            return Err(JsError::type_error("Headers budget exceeded"));
        }
        Ok(())
    }

    fn read_headers_init(
        &self,
        init: Option<&JsValue>,
    ) -> Result<HashMap<String, String>, JsError> {
        let mut result = HashMap::new();
        let Some(value) = init else {
            return Ok(result);
        };
        if matches!(value, JsValue::Undefined | JsValue::Null) {
            return Ok(result);
        }
        let JsValue::Object(id) = value else {
            return Err(JsError::type_error(
                "Headers requires an object, array or Headers",
            ));
        };
        let object = self.object(*id)?;
        if object.kind == ObjectKind::Headers {
            return Ok(self.header_values.get(id).cloned().unwrap_or_default());
        }
        let mut pairs: Vec<(JsValue, JsValue)> = Vec::new();
        if object.kind == ObjectKind::Array {
            let count = match object.properties.get("length") {
                Some(JsValue::Number(n))
                    if *n >= 0.0 && *n <= MAX_HTTP_HEADERS as f64 && *n == n.floor() =>
                {
                    *n as usize
                }
                _ => return Err(JsError::type_error("invalid header list length")),
            };
            for index in 0..count {
                let entry = object
                    .properties
                    .get(&index.to_string())
                    .ok_or_else(|| JsError::type_error("missing header pair"))?;
                let JsValue::Object(pair_id) = entry else {
                    return Err(JsError::type_error("header entry must be a pair"));
                };
                let pair = self.object(*pair_id)?;
                if pair.kind != ObjectKind::Array
                    || !matches!(pair.properties.get("length"), Some(JsValue::Number(2.0)))
                {
                    return Err(JsError::type_error("header pair must have two entries"));
                }
                pairs.push((
                    pair.properties
                        .get("0")
                        .cloned()
                        .unwrap_or(JsValue::Undefined),
                    pair.properties
                        .get("1")
                        .cloned()
                        .unwrap_or(JsValue::Undefined),
                ));
            }
        } else if object.kind == ObjectKind::Ordinary {
            if object.properties.len() > MAX_HTTP_HEADERS {
                return Err(JsError::type_error("too many header fields"));
            }
            pairs.extend(
                object
                    .properties
                    .iter()
                    .map(|(key, value)| (JsValue::String(key.clone()), value.clone())),
            );
        } else {
            return Err(JsError::type_error("unsupported Headers initializer"));
        }
        for (key, value) in pairs {
            let key = Self::header_name(&key)?;
            let value = Self::header_value(&value)?;
            let current = result.entry(key).or_insert_with(String::new);
            if !current.is_empty() {
                current.push_str(", ");
            }
            current.push_str(&value);
        }
        Self::check_header_budget(&result)?;
        Ok(result)
    }

    fn make_headers(&mut self, values: HashMap<String, String>) -> Result<ObjectId, JsError> {
        Self::check_header_budget(&values)?;
        let mut methods = HashMap::new();
        for (name, builtin) in [
            ("get", BuiltinFunction::HeadersGet),
            ("has", BuiltinFunction::HeadersHas),
            ("set", BuiltinFunction::HeadersSet),
            ("append", BuiltinFunction::HeadersAppend),
            ("delete", BuiltinFunction::HeadersDelete),
        ] {
            let method = self.allocate_lifecycle_method(name, builtin)?;
            methods.insert(name.into(), JsValue::Object(method));
        }
        let id = self.allocate_object(ObjectKind::Headers, Some(self.object_prototype), methods)?;
        self.header_values.insert(id, values);
        Ok(id)
    }

    fn allowed_request_headers(&self, value: &JsValue) -> Result<Vec<(String, String)>, JsError> {
        let JsValue::Object(id) = value else {
            return Err(JsError::type_error("request headers must be Headers"));
        };
        if self.object(*id)?.kind != ObjectKind::Headers {
            return Err(JsError::type_error("request headers must be Headers"));
        }
        let values = self.header_values.get(id).cloned().unwrap_or_default();
        Self::check_header_budget(&values)?;
        let mut headers = Vec::new();
        for (name, value) in values {
            // Same-origin safe subset, excluding cookies, authorization and
            // hop-by-hop fields. No arbitrary header injection.
            if !(matches!(
                name.as_str(),
                "accept" | "accept-language" | "if-none-match" | "if-modified-since"
            ) || name.starts_with("x-"))
            {
                return Err(JsError::type_error("unsupported request header"));
            }
            if !value.bytes().all(|b| (32..=126).contains(&b)) {
                return Err(JsError::type_error("non-ASCII request header value"));
            }
            headers.push((name, value));
        }
        headers.sort();
        Ok(headers)
    }

    /// The host decides when to wake the page worker; no VM timer spawns threads.
    pub fn next_timer_wait(&self) -> Option<Duration> {
        if !self.microtasks.is_empty() {
            return Some(Duration::ZERO);
        }
        self.timers
            .iter()
            .map(|timer| timer.due.saturating_duration_since(Instant::now()))
            .chain(
                self.abort_deadlines
                    .iter()
                    .map(|deadline| deadline.due.saturating_duration_since(Instant::now())),
            )
            .min()
    }

    /// Run at most max_callbacks due tasks on the page-owning thread.
    /// A timer removed by clearTimeout in an earlier callback never fires.
    pub fn run_due_timers(&mut self, max_callbacks: usize) -> TimerReport {
        let mut report = TimerReport::default();
        report.failed += self.drain_microtasks();
        // All animation callbacks selected in this turn see one timestamp.
        // A callback requested from this batch waits for a later frame.
        let frame_time = Instant::now();
        for _ in 0..max_callbacks.min(16) {
            let now = Instant::now();
            if let Some((index, _)) = self
                .abort_deadlines
                .iter()
                .enumerate()
                .filter(|(_, deadline)| deadline.due <= now)
                .min_by_key(|(_, deadline)| deadline.due)
            {
                let deadline = self.abort_deadlines.swap_remove(index);
                report.fired += 1;
                let outcome = self
                    .new_dom_exception("The operation was aborted due to timeout", "TimeoutError")
                    .and_then(|id| self.abort_signal(deadline.signal, JsValue::Object(id)));
                if outcome.is_err() {
                    report.failed += 1;
                }
                report.failed += self.drain_microtasks();
                continue;
            }
            let Some((index, _)) = self
                .timers
                .iter()
                .enumerate()
                .filter(|(_, timer)| {
                    if timer.kind == TimerKind::AnimationFrame {
                        timer.due <= frame_time
                    } else {
                        timer.due <= now
                    }
                })
                .min_by_key(|(_, timer)| (timer.due, timer.id))
            else {
                break;
            };
            let mut timer = self.timers.swap_remove(index);
            // Reinsert before callback so clearInterval can cancel itself.
            if let TimerKind::Interval(period) = timer.kind {
                let mut next = timer.clone();
                next.due = Instant::now() + period;
                self.timers.push(next);
            } else if timer.kind == TimerKind::AnimationFrame {
                let elapsed = frame_time.saturating_duration_since(self.performance_origin);
                timer
                    .arguments
                    .push(JsValue::Number(elapsed.as_secs_f64() * 1000.0));
            }
            report.fired += 1;
            let mut steps = 0;
            match self.call_value(
                timer.callback,
                JsValue::Object(self.global_object),
                timer.arguments,
                &mut steps,
                0,
            ) {
                Ok(CallOutcome::Value(_)) => {}
                Ok(CallOutcome::Thrown(_)) | Err(_) => report.failed += 1,
            }
            report.failed += self.drain_microtasks();
        }
        report
    }

    /// FIFO checkpoint after a top-level job. Tasks queued by tasks also
    /// run in this checkpoint, within the bounded per-checkpoint budget.
    pub fn drain_microtasks(&mut self) -> usize {
        let mut failed = 0;
        for _ in 0..MAX_PENDING_MICROTASKS {
            let Some(callback) = self.microtasks.pop_front() else {
                break;
            };
            if let Some(success) = self.deliver_observer(&callback) {
                failed += usize::from(!success);
                continue;
            }
            let mut steps = 0;
            match self.call_value(
                callback,
                JsValue::Object(self.global_object),
                Vec::new(),
                &mut steps,
                0,
            ) {
                Ok(CallOutcome::Value(_)) => {}
                Ok(CallOutcome::Thrown(_)) | Err(_) => failed += 1,
            }
        }
        failed
    }

    /// Construct one of the document/window host methods.
    fn allocate_lifecycle_method(
        &mut self,
        name: &str,
        builtin: BuiltinFunction,
    ) -> Result<ObjectId, JsError> {
        self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.object_prototype),
            HashMap::from([
                ("name".into(), JsValue::String(name.into())),
                ("length".into(), JsValue::Number(2.0)),
            ]),
            Some(FunctionObject {
                implementation: FunctionImplementation::Builtin(builtin),
            }),
        )
    }

    /// Called by the page engine at parser and resource lifecycle boundaries.
    /// The readyState property is host-owned rather than writable JS state.
    pub fn set_document_ready_state(&mut self, state: &str) -> Result<(), JsError> {
        if !matches!(state, "loading" | "interactive" | "complete") {
            return Err(JsError::type_error("invalid document readyState"));
        }
        if let Some(document) = self.dom_document {
            self.object_mut(document)?
                .properties
                .insert("readyState".into(), JsValue::String(state.into()));
        }
        Ok(())
    }

    fn new_dom_exception(&mut self, message: &str, name: &str) -> Result<ObjectId, JsError> {
        let JsValue::Object(constructor) =
            self.get_property(&JsValue::Object(self.global_object), "DOMException")?
        else {
            return Err(JsError::type_error("DOMException constructor unavailable"));
        };
        let prototype = match self.get_object_property(constructor, "prototype")? {
            JsValue::Object(id) => id,
            _ => self.error_prototype,
        };
        let code = match name {
            "IndexSizeError" => 1.0,
            "HierarchyRequestError" => 3.0,
            "WrongDocumentError" => 4.0,
            "InvalidCharacterError" => 5.0,
            "NoModificationAllowedError" => 7.0,
            "NotFoundError" => 8.0,
            "NotSupportedError" => 9.0,
            "InUseAttributeError" => 10.0,
            "InvalidStateError" => 11.0,
            "SyntaxError" => 12.0,
            "InvalidModificationError" => 13.0,
            "NamespaceError" => 14.0,
            "InvalidAccessError" => 15.0,
            "TypeMismatchError" => 17.0,
            "SecurityError" => 18.0,
            "NetworkError" => 19.0,
            "AbortError" => 20.0,
            "URLMismatchError" => 21.0,
            "QuotaExceededError" => 22.0,
            "TimeoutError" => 23.0,
            "InvalidNodeTypeError" => 24.0,
            "DataCloneError" => 25.0,
            _ => 0.0,
        };
        self.allocate_object(
            ObjectKind::DomException,
            Some(prototype),
            HashMap::from([
                ("message".into(), JsValue::String(message.to_owned())),
                ("name".into(), JsValue::String(name.to_owned())),
                ("code".into(), JsValue::Number(code)),
            ]),
        )
    }

    fn new_abort_signal(&mut self) -> Result<ObjectId, JsError> {
        let add = self.allocate_lifecycle_method(
            "addEventListener",
            BuiltinFunction::LifecycleAddEventListener,
        )?;
        let remove = self.allocate_lifecycle_method(
            "removeEventListener",
            BuiltinFunction::LifecycleRemoveEventListener,
        )?;
        let dispatch = self
            .allocate_lifecycle_method("dispatchEvent", BuiltinFunction::LifecycleDispatchEvent)?;
        let check = self.allocate_lifecycle_method(
            "throwIfAborted",
            BuiltinFunction::AbortSignalThrowIfAborted,
        )?;
        self.allocate_object(
            ObjectKind::AbortSignal,
            Some(self.event_target_prototype),
            HashMap::from([
                ("aborted".into(), JsValue::Boolean(false)),
                ("reason".into(), JsValue::Undefined),
                ("onabort".into(), JsValue::Null),
                ("addEventListener".into(), JsValue::Object(add)),
                ("removeEventListener".into(), JsValue::Object(remove)),
                ("dispatchEvent".into(), JsValue::Object(dispatch)),
                ("throwIfAborted".into(), JsValue::Object(check)),
            ]),
        )
    }

    /// Validate EventListenerOptions.signal only on a new registration.
    /// A callback can be removed and re-registered with identical identity
    /// during a dispatch. The new registration must not inherit the old
    /// dispatch snapshot slot.
    fn version_listener_options(&mut self, mut options: DomListenerOptions) -> DomListenerOptions {
        options.registration_id = self.next_listener_registration_id;
        self.next_listener_registration_id =
            self.next_listener_registration_id.wrapping_add(1).max(1);
        options
    }

    fn listener_abort_signal(&self, options: &JsValue) -> Result<Option<ObjectId>, JsError> {
        let JsValue::Object(options) = options else {
            return Ok(None);
        };
        match self.get_object_property(*options, "signal")? {
            JsValue::Null | JsValue::Undefined => Ok(None),
            JsValue::Object(signal) if self.object(signal)?.kind == ObjectKind::AbortSignal => {
                Ok(Some(signal))
            }
            _ => Err(JsError::type_error(
                "addEventListener signal must be an AbortSignal",
            )),
        }
    }

    /// Drop every listener controlled by this signal before the abort event.
    /// Delivery loops recheck live listener maps after each callback, so a
    /// signal aborted inside an event cannot fire subsequent removed entries.
    fn remove_aborted_signal_listeners(&mut self, signal: ObjectId) {
        let element_keys = self
            .dom_listener_options
            .iter()
            .filter_map(|(key, options)| (options.signal == Some(signal)).then_some(key.clone()))
            .collect::<Vec<_>>();
        for (node, name, capture, callback) in element_keys {
            self.dom_listener_options
                .remove(&(node, name.clone(), capture, callback));
            let callbacks = if name == "click" {
                if capture {
                    self.dom_click_capture_listeners.get_mut(&node)
                } else {
                    self.dom_click_listeners.get_mut(&node)
                }
            } else {
                self.dom_typed_listeners.get_mut(&(node, name, capture))
            };
            if let Some(callbacks) = callbacks {
                callbacks.retain(|value| *value != JsValue::Object(callback));
            }
        }
        let global_keys = self
            .lifecycle_listener_options
            .iter()
            .filter_map(|(key, options)| (options.signal == Some(signal)).then_some(key.clone()))
            .collect::<Vec<_>>();
        for (receiver, name, capture, callback) in global_keys {
            self.lifecycle_listener_options
                .remove(&(receiver, name.clone(), capture, callback));
            if let Some(callbacks) = self.lifecycle_listeners.get_mut(&(receiver, name, capture)) {
                callbacks.retain(|value| *value != JsValue::Object(callback));
            }
        }
    }

    /// Abort one signal and its AbortSignal.any descendants before subsequent
    /// callbacks can run. Each child is allocated later than its sources, so
    /// follower edges cannot create a cycle.
    fn abort_signal(&mut self, signal: ObjectId, reason: JsValue) -> Result<(), JsError> {
        let mut work = vec![signal];
        let mut processed = 0usize;
        while let Some(current) = work.pop() {
            processed += 1;
            if processed > 256 {
                return Err(JsError::execution_limit("abort cascade budget exceeded"));
            }
            if self
                .object(current)?
                .properties
                .get("aborted")
                .is_some_and(JsValue::is_truthy)
            {
                continue;
            }
            self.object_mut(current)?
                .properties
                .insert("aborted".into(), JsValue::Boolean(true));
            self.object_mut(current)?
                .properties
                .insert("reason".into(), reason.clone());
            self.abort_deadlines
                .retain(|deadline| deadline.signal != current);
            self.remove_aborted_signal_listeners(current);
            let ids = self
                .text_request_signals
                .iter()
                .filter_map(|(id, source)| (*source == current).then_some(*id))
                .collect::<Vec<_>>();
            for id in ids {
                self.text_request_signals.remove(&id);
                self.text_callbacks.remove(&id);
                self.text_requests.retain(|request| request.id != id);
            }
            if let Some(followers) = self.abort_followers.remove(&current) {
                work.extend(followers);
            }
            // A composite that has already aborted no longer needs links
            // from other sources: no later source can override its reason.
            self.abort_followers.retain(|_, followers| {
                followers.retain(|&follower| follower != current);
                !followers.is_empty()
            });
            self.dispatch_abort_signal_event(current)?;
        }
        Ok(())
    }

    fn dispatch_abort_signal_event(&mut self, signal: ObjectId) -> Result<(), JsError> {
        let stop = self
            .allocate_lifecycle_method("stopPropagation", BuiltinFunction::EventStopPropagation)?;
        let immediate = self.allocate_lifecycle_method(
            "stopImmediatePropagation",
            BuiltinFunction::EventStopImmediatePropagation,
        )?;
        let prevent =
            self.allocate_lifecycle_method("preventDefault", BuiltinFunction::EventPreventDefault)?;
        let event = self.allocate_object(
            ObjectKind::DomEvent,
            Some(self.object_prototype),
            HashMap::from([
                ("type".into(), JsValue::String("abort".into())),
                ("target".into(), JsValue::Object(signal)),
                ("currentTarget".into(), JsValue::Null),
                ("eventPhase".into(), JsValue::Number(0.0)),
                ("bubbles".into(), JsValue::Boolean(false)),
                ("cancelable".into(), JsValue::Boolean(false)),
                ("defaultPrevented".into(), JsValue::Boolean(false)),
                ("isTrusted".into(), JsValue::Boolean(true)),
                ("composed".into(), JsValue::Boolean(false)),
                ("stopPropagation".into(), JsValue::Object(stop)),
                (
                    "stopImmediatePropagation".into(),
                    JsValue::Object(immediate),
                ),
                ("preventDefault".into(), JsValue::Object(prevent)),
                ("__initialized".into(), JsValue::Boolean(true)),
                ("__dispatching".into(), JsValue::Boolean(false)),
            ]),
        )?;
        self.dispatch_global_custom_event(event, signal)?;
        Ok(())
    }

    /// Deliver registered document/window listeners for one EventTarget phase.
    /// Options and exception handling mirror Element EventTarget delivery.
    fn is_global_event_target(&self, receiver: ObjectId) -> Result<bool, JsError> {
        Ok(Some(receiver) == self.dom_document
            || receiver == self.global_object
            || matches!(
                self.object(receiver)?.kind,
                ObjectKind::AbortSignal | ObjectKind::EventTarget
            ))
    }

    fn lifecycle_handler_property(
        &self,
        receiver: ObjectId,
        event_type: &str,
    ) -> Option<&'static str> {
        if Some(receiver) == self.dom_document && event_type == "readystatechange" {
            Some("onreadystatechange")
        } else if receiver == self.global_object && event_type == "load" {
            Some("onload")
        } else if self
            .object(receiver)
            .ok()
            .is_some_and(|object| object.kind == ObjectKind::AbortSignal)
            && event_type == "abort"
        {
            Some("onabort")
        } else {
            None
        }
    }

    fn deliver_lifecycle_listeners(
        &mut self,
        receiver: ObjectId,
        event_type: &str,
        event: ObjectId,
        capture: bool,
        phase: u8,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        let key = (receiver, event_type.to_owned(), capture);
        let handlers = self
            .lifecycle_listeners
            .get(&key)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|handler| {
                let registration = if let JsValue::Object(callback) = handler {
                    self.lifecycle_listener_options
                        .get(&(receiver, event_type.to_owned(), capture, callback))
                        .map_or(0, |options| options.registration_id)
                } else {
                    0
                };
                (handler, registration, false)
            })
            .collect::<Vec<_>>();
        let mut handlers = handlers;
        let property = if !capture && phase == 2 {
            self.lifecycle_handler_property(receiver, event_type)
        } else {
            None
        };
        if let Some(name) = property
            && let Some(handler) = self.object(receiver)?.properties.get(name).cloned()
            && let JsValue::Object(callback) = handler
            && self.object(callback)?.function.is_some()
        {
            let registration = self
                .lifecycle_property_registration
                .get(&(receiver, name.to_owned()))
                .copied()
                .unwrap_or(0);
            handlers.push((handler, registration, true));
        }
        handlers.sort_by_key(|(_, registration, _)| *registration);
        self.prepare_event_callback(event, receiver, phase)?;
        for (handler, registration, is_property) in handlers {
            if is_property {
                if let Some(name) = property
                    && registration != 0
                    && self
                        .lifecycle_property_registration
                        .get(&(receiver, name.to_owned()))
                        .copied()
                        == Some(registration)
                    && self.object(receiver)?.properties.get(name) == Some(&handler)
                {
                    self.call_isolated_event_handler(handler, receiver, event, steps)?;
                }
                if self.event_immediate_stopped(event)? {
                    break;
                }
                continue;
            }
            let JsValue::Object(callback) = handler else {
                continue;
            };
            if !self
                .lifecycle_listeners
                .get(&key)
                .is_some_and(|live| live.contains(&handler))
            {
                continue;
            }
            let option_key = (receiver, event_type.to_owned(), capture, callback);
            let options = self
                .lifecycle_listener_options
                .get(&option_key)
                .copied()
                .unwrap_or_default();
            if registration == 0 || options.registration_id != registration {
                continue;
            }
            if options.once {
                if let Some(live) = self.lifecycle_listeners.get_mut(&key) {
                    live.retain(|item| item != &handler);
                }
                self.lifecycle_listener_options.remove(&option_key);
            }
            self.object_mut(event)?.properties.insert(
                "__passiveListener".into(),
                JsValue::Boolean(options.passive),
            );
            let result = self.call_isolated_registered_listener(handler, receiver, event, steps);
            self.object_mut(event)?
                .properties
                .insert("__passiveListener".into(), JsValue::Boolean(false));
            result?;
            if self.event_immediate_stopped(event)? {
                break;
            }
        }
        Ok(())
    }

    fn deliver_lifecycle_target(
        &mut self,
        receiver: ObjectId,
        event_type: &str,
        event: ObjectId,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        self.deliver_lifecycle_listeners(receiver, event_type, event, true, 2, steps)?;
        if !self.event_immediate_stopped(event)? {
            self.deliver_lifecycle_listeners(receiver, event_type, event, false, 2, steps)?;
        }
        Ok(())
    }

    /// Dispatch a bounded non-bubbling lifecycle event on document/window.
    pub fn dispatch_lifecycle_event(&mut self, name: &str) -> Result<(), JsError> {
        let Some(document) = self.dom_document else {
            return Ok(());
        };
        let receiver = match name {
            "readystatechange" | "DOMContentLoaded" => document,
            "load" => self.global_object,
            _ => return Err(JsError::type_error("unknown lifecycle event")),
        };
        let stop = self
            .allocate_lifecycle_method("stopPropagation", BuiltinFunction::EventStopPropagation)?;
        let immediate = self.allocate_lifecycle_method(
            "stopImmediatePropagation",
            BuiltinFunction::EventStopImmediatePropagation,
        )?;
        let prevent =
            self.allocate_lifecycle_method("preventDefault", BuiltinFunction::EventPreventDefault)?;
        let event = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("type".into(), JsValue::String(name.into())),
                // Historical lifecycle load target retained for compatibility.
                ("target".into(), JsValue::Object(document)),
                ("currentTarget".into(), JsValue::Null),
                ("eventPhase".into(), JsValue::Number(0.0)),
                ("bubbles".into(), JsValue::Boolean(false)),
                ("cancelable".into(), JsValue::Boolean(false)),
                ("composed".into(), JsValue::Boolean(false)),
                ("isTrusted".into(), JsValue::Boolean(true)),
                ("defaultPrevented".into(), JsValue::Boolean(false)),
                ("stopPropagation".into(), JsValue::Object(stop)),
                (
                    "stopImmediatePropagation".into(),
                    JsValue::Object(immediate),
                ),
                ("preventDefault".into(), JsValue::Object(prevent)),
                ("__stopPropagation".into(), JsValue::Boolean(false)),
                ("__stopImmediatePropagation".into(), JsValue::Boolean(false)),
            ]),
        )?;
        self.install_global_event_path(event, receiver)?;
        let mut steps = 0;
        let result = self.deliver_lifecycle_target(receiver, name, event, &mut steps);
        self.finish_event_dispatch(event)?;
        result
    }

    /// Dispatch a user-created Event on document/window. A document Event
    /// crosses window's capture and bubble listeners when appropriate.
    fn dispatch_global_custom_event(
        &mut self,
        event: ObjectId,
        receiver: ObjectId,
    ) -> Result<bool, JsError> {
        if self.dom_dispatch_depth >= 16 {
            return Err(JsError::execution_limit(
                "event dispatch recursion budget exceeded",
            ));
        }
        if !self
            .object(event)?
            .properties
            .get("__initialized")
            .is_some_and(JsValue::is_truthy)
        {
            return Err(JsError::type_error("event is not initialized"));
        }
        if self
            .object(event)?
            .properties
            .get("__dispatching")
            .is_some_and(JsValue::is_truthy)
        {
            return Err(JsError::type_error("event is already being dispatched"));
        }
        let name = self
            .object(event)?
            .properties
            .get("type")
            .cloned()
            .unwrap_or(JsValue::Undefined)
            .to_js_string();
        let bubbles = self
            .object(event)?
            .properties
            .get("bubbles")
            .is_some_and(JsValue::is_truthy);
        {
            let properties = &mut self.object_mut(event)?.properties;
            properties.insert("target".into(), JsValue::Object(receiver));
            properties.insert("__dispatching".into(), JsValue::Boolean(true));
            // A stop flag set before dispatch suppresses all callbacks on
            // this dispatch, and is cleared only when dispatch completes.
        }
        self.install_global_event_path(event, receiver)?;
        self.dom_dispatch_depth += 1;
        let mut steps = 0;
        let result = (|| {
            if self.event_propagation_stopped(event)? {
                return Ok(());
            }
            if Some(receiver) == self.dom_document {
                self.deliver_lifecycle_listeners(
                    self.global_object,
                    &name,
                    event,
                    true,
                    1,
                    &mut steps,
                )?;
                if self.event_propagation_stopped(event)? {
                    return Ok(());
                }
            }
            self.deliver_lifecycle_target(receiver, &name, event, &mut steps)?;
            if Some(receiver) == self.dom_document
                && bubbles
                && !self.event_propagation_stopped(event)?
            {
                self.deliver_lifecycle_listeners(
                    self.global_object,
                    &name,
                    event,
                    false,
                    3,
                    &mut steps,
                )?;
            }
            Ok(())
        })();
        self.dom_dispatch_depth -= 1;
        self.object_mut(event)?
            .properties
            .insert("__dispatching".into(), JsValue::Boolean(false));
        self.finish_event_dispatch(event)?;
        result?;
        Ok(!self
            .object(event)?
            .properties
            .get("defaultPrevented")
            .is_some_and(JsValue::is_truthy))
    }

    pub fn refresh_dom_snapshot(&mut self, elements: impl IntoIterator<Item = DomElementSnapshot>) {
        self.dom_ids.clear();
        for element in elements.into_iter().take(4096) {
            self.dom_ids.entry(element.id).or_insert(element.node);
            self.dom_text.insert(element.node, element.text_content);
            self.dom_attached.insert(element.node);
        }
    }
    /// Snapshot first-party Canvas 2D backing stores for the original image painter.
    pub fn canvas_frames(&self) -> Vec<CanvasFrame> {
        self.canvas_surfaces
            .iter()
            .map(|(&node, surface)| CanvasFrame {
                node: self.resolve_dom_node(node),
                width: surface.width,
                height: surface.height,
                pixels: surface.pixels.clone(),
            })
            .collect()
    }

    pub fn canvas_is_dirty(&self) -> bool {
        self.canvas_dirty
    }

    pub fn take_canvas_dirty(&mut self) -> bool {
        std::mem::take(&mut self.canvas_dirty)
    }

    fn canvas_dimensions(&self, node: usize) -> (u32, u32) {
        let attrs = self.dom_attributes.get(&node);
        let dimension = |name: &str, default: u32| -> u32 {
            attrs
                .and_then(|attrs| attrs.get(name))
                .and_then(|text| text.parse::<u32>().ok())
                .unwrap_or(default)
        };
        (dimension("width", 300), dimension("height", 150))
    }

    fn canvas_get_context(
        &mut self,
        receiver: JsValue,
        args: Vec<JsValue>,
    ) -> Result<CallOutcome, JsError> {
        let JsValue::Object(element) = receiver else {
            return Err(JsError::type_error("getContext requires canvas element"));
        };
        let ObjectKind::DomElement(node) = self.object(element)?.kind else {
            return Err(JsError::type_error("getContext requires canvas element"));
        };
        if self.dom_tags.get(&node).is_none_or(|tag| tag != "canvas") {
            return Err(JsError::type_error("getContext requires canvas element"));
        }
        if args.first().map(JsValue::to_js_string).as_deref() != Some("2d") {
            return Ok(CallOutcome::Value(JsValue::Null));
        }
        if let Some(&context) = self.canvas_contexts.get(&node) {
            return Ok(CallOutcome::Value(JsValue::Object(context)));
        }
        if self.canvas_contexts.len() >= 8 {
            return Err(JsError::execution_limit("canvas context count exceeded"));
        }
        let (width, height) = self.canvas_dimensions(node);
        let surface = CanvasSurface::create(width, height)?;
        let fill = self.allocate_lifecycle_method("fillRect", BuiltinFunction::CanvasFillRect)?;
        let clear =
            self.allocate_lifecycle_method("clearRect", BuiltinFunction::CanvasClearRect)?;
        let context = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("canvas".into(), JsValue::Object(element)),
                ("fillStyle".into(), JsValue::String("#000000".into())),
                ("fillRect".into(), JsValue::Object(fill)),
                ("clearRect".into(), JsValue::Object(clear)),
            ]),
        )?;
        self.canvas_contexts.insert(node, context);
        self.canvas_surfaces.insert(node, surface);
        self.canvas_dirty = true;
        Ok(CallOutcome::Value(JsValue::Object(context)))
    }

    fn canvas_rect(
        &mut self,
        receiver: JsValue,
        args: Vec<JsValue>,
        clear: bool,
    ) -> Result<CallOutcome, JsError> {
        let JsValue::Object(context) = receiver else {
            return Err(JsError::type_error(
                "Canvas 2D method requires context receiver",
            ));
        };
        let node = self
            .canvas_contexts
            .iter()
            .find_map(|(&node, &value)| (context == value).then_some(node))
            .ok_or_else(|| JsError::type_error("Canvas 2D method requires context receiver"))?;
        let color = if clear {
            None
        } else {
            let value = self
                .get_object_property(context, "fillStyle")?
                .to_js_string();
            Some(
                canvas_fill_color(&value)
                    .ok_or_else(|| JsError::type_error("unsupported Canvas 2D fillStyle"))?,
            )
        };
        self.canvas_surfaces
            .get_mut(&node)
            .expect("existing Canvas 2D context has backing store")
            .rect(&args, color);
        self.canvas_dirty = true;
        Ok(CallOutcome::Value(JsValue::Undefined))
    }

    /// Synchronize real parsed-node attributes at parser script boundaries.
    /// Detached/created attributes are kept by the VM across host commits.
    pub fn sync_dom_attributes(&mut self, node: usize, attributes: Vec<(String, String)>) {
        self.dom_attributes
            .insert(node, attributes.into_iter().collect());
    }

    fn control_text_length(&self, node: usize) -> Option<usize> {
        let tag = self.dom_tags.get(&node)?.as_str();
        if tag != "textarea" {
            if tag != "input" {
                return None;
            }
            let kind = self
                .dom_attributes
                .get(&node)
                .and_then(|attrs| attrs.get("type"))
                .map_or("text", String::as_str);
            if !matches!(kind, "text" | "search" | "tel" | "url" | "password") {
                return None;
            }
        }
        let value = self
            .dom_attributes
            .get(&node)
            .and_then(|attrs| attrs.get("value"))
            .map(String::as_str)
            .or_else(|| {
                if tag == "textarea" {
                    self.dom_text.get(&node).map(String::as_str)
                } else {
                    None
                }
            })
            .unwrap_or("");
        Some(value.encode_utf16().count())
    }

    pub fn dom_control_selection(&self, node: usize) -> Option<(usize, usize, u8)> {
        let len = self.control_text_length(node)?;
        let (start, end, direction) = self
            .dom_text_selections
            .get(&node)
            .copied()
            .unwrap_or((len, len, 0));
        let start = start.min(len);
        Some((start, end.min(len).max(start), direction))
    }

    pub fn sync_native_control_selection(
        &mut self,
        node: usize,
        start: usize,
        end: usize,
        backward: bool,
    ) {
        if let Some(len) = self.control_text_length(node) {
            let start = start.min(len);
            let end = end.min(len).max(start);
            self.dom_text_selections.insert(
                node,
                (
                    start,
                    end,
                    if backward {
                        2
                    } else if start != end {
                        1
                    } else {
                        0
                    },
                ),
            );
        }
    }

    /// Real HTML parser root, not an Element. Only paths reaching this node
    /// should propagate further to document and window.
    /// Page-owned scroll positions in CSS pixels. Once layout has run,
    /// getters/setters observe its actual scroll range, not raw requests.
    pub fn dom_scroll_offsets(&self) -> &HashMap<usize, i32> {
        &self.dom_scroll_tops
    }

    /// Reconcile pending JS scroll requests with fresh layout/resize bounds.
    pub fn sync_dom_scroll_limits(&mut self, limits: impl IntoIterator<Item = (usize, i32)>) {
        self.dom_scroll_limits.clear();
        self.dom_scroll_limits.extend(
            limits
                .into_iter()
                .take(4096)
                .map(|(node, max)| (node, max.max(0))),
        );
        self.dom_scroll_limits_known = true;
        self.dom_scroll_tops.retain(|node, top| {
            *top = (*top).clamp(0, self.dom_scroll_limits.get(node).copied().unwrap_or(0));
            *top > 0
        });
    }

    pub fn set_dom_scroll_top(&mut self, node: usize, top: i32) -> bool {
        let maximum = if self.dom_scroll_limits_known {
            self.dom_scroll_limits.get(&node).copied().unwrap_or(0)
        } else {
            i32::MAX
        };
        let value = top.clamp(0, maximum);
        if self.dom_scroll_tops.get(&node).copied().unwrap_or(0) == value {
            return false;
        }
        if value == 0 {
            self.dom_scroll_tops.remove(&node);
        } else if self.dom_scroll_tops.len() < 4096 || self.dom_scroll_tops.contains_key(&node) {
            self.dom_scroll_tops.insert(node, value);
        } else {
            return false;
        }
        self.scroll_dirty = true;
        true
    }

    pub fn take_scroll_dirty(&mut self) -> bool {
        std::mem::take(&mut self.scroll_dirty)
    }

    pub fn set_dom_document_root(&mut self, node: usize) {
        self.dom_document_root = Some(node);
    }

    fn path_reaches_document(&self, path: &[usize]) -> bool {
        self.dom_document_root.is_some_and(|root| {
            path.last().is_some_and(|last| {
                *last == root || self.dom_pending_parents.get(last) == Some(&root)
            })
        })
    }

    /// An element, its known ancestors, and a connected parser Document root.
    /// Skip non-element tree roots: they are represented by document itself.
    fn element_event_path(&self, node: usize) -> Result<Vec<usize>, JsError> {
        let mut path = vec![node];
        let mut cursor = self.dom_pending_parents.get(&node).copied();
        while let Some(parent) = cursor {
            if path.len() >= 64 {
                return Err(JsError::execution_limit("event path budget exceeded"));
            }
            if self.dom_document_root == Some(parent) {
                break;
            }
            if !self.dom_tags.contains_key(&parent) {
                break;
            }
            path.push(parent);
            cursor = self.dom_pending_parents.get(&parent).copied();
        }
        Ok(path)
    }

    pub fn sync_dom_existing_node(
        &mut self,
        node: usize,
        parent: Option<usize>,
        attrs: Vec<(String, String)>,
    ) {
        self.dom_attached.insert(node);
        if let Some(parent) = parent {
            self.dom_pending_parents.insert(node, parent);
        }
        self.sync_dom_attributes(node, attrs);
    }

    pub fn sync_dom_tag(&mut self, node: usize, tag: String) {
        self.dom_tags.insert(node, tag);
        // Legacy snapshots report HTML tags without namespaces.
        // Explicit foreign namespaces still replace this fallback.
        self.dom_namespaces
            .entry(node)
            .or_insert_with(|| Some("http://www.w3.org/1999/xhtml".to_owned()));
    }

    pub fn sync_dom_namespace(&mut self, node: usize, namespace_uri: Option<String>) {
        self.dom_namespaces.insert(node, namespace_uri);
    }

    pub fn sync_dom_children(&mut self, node: usize, children: Vec<usize>) {
        self.dom_children.insert(node, children);
    }

    /// Native textContent replacement detaches old children even when no
    /// removeChild operation was staged by the VM. Update weak snapshot roots
    /// before the next idle GC; retained descendants keep their own linkage.
    pub fn sync_dom_detached_node(&mut self, node: usize) -> Result<(), JsError> {
        self.dom_pending_parents.remove(&node);
        self.detach_dom_subtree(node)
    }

    pub fn sync_dom_comment(&mut self, node: usize, parent: Option<usize>, value: String) {
        self.dom_comment_nodes.insert(node);
        self.dom_text.insert(node, value);
        self.dom_attached.insert(node);
        if let Some(parent) = parent {
            self.dom_pending_parents.insert(node, parent);
        }
    }

    pub fn sync_dom_text_node(&mut self, node: usize, parent: Option<usize>, value: String) {
        self.dom_text_nodes.insert(node);
        self.dom_text.insert(node, value);
        self.dom_attached.insert(node);
        if let Some(parent) = parent {
            self.dom_pending_parents.insert(node, parent);
        }
    }
    /// A host may associate a newly committed synthetic element with its
    /// physical NodeId. This preserves JS object identity across later reads.
    pub fn bind_dom_node(&mut self, virtual_node: usize, physical_node: usize) {
        // Binding establishes native identity, not document connectivity.
        // A node may already have been detached in the same script task.
        let attached = self.dom_attached.remove(&virtual_node);
        self.dom_node_aliases.insert(virtual_node, physical_node);
        if let Some(top) = self.dom_scroll_tops.remove(&virtual_node) {
            self.dom_scroll_tops.insert(physical_node, top);
        }
        if let Some(&object) = self.dom_node_objects.get(&virtual_node) {
            self.dom_node_objects.insert(physical_node, object);
            self.heap[object.slot()].kind = match self.heap[object.slot()].kind {
                ObjectKind::DomElement(_) => ObjectKind::DomElement(physical_node),
                ObjectKind::DomCharacterData(_) => ObjectKind::DomCharacterData(physical_node),
                kind => kind,
            };
        }
        if let Some(list) = self.dom_node_lists.remove(&virtual_node) {
            self.dom_node_lists.insert(physical_node, list);
            self.heap[list.slot()].kind = ObjectKind::DomNodeList(physical_node);
        }
        for nodes in self.dom_query_lists.values_mut() {
            for node in nodes {
                if *node == virtual_node {
                    *node = physical_node;
                }
            }
        }
        if let Some(collection) = self.dom_html_collections.remove(&virtual_node) {
            self.dom_html_collections.insert(physical_node, collection);
            self.heap[collection.slot()].kind = ObjectKind::DomHtmlCollection(physical_node);
        }
        if let Some(list) = self.dom_class_lists.remove(&virtual_node) {
            self.dom_class_lists.insert(physical_node, list);
            self.heap[list.slot()].kind = ObjectKind::DomClassList(physical_node);
        }
        if let Some(style) = self.dom_styles.remove(&virtual_node) {
            self.dom_styles.insert(physical_node, style);
            self.heap[style.slot()].kind = ObjectKind::DomStyle(physical_node);
        }
        if let Some(children) = self.dom_children.remove(&virtual_node) {
            self.dom_children.insert(physical_node, children);
        }
        if let Some(parent) = self.dom_pending_parents.remove(&virtual_node) {
            self.dom_pending_parents.insert(physical_node, parent);
        }
        // Both ends of a staged native tree edge must use canonical IDs after
        // binding, including detached trees excluded from parser snapshots.
        for parent in self.dom_pending_parents.values_mut() {
            if *parent == virtual_node {
                *parent = physical_node;
            }
        }
        for children in self.dom_children.values_mut() {
            for child in children {
                if *child == virtual_node {
                    *child = physical_node;
                }
            }
        }
        if let Some(value) = self.dom_checked.remove(&virtual_node) {
            self.dom_checked.insert(physical_node, value);
        }
        if self.dom_changed_checks.remove(&virtual_node) {
            self.dom_changed_checks.insert(physical_node);
        }
        if let Some(attributes) = self.dom_attributes.remove(&virtual_node) {
            self.dom_attributes.insert(physical_node, attributes);
        }
        if let Some(tag) = self.dom_tags.remove(&virtual_node) {
            self.dom_tags.insert(physical_node, tag);
        }
        if let Some(namespace) = self.dom_namespaces.remove(&virtual_node) {
            self.dom_namespaces.insert(physical_node, namespace);
        }
        if let Some(text) = self.dom_text.remove(&virtual_node) {
            self.dom_text.insert(physical_node, text);
        }
        if self.dom_text_nodes.remove(&virtual_node) {
            self.dom_text_nodes.insert(physical_node);
        }
        if self.dom_comment_nodes.remove(&virtual_node) {
            self.dom_comment_nodes.insert(physical_node);
        }
        if attached {
            self.dom_attached.insert(physical_node);
        }
        if let Some(mut listeners) = self.dom_click_listeners.remove(&virtual_node) {
            self.dom_click_listeners
                .entry(physical_node)
                .or_default()
                .append(&mut listeners);
        }
        if let Some(mut listeners) = self.dom_click_capture_listeners.remove(&virtual_node) {
            self.dom_click_capture_listeners
                .entry(physical_node)
                .or_default()
                .append(&mut listeners);
        }
        let typed_keys = self
            .dom_typed_listeners
            .keys()
            .filter(|(node, _, _)| *node == virtual_node)
            .cloned()
            .collect::<Vec<_>>();
        for (node, name, capture) in typed_keys {
            if let Some(mut handlers) =
                self.dom_typed_listeners
                    .remove(&(node, name.clone(), capture))
            {
                self.dom_typed_listeners
                    .entry((physical_node, name, capture))
                    .or_default()
                    .append(&mut handlers);
            }
        }
        let option_keys = self
            .dom_listener_options
            .keys()
            .filter(|(node, _, _, _)| *node == virtual_node)
            .cloned()
            .collect::<Vec<_>>();
        for (node, event_type, capture, callback) in option_keys {
            if let Some(options) =
                self.dom_listener_options
                    .remove(&(node, event_type.clone(), capture, callback))
            {
                self.dom_listener_options
                    .insert((physical_node, event_type, capture, callback), options);
            }
        }
        if let Some(callback) = self.dom_onclick.remove(&virtual_node) {
            self.dom_onclick.insert(physical_node, callback);
        }
        if let Some(registration) = self.dom_onclick_registration.remove(&virtual_node) {
            self.dom_onclick_registration
                .insert(physical_node, registration);
        }
    }

    /// Native focus owns document.activeElement. Do not let script assignment
    /// replace this read-only live reference with a stale DOM wrapper.
    pub fn sync_native_active_element(&mut self, node: Option<usize>) -> Result<(), JsError> {
        self.dom_focused_node = node;
        let value = match node {
            Some(index) => JsValue::Object(self.dom_element_object(index)?),
            None => self
                .dom_document
                .and_then(|id| self.object(id).ok())
                .and_then(|doc| doc.properties.get("body").cloned())
                .unwrap_or(JsValue::Null),
        };
        if let Some(document) = self.dom_document {
            self.object_mut(document)?
                .properties
                .insert("activeElement".into(), value);
        }
        Ok(())
    }

    /// The host consumes script-triggered focus changes at the next paint
    /// boundary; native Tab/mouse updates do not mark this flag.
    pub fn take_programmatic_focus_change(&mut self) -> Option<Option<usize>> {
        std::mem::take(&mut self.dom_focus_dirty).then_some(self.dom_focused_node)
    }

    fn focusable_dom_element(&self, node: usize) -> bool {
        if !self.dom_attached.contains(&node) {
            return false;
        }
        let Some(tag) = self.dom_tags.get(&node).map(String::as_str) else {
            return false;
        };
        let attributes = self.dom_attributes.get(&node);
        let has = |key: &str| attributes.is_some_and(|attrs| attrs.contains_key(key));
        if has("disabled")
            || has("hidden")
            || (tag == "input"
                && attributes
                    .and_then(|a| a.get("type"))
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden")))
        {
            return false;
        }
        has("tabindex")
            || matches!(tag, "button" | "input" | "select" | "textarea" | "summary")
            || (matches!(tag, "a" | "area") && has("href"))
    }

    fn change_programmatic_dom_focus(&mut self, next: Option<usize>) -> Result<(), JsError> {
        if self.dom_focused_node == next {
            return Ok(());
        }
        if self.dom_focus_depth >= 8 {
            return Err(JsError::execution_limit(
                "nested DOM focus transition budget exceeded",
            ));
        }
        self.dom_focus_depth += 1;
        let previous = self.dom_focused_node;
        let result = (|| {
            self.sync_native_active_element(next)?;
            self.dom_focus_dirty = true;
            if let Some(previous) = previous {
                let path = self.element_event_path(previous)?;
                self.dispatch_dom_focus_path(&path, "blur")?;
                self.dispatch_dom_focus_path(&path, "focusout")?;
            }
            if let Some(next) = next {
                let path = self.element_event_path(next)?;
                self.dispatch_dom_focus_path(&path, "focus")?;
                self.dispatch_dom_focus_path(&path, "focusin")?;
            }
            Ok(())
        })();
        self.dom_focus_depth -= 1;
        result
    }

    /// Expose the parser-owned html root as document.documentElement.
    pub fn set_dom_document_element_node(&mut self, node: usize) -> Result<(), JsError> {
        let object = self.dom_element_object(node)?;
        if let Some(document) = self.dom_document {
            self.object_mut(document)?
                .properties
                .insert("documentElement".into(), JsValue::Object(object));
        }
        Ok(())
    }

    /// Expose the real parser-built HTML head without inventing an element.
    pub fn set_dom_head_node(&mut self, node: usize) -> Result<(), JsError> {
        let object = self.dom_element_object(node)?;
        if let Some(document) = self.dom_document {
            self.object_mut(document)?
                .properties
                .insert("head".into(), JsValue::Object(object));
        }
        self.dom_attached.insert(node);
        Ok(())
    }

    /// Expose the real tree-builder's body element as document.body.
    pub fn set_dom_body_node(&mut self, node: usize) -> Result<(), JsError> {
        let object = self.dom_element_object(node)?;
        if let Some(document) = self.dom_document {
            self.object_mut(document)?
                .properties
                .insert("body".into(), JsValue::Object(object));
        }
        self.dom_attached.insert(node);
        if let Some(document) = self.dom_document
            && self.object(document)?.properties.get("activeElement") == Some(&JsValue::Null)
        {
            self.object_mut(document)?
                .properties
                .insert("activeElement".into(), JsValue::Object(object));
        }
        Ok(())
    }
    pub fn resolve_dom_node(&self, node: usize) -> usize {
        self.dom_node_aliases.get(&node).copied().unwrap_or(node)
    }

    fn allocate_virtual_dom_node(&mut self) -> Result<usize, JsError> {
        // Bound outstanding, uncommitted native identities, not the lifetime
        // number of creations. Never recycle an ID still held by a host queue.
        if self.dom_operations.len() >= 256
            || self.next_virtual_dom_node >= usize::MAX / 2
            || self
                .dom_node_objects
                .keys()
                .filter(|node| **node > usize::MAX / 2 && !self.dom_node_aliases.contains_key(node))
                .take(256)
                .count()
                >= 256
        {
            return Err(JsError::execution_limit("dynamic DOM node budget exceeded"));
        }
        let node = usize::MAX - self.next_virtual_dom_node;
        self.next_virtual_dom_node += 1;
        Ok(node)
    }

    /// Native roots after a validated JS sweep. Views and static queries may
    /// own native nodes which have never acquired a JavaScript wrapper.
    pub fn native_dom_roots(&self) -> Vec<usize> {
        self.dom_node_objects
            .keys()
            .copied()
            .chain(self.dom_query_lists.values().flatten().copied())
            .chain(self.dom_tag_collections.values().map(|(root, _)| *root))
            .chain(self.dom_class_lists.keys().copied())
            .chain(self.dom_styles.keys().copied())
            .chain(self.dom_node_lists.keys().copied())
            .chain(self.dom_html_collections.keys().copied())
            .map(|node| self.resolve_dom_node(node))
            .filter(|node| *node <= usize::MAX / 2)
            .collect()
    }

    /// Release weak snapshots of native nodes reclaimed by the page host.
    /// The host must preserve all native_dom_roots and their tree components.
    pub fn forget_collected_native_nodes(&mut self, nodes: &[usize]) {
        let forgotten_nodes = nodes.iter().copied().collect();
        self.prune_native_dom_metadata(&forgotten_nodes);
    }

    fn prune_native_dom_metadata(&mut self, forgotten_nodes: &std::collections::HashSet<usize>) {
        if !forgotten_nodes.is_empty() {
            self.dom_node_aliases.retain(|from, to| {
                !forgotten_nodes.contains(from) && !forgotten_nodes.contains(to)
            });
            self.dom_ids
                .retain(|_, node| !forgotten_nodes.contains(node));
            self.dom_pending_ids
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_pending_parents.retain(|node, parent| {
                !forgotten_nodes.contains(node) && !forgotten_nodes.contains(parent)
            });
            self.dom_children.retain(|node, children| {
                if forgotten_nodes.contains(node) {
                    return false;
                }
                children.retain(|child| !forgotten_nodes.contains(child));
                true
            });
            self.dom_text
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_attributes
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_checked
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_changed_checks
                .retain(|node| !forgotten_nodes.contains(node));
            self.dom_tags
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_namespaces
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_text_nodes
                .retain(|node| !forgotten_nodes.contains(node));
            self.dom_comment_nodes
                .retain(|node| !forgotten_nodes.contains(node));
            self.dom_attached
                .retain(|node| !forgotten_nodes.contains(node));
            self.dom_scroll_tops
                .retain(|node, _| !forgotten_nodes.contains(node));
            self.dom_scroll_limits
                .retain(|node, _| !forgotten_nodes.contains(node));
        }
    }

    pub fn take_dom_operations(&mut self) -> Vec<DomOperation> {
        self.dom_mutations.clear();
        std::mem::take(&mut self.dom_operations)
    }
    pub fn take_dom_mutations(&mut self) -> Vec<DomTextMutation> {
        std::mem::take(&mut self.dom_mutations)
    }

    /// Dispatch a click on one element, without an ancestor path.
    pub fn dispatch_dom_click(&mut self, node: usize) -> Result<bool, JsError> {
        self.dispatch_dom_click_path(&[node])
    }

    /// Capture for an Element event whose ancestry reaches the real Document.
    /// window -> document -> element ancestors, even when bubbles is false.
    fn deliver_element_global_capture(
        &mut self,
        event: ObjectId,
        event_type: &str,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        self.deliver_lifecycle_listeners(self.global_object, event_type, event, true, 1, steps)?;
        if !self.event_propagation_stopped(event)?
            && let Some(document) = self.dom_document
        {
            self.deliver_lifecycle_listeners(document, event_type, event, true, 1, steps)?;
        }
        Ok(())
    }

    /// Bubble for an Element event through document -> window.
    fn deliver_element_global_bubble(
        &mut self,
        event: ObjectId,
        event_type: &str,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        if let Some(document) = self.dom_document {
            self.deliver_lifecycle_listeners(document, event_type, event, false, 3, steps)?;
        }
        if !self.event_propagation_stopped(event)? {
            self.deliver_lifecycle_listeners(
                self.global_object,
                event_type,
                event,
                false,
                3,
                steps,
            )?;
        }
        Ok(())
    }

    /// Native hit testing must include window/document-only click handlers.
    pub fn has_dom_click_path_listener(&self, path: &[usize]) -> bool {
        path.iter().any(|&node| self.has_dom_click_listener(node))
            || (self.path_reaches_document(path)
                && [self.global_object]
                    .into_iter()
                    .chain(self.dom_document)
                    .any(|receiver| {
                        [true, false].into_iter().any(|capture| {
                            self.lifecycle_listeners
                                .get(&(receiver, "click".to_owned(), capture))
                                .is_some_and(|handlers| !handlers.is_empty())
                        })
                    }))
    }

    /// Deliver a trusted click from the native hit-tested page engine.
    /// Programmatic Element.click() uses the same original dispatch path,
    /// but is marked untrusted by the internal entrypoint.
    pub fn dispatch_dom_click_path(&mut self, path: &[usize]) -> Result<bool, JsError> {
        Ok(self.dispatch_dom_click_path_with_result(path)?.handled)
    }

    /// The native browser must inspect cancellation before performing an
    /// anchor's default navigation action.
    pub fn dispatch_dom_click_path_with_result(
        &mut self,
        path: &[usize],
    ) -> Result<DomClickDispatch, JsError> {
        self.dispatch_dom_click_path_with_trust(path, true)
    }

    fn click_dispatch_result(
        &self,
        event: ObjectId,
        handled: bool,
    ) -> Result<DomClickDispatch, JsError> {
        Ok(DomClickDispatch {
            handled,
            default_prevented: self
                .object(event)?
                .properties
                .get("defaultPrevented")
                .is_some_and(JsValue::is_truthy),
        })
    }

    fn dispatch_dom_click_path_with_trust(
        &mut self,
        path: &[usize],
        trusted: bool,
    ) -> Result<DomClickDispatch, JsError> {
        if let Some(&node) = path.first()
            && self.checkable_input(node)
        {
            return self.click_choice(node, path, trusted);
        }
        self.dispatch_dom_native_event_path(path, "click", true, true, trusted, None)
    }

    /// Host-generated focus transitions reuse the original EventTarget
    /// capture/target/bubble machinery, with DOM-compliant bubbling flags.
    pub fn dispatch_dom_focus_path(&mut self, path: &[usize], name: &str) -> Result<(), JsError> {
        if !matches!(name, "focus" | "blur" | "focusin" | "focusout") {
            return Err(JsError::type_error("unsupported native focus event"));
        }
        self.dispatch_dom_native_event_path(
            path,
            name,
            matches!(name, "focusin" | "focusout"),
            false,
            true,
            None,
        )?;
        Ok(())
    }

    /// Native text input uses the same original EventTarget dispatch, not
    /// synthetic JavaScript eval. beforeinput is cancelable; input is not.
    pub fn dispatch_dom_text_input_path(
        &mut self,
        path: &[usize],
        before: bool,
    ) -> Result<DomClickDispatch, JsError> {
        self.dispatch_dom_native_event_path(
            path,
            if before { "beforeinput" } else { "input" },
            true,
            before,
            true,
            None,
        )
    }

    /// A browser-owned keyboard event, delivered through the same listener
    /// path as click while exposing the KeyboardEvent fields used by pages.
    pub fn dispatch_dom_keyboard_path(
        &mut self,
        path: &[usize],
        input: NativeKeyboardInput<'_>,
    ) -> Result<DomClickDispatch, JsError> {
        self.dispatch_dom_native_event_path(
            path,
            if input.down { "keydown" } else { "keyup" },
            true,
            true,
            true,
            Some(NativeEventData::Keyboard(input)),
        )
    }

    pub fn dispatch_dom_submit_path(
        &mut self,
        path: &[usize],
        submitter: Option<usize>,
    ) -> Result<DomClickDispatch, JsError> {
        self.dispatch_dom_native_event_path(
            path,
            "submit",
            true,
            true,
            true,
            Some(NativeEventData::Submit(submitter)),
        )
    }

    pub fn dispatch_dom_toggle_path(
        &mut self,
        path: &[usize],
        open: bool,
    ) -> Result<DomClickDispatch, JsError> {
        self.dispatch_dom_native_event_path(
            path,
            "toggle",
            false,
            false,
            true,
            Some(NativeEventData::Toggle(open)),
        )
    }

    fn dispatch_dom_native_event_path(
        &mut self,
        path: &[usize],
        event_type: &str,
        bubbles: bool,
        cancelable: bool,
        trusted: bool,
        data: Option<NativeEventData<'_>>,
    ) -> Result<DomClickDispatch, JsError> {
        if path.is_empty() || (event_type == "click" && !self.has_dom_click_path_listener(path)) {
            return Ok(DomClickDispatch {
                handled: false,
                default_prevented: false,
            });
        }
        let target = path[0];
        let target_object = self.dom_element_object(target)?;
        let stop = self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.object_prototype),
            HashMap::from([
                ("name".into(), JsValue::String("stopPropagation".into())),
                ("length".into(), JsValue::Number(0.0)),
            ]),
            Some(FunctionObject {
                implementation: FunctionImplementation::Builtin(
                    BuiltinFunction::EventStopPropagation,
                ),
            }),
        )?;
        let prevent = self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.object_prototype),
            HashMap::from([
                ("name".into(), JsValue::String("preventDefault".into())),
                ("length".into(), JsValue::Number(0.0)),
            ]),
            Some(FunctionObject {
                implementation: FunctionImplementation::Builtin(
                    BuiltinFunction::EventPreventDefault,
                ),
            }),
        )?;
        let immediate = self.allocate_lifecycle_method(
            "stopImmediatePropagation",
            BuiltinFunction::EventStopImmediatePropagation,
        )?;
        let event = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("type".into(), JsValue::String(event_type.into())),
                ("target".into(), JsValue::Object(target_object)),
                ("currentTarget".into(), JsValue::Null),
                ("bubbles".into(), JsValue::Boolean(bubbles)),
                ("cancelable".into(), JsValue::Boolean(cancelable)),
                ("composed".into(), JsValue::Boolean(true)),
                ("isTrusted".into(), JsValue::Boolean(trusted)),
                ("defaultPrevented".into(), JsValue::Boolean(false)),
                ("eventPhase".into(), JsValue::Number(0.0)),
                ("stopPropagation".into(), JsValue::Object(stop)),
                (
                    "stopImmediatePropagation".into(),
                    JsValue::Object(immediate),
                ),
                ("preventDefault".into(), JsValue::Object(prevent)),
                ("__stopPropagation".into(), JsValue::Boolean(false)),
                ("__stopImmediatePropagation".into(), JsValue::Boolean(false)),
            ]),
        )?;
        if let Some(NativeEventData::Toggle(open)) = data {
            let properties = &mut self.object_mut(event)?.properties;
            properties.insert(
                "oldState".into(),
                JsValue::String(if open { "closed" } else { "open" }.into()),
            );
            properties.insert(
                "newState".into(),
                JsValue::String(if open { "open" } else { "closed" }.into()),
            );
            properties.insert("composed".into(), JsValue::Boolean(false));
        }
        if let Some(NativeEventData::Submit(submitter)) = data {
            let value = match submitter {
                Some(id) => JsValue::Object(self.dom_element_object(id)?),
                None => JsValue::Null,
            };
            self.object_mut(event)?
                .properties
                .insert("submitter".into(), value);
        }
        if let Some(NativeEventData::Keyboard(NativeKeyboardInput {
            key,
            code,
            shift,
            ctrl,
            repeat,
            ..
        })) = data
        {
            let properties = &mut self.object_mut(event)?.properties;
            properties.insert("key".into(), JsValue::String(key.into()));
            properties.insert("code".into(), JsValue::String(code.into()));
            properties.insert("shiftKey".into(), JsValue::Boolean(shift));
            properties.insert("ctrlKey".into(), JsValue::Boolean(ctrl));
            properties.insert("altKey".into(), JsValue::Boolean(false));
            properties.insert("metaKey".into(), JsValue::Boolean(false));
            properties.insert("repeat".into(), JsValue::Boolean(repeat));
        }
        self.install_element_event_path(event, path)?;
        let mut steps = 0;
        let mut handled = true;
        let connected = self.path_reaches_document(path);
        if connected {
            self.deliver_element_global_capture(event, event_type, &mut steps)?;
            if self.event_propagation_stopped(event)? {
                self.finish_event_dispatch(event)?;
                return self.click_dispatch_result(event, handled);
            }
        }
        for &node in path.iter().take(64).skip(1).rev() {
            handled |=
                self.deliver_element_listeners(event, node, event_type, true, 1, &mut steps)?;
            if self.event_propagation_stopped(event)? {
                self.finish_event_dispatch(event)?;
                return self.click_dispatch_result(event, handled);
            }
        }
        handled |=
            self.deliver_element_listeners(event, target, event_type, true, 2, &mut steps)?;
        if !self.event_immediate_stopped(event)? {
            handled |=
                self.deliver_element_listeners(event, target, event_type, false, 2, &mut steps)?;
        }
        if bubbles && !self.event_propagation_stopped(event)? {
            for &node in path.iter().take(64).skip(1) {
                handled |=
                    self.deliver_element_listeners(event, node, event_type, false, 3, &mut steps)?;
                if self.event_propagation_stopped(event)? {
                    break;
                }
            }
            if connected && !self.event_propagation_stopped(event)? {
                self.deliver_element_global_bubble(event, event_type, &mut steps)?;
            }
        }
        self.finish_event_dispatch(event)?;
        self.click_dispatch_result(event, handled)
    }

    /// Bounded synchronous EventTarget.dispatchEvent for original DOM element
    /// listeners, including click listeners installed by the existing API.
    /// No default browser activation occurs.
    fn dispatch_custom_event(&mut self, event: ObjectId, path: &[usize]) -> Result<bool, JsError> {
        if self.dom_dispatch_depth >= 16 {
            return Err(JsError::execution_limit(
                "event dispatch recursion budget exceeded",
            ));
        }
        if !self
            .object(event)?
            .properties
            .get("__initialized")
            .is_some_and(JsValue::is_truthy)
        {
            return Err(JsError::type_error("event is not initialized"));
        }
        if matches!(
            self.object(event)?.properties.get("__dispatching"),
            Some(JsValue::Boolean(true))
        ) {
            return Err(JsError::type_error("event is already being dispatched"));
        }
        let event_type = self
            .object(event)?
            .properties
            .get("type")
            .cloned()
            .unwrap_or(JsValue::Undefined)
            .to_js_string();
        let bubbles = self
            .object(event)?
            .properties
            .get("bubbles")
            .is_some_and(JsValue::is_truthy);
        if let Some(target) = path.first().copied() {
            let object = self.dom_any_node_object(target)?;
            self.object_mut(event)?
                .properties
                .insert("target".into(), JsValue::Object(object));
        }
        self.object_mut(event)?
            .properties
            .insert("__dispatching".into(), JsValue::Boolean(true));
        // Keep pre-dispatch stopPropagation/cancelBubble state until the
        // completion cleanup, rather than resetting it before delivery.
        self.install_element_event_path(event, path)?;
        self.dom_dispatch_depth += 1;
        let result = self.dispatch_custom_event_inner(event, path, &event_type, bubbles);
        self.dom_dispatch_depth -= 1;
        self.object_mut(event)?
            .properties
            .insert("__dispatching".into(), JsValue::Boolean(false));
        self.finish_event_dispatch(event)?;
        result?;
        let canceled = self
            .object(event)?
            .properties
            .get("defaultPrevented")
            .is_some_and(JsValue::is_truthy);
        Ok(!canceled)
    }

    fn dispatch_custom_event_inner(
        &mut self,
        event: ObjectId,
        path: &[usize],
        event_type: &str,
        bubbles: bool,
    ) -> Result<(), JsError> {
        let Some(&target) = path.first() else {
            return Ok(());
        };
        if self.event_propagation_stopped(event)? {
            return Ok(());
        }
        let mut steps = 0usize;
        let connected = self.path_reaches_document(path);
        if connected {
            self.deliver_element_global_capture(event, event_type, &mut steps)?;
            if self.event_propagation_stopped(event)? {
                return Ok(());
            }
        }
        for &node in path.iter().take(64).skip(1).rev() {
            self.deliver_element_listeners(event, node, event_type, true, 1, &mut steps)?;
            if self.event_propagation_stopped(event)? {
                return Ok(());
            }
        }
        self.deliver_element_listeners(event, target, event_type, true, 2, &mut steps)?;
        if !self.event_immediate_stopped(event)? {
            self.deliver_element_listeners(event, target, event_type, false, 2, &mut steps)?;
        }
        if !bubbles || self.event_propagation_stopped(event)? {
            return Ok(());
        }
        for &node in path.iter().take(64).skip(1) {
            self.deliver_element_listeners(event, node, event_type, false, 3, &mut steps)?;
            if self.event_propagation_stopped(event)? {
                break;
            }
        }
        if connected && !self.event_propagation_stopped(event)? {
            self.deliver_element_global_bubble(event, event_type, &mut steps)?;
        }
        Ok(())
    }

    /// Make a previously detached subtree discoverable through getElementById
    /// within the current script, without waiting for host operation replay.
    fn attach_dom_subtree(&mut self, root: usize) {
        let mut by_parent: HashMap<usize, Vec<usize>> = HashMap::new();
        for (&node, &parent) in &self.dom_pending_parents {
            by_parent.entry(parent).or_default().push(node);
        }
        let mut visited = std::collections::HashSet::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !visited.insert(node) {
                continue;
            }
            self.dom_attached.insert(node);
            if let Some(id) = self.dom_pending_ids.get(&node).cloned().or_else(|| {
                self.dom_attributes
                    .get(&node)
                    .and_then(|attrs| attrs.get("id"))
                    .cloned()
            }) && !id.is_empty()
            {
                self.dom_ids.insert(id, node);
            }
            if visited.len() >= 20_000 {
                break;
            }
            if let Some(children) = by_parent.get(&node) {
                stack.extend(children.iter().copied());
            }
        }
    }

    fn detach_dom_subtree(&mut self, root: usize) -> Result<(), JsError> {
        for children in self.dom_children.values_mut() {
            children.retain(|&node| node != root);
        }
        let mut by_parent: HashMap<usize, Vec<usize>> = HashMap::new();
        for (&child, &parent) in &self.dom_pending_parents {
            by_parent.entry(parent).or_default().push(child);
        }
        let mut visited = std::collections::HashSet::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !visited.insert(node) {
                continue;
            }
            if visited.len() > 20_000 {
                return Err(JsError::execution_limit("DOM subtree limit exceeded"));
            }
            if let Some(children) = by_parent.get(&node) {
                stack.extend(children.iter().copied());
            }
        }
        self.dom_attached.retain(|node| !visited.contains(node));
        self.dom_ids.retain(|_, node| !visited.contains(node));
        Ok(())
    }

    fn dom_any_node_object(&mut self, node: usize) -> Result<ObjectId, JsError> {
        if let Some(&existing) = self.dom_node_objects.get(&node) {
            return Ok(existing);
        }
        let comment = self.dom_comment_nodes.contains(&node);
        if comment || self.dom_text_nodes.contains(&node) {
            let text = self.dom_text.get(&node).cloned().unwrap_or_default();
            let object = self.allocate_object(
                ObjectKind::DomCharacterData(node),
                Some(self.node_interface_prototype(if comment { "Comment" } else { "Text" })?),
                HashMap::from([
                    ("data".into(), JsValue::String(text.clone())),
                    ("nodeValue".into(), JsValue::String(text.clone())),
                    ("textContent".into(), JsValue::String(text)),
                    (
                        "nodeType".into(),
                        JsValue::Number(if comment { 8.0 } else { 3.0 }),
                    ),
                ]),
            )?;
            self.dom_node_objects.insert(node, object);
            return Ok(object);
        }
        self.dom_element_object(node)
    }

    fn dom_style_object(&mut self, node: usize) -> Result<ObjectId, JsError> {
        if let Some(&style) = self.dom_styles.get(&node) {
            return Ok(style);
        }
        let mut methods = HashMap::new();
        for (name, builtin, length) in [
            ("setProperty", BuiltinFunction::DomStyleSetProperty, 2.0),
            (
                "getPropertyValue",
                BuiltinFunction::DomStyleGetPropertyValue,
                1.0,
            ),
            (
                "removeProperty",
                BuiltinFunction::DomStyleRemoveProperty,
                1.0,
            ),
        ] {
            let function = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(function)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            methods.insert(name.into(), JsValue::Object(function));
        }
        let object = self.allocate_object(
            ObjectKind::DomStyle(node),
            Some(self.object_prototype),
            methods,
        )?;
        self.dom_styles.insert(node, object);
        Ok(object)
    }

    /// Read the bounded CSS declaration list without splitting semicolons
    /// inside quoted strings, escaped sequences or balanced parentheses.
    /// The CSS engine remains authoritative for selector/layout semantics.
    fn dom_style_declarations(&self, node: usize) -> Vec<(String, String)> {
        let css = self
            .dom_attributes
            .get(&node)
            .and_then(|attrs| attrs.get("style"))
            .map_or("", String::as_str);
        let mut declarations: Vec<(String, String)> = Vec::new();
        let mut chunks = Vec::new();
        let mut start = 0usize;
        let mut quote = None;
        let mut escaped = false;
        let mut depth = 0usize;
        for (index, ch) in css.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
                continue;
            }
            match ch {
                '\'' | '"' => quote = Some(ch),
                '(' => depth = (depth + 1).min(32),
                ')' => depth = depth.saturating_sub(1),
                ';' if depth == 0 => {
                    chunks.push(&css[start..index]);
                    start = index + ch.len_utf8();
                    if chunks.len() >= 128 {
                        break;
                    }
                }
                _ => {}
            }
        }
        if chunks.len() < 128 {
            chunks.push(&css[start..]);
        }
        for chunk in chunks {
            let Some((name, value)) = chunk.split_once(':') else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            let value = value.trim().to_owned();
            if let Some((_, old)) = declarations.iter_mut().find(|(k, _)| k == &name) {
                *old = value;
            } else {
                declarations.push((name, value));
            }
        }
        declarations
    }

    fn style_property_name(name: &str) -> String {
        let mut output = String::new();
        for c in name.chars() {
            if c.is_ascii_uppercase() {
                output.push('-');
                output.push(c.to_ascii_lowercase());
            } else {
                output.push(c);
            }
        }
        output
    }

    fn set_dom_style_property(
        &mut self,
        node: usize,
        name: &str,
        value: Option<String>,
    ) -> Result<String, JsError> {
        if name.len() > 128
            || name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(JsError::type_error("unsupported CSS property name"));
        }
        let mut declarations = self.dom_style_declarations(node);
        let original = declarations
            .iter()
            .find(|(key, _)| key == name)
            .map_or_else(String::new, |(_, v)| v.clone());
        declarations.retain(|(key, _)| key != name);
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            declarations.push((name.into(), value));
        }
        let css = declarations
            .iter()
            .map(|(key, value)| format!("{key}: {value}"))
            .collect::<Vec<_>>()
            .join("; ");
        self.stage_dom_attribute(node, "style", css)?;
        Ok(original)
    }

    fn html_collection_nodes(&self, parent: usize) -> Vec<usize> {
        self.dom_children
            .get(&parent)
            .into_iter()
            .flatten()
            .copied()
            .filter(|node| self.dom_tags.contains_key(node))
            .collect()
    }

    fn html_collection_named(&self, parent: usize, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        self.html_collection_nodes(parent).into_iter().find(|node| {
            self.dom_attributes.get(node).is_some_and(|attrs| {
                attrs.get("id").is_some_and(|id| id == name)
                    || attrs.get("name").is_some_and(|value| value == name)
            })
        })
    }

    fn elements_by_tag(&self, root: usize, tag: &str) -> Vec<usize> {
        let mut matches = Vec::new();
        let mut stack = self.dom_children.get(&root).cloned().unwrap_or_default();
        stack.reverse();
        let mut visited = std::collections::HashSet::new();
        while let Some(node) = stack.pop() {
            if !visited.insert(node) || visited.len() > 20_000 {
                break;
            }
            if self
                .dom_tags
                .get(&node)
                .is_some_and(|name| tag == "*" || name.eq_ignore_ascii_case(tag))
            {
                matches.push(node);
            }
            if let Some(children) = self.dom_children.get(&node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        matches
    }

    fn dom_tag_collection_object(&mut self, root: usize, tag: String) -> Result<ObjectId, JsError> {
        let item = self.allocate_lifecycle_method("item", BuiltinFunction::DomNodeListItem)?;
        self.object_mut(item)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let collection = self.allocate_object(
            ObjectKind::DomTagCollection,
            Some(self.object_prototype),
            HashMap::from([("item".into(), JsValue::Object(item))]),
        )?;
        self.dom_tag_collections.insert(collection, (root, tag));
        Ok(collection)
    }

    fn dom_html_collection_object(&mut self, parent: usize) -> Result<ObjectId, JsError> {
        if let Some(&collection) = self.dom_html_collections.get(&parent) {
            return Ok(collection);
        }
        let item = self.allocate_lifecycle_method("item", BuiltinFunction::DomNodeListItem)?;
        self.object_mut(item)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let named = self
            .allocate_lifecycle_method("namedItem", BuiltinFunction::DomHtmlCollectionNamedItem)?;
        self.object_mut(named)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let object = self.allocate_object(
            ObjectKind::DomHtmlCollection(parent),
            Some(self.object_prototype),
            HashMap::from([
                ("item".into(), JsValue::Object(item)),
                ("namedItem".into(), JsValue::Object(named)),
            ]),
        )?;
        self.dom_html_collections.insert(parent, object);
        Ok(object)
    }

    fn selector_chain_matches(
        &self,
        node: usize,
        root: usize,
        sequence: &[(selectors::Compound<'_>, bool)],
    ) -> bool {
        selectors::matches_chain(
            node,
            root,
            sequence,
            |id| self.dom_pending_parents.get(&id).copied(),
            |id, selector| {
                self.dom_tags
                    .get(&id)
                    .is_some_and(|tag| selector.matches(tag, self.dom_attributes.get(&id)))
            },
        )
    }

    fn query_descendants(&self, root: usize, selector: &str) -> Result<Vec<usize>, JsError> {
        let groups = Self::selector_groups(selector)?;
        let mut matches = Vec::new();
        let mut stack = self.dom_children.get(&root).cloned().unwrap_or_default();
        stack.reverse();
        let mut visited = std::collections::HashSet::new();
        while let Some(node) = stack.pop() {
            if !visited.insert(node) || visited.len() > 20_000 {
                break;
            }
            if groups
                .iter()
                .any(|group| self.selector_chain_matches(node, root, group))
            {
                matches.push(node);
                if matches.len() >= 4096 {
                    break;
                }
            }
            if let Some(children) = self.dom_children.get(&node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        Ok(matches)
    }

    fn static_node_list(&mut self, nodes: Vec<usize>) -> Result<ObjectId, JsError> {
        let item = self.allocate_lifecycle_method("item", BuiltinFunction::DomNodeListItem)?;
        self.object_mut(item)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let list = self.allocate_object(
            ObjectKind::DomQueryNodeList,
            Some(self.object_prototype),
            HashMap::from([("item".into(), JsValue::Object(item))]),
        )?;
        self.dom_query_lists.insert(list, nodes);
        Ok(list)
    }

    fn dom_node_list_object(&mut self, node: usize) -> Result<ObjectId, JsError> {
        if let Some(&existing) = self.dom_node_lists.get(&node) {
            return Ok(existing);
        }
        let item = self.allocate_lifecycle_method("item", BuiltinFunction::DomNodeListItem)?;
        self.object_mut(item)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let object = self.allocate_object(
            ObjectKind::DomNodeList(node),
            Some(self.object_prototype),
            HashMap::from([("item".into(), JsValue::Object(item))]),
        )?;
        self.dom_node_lists.insert(node, object);
        Ok(object)
    }

    fn stage_dom_move(&mut self, parent: usize, child: usize, reference: Option<usize>) {
        for children in self.dom_children.values_mut() {
            children.retain(|&existing| existing != child);
        }
        let siblings = self.dom_children.entry(parent).or_default();
        let position = reference.and_then(|ref_id| siblings.iter().position(|&n| n == ref_id));
        if let Some(position) = position {
            siblings.insert(position, child);
        } else {
            siblings.push(child);
        }
        self.dom_pending_parents.insert(child, parent);
    }

    fn dom_class_list_object(&mut self, node: usize) -> Result<ObjectId, JsError> {
        if let Some(&object) = self.dom_class_lists.get(&node) {
            return Ok(object);
        }
        let mut methods = HashMap::new();
        for (name, builtin, length) in [
            ("add", BuiltinFunction::DomClassAdd, 1.0),
            ("remove", BuiltinFunction::DomClassRemove, 1.0),
            ("contains", BuiltinFunction::DomClassContains, 1.0),
            ("toggle", BuiltinFunction::DomClassToggle, 1.0),
        ] {
            let function = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(function)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            methods.insert(name.to_owned(), JsValue::Object(function));
        }
        let list = self.allocate_object(
            ObjectKind::DomClassList(node),
            Some(self.object_prototype),
            methods,
        )?;
        self.dom_class_lists.insert(node, list);
        Ok(list)
    }

    fn class_tokens(&self, node: usize) -> Vec<String> {
        self.dom_attributes
            .get(&node)
            .and_then(|attrs| attrs.get("class"))
            .map(|value| value.split_ascii_whitespace().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    fn stage_dom_attribute(
        &mut self,
        node: usize,
        name: &str,
        value: String,
    ) -> Result<(), JsError> {
        if self.dom_operations.len() >= 256 || value.len() > 64 * 1024 {
            return Err(JsError::execution_limit(
                "DOM attribute mutation budget exceeded",
            ));
        }
        self.observe_attribute(node, name)?;
        self.dom_attributes
            .entry(node)
            .or_default()
            .insert(name.to_owned(), value.clone());
        self.dom_operations.push(DomOperation::SetAttribute {
            node,
            name: name.to_owned(),
            value,
        });
        Ok(())
    }

    fn dom_element_object(&mut self, node: usize) -> Result<ObjectId, JsError> {
        if let Some(&id) = self.dom_node_objects.get(&node) {
            return Ok(id);
        }
        let id = self
            .dom_ids
            .iter()
            .find_map(|(id, &value)| (value == node).then_some(id.clone()))
            .or_else(|| self.dom_pending_ids.get(&node).cloned())
            .unwrap_or_default();
        let listener = self
            .allocate_lifecycle_method("addEventListener", BuiltinFunction::DomAddEventListener)?;
        let remove_listener = self.allocate_lifecycle_method(
            "removeEventListener",
            BuiltinFunction::DomRemoveEventListener,
        )?;
        let append_many = self.allocate_lifecycle_method("append", BuiltinFunction::DomAppend)?;
        self.object_mut(append_many)?
            .properties
            .insert("length".into(), JsValue::Number(0.0));
        let remove_self =
            self.allocate_lifecycle_method("remove", BuiltinFunction::DomRemoveSelf)?;
        let dispatch =
            self.allocate_lifecycle_method("dispatchEvent", BuiltinFunction::DomDispatchEvent)?;
        self.object_mut(dispatch)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let set_selection = self.allocate_lifecycle_method(
            "setSelectionRange",
            BuiltinFunction::DomSetSelectionRange,
        )?;
        let set_attr =
            self.allocate_lifecycle_method("setAttribute", BuiltinFunction::DomSetAttribute)?;
        let get_attr =
            self.allocate_lifecycle_method("getAttribute", BuiltinFunction::DomGetAttribute)?;
        let has_attr =
            self.allocate_lifecycle_method("hasAttribute", BuiltinFunction::DomHasAttribute)?;
        self.object_mut(has_attr)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let has_attrs =
            self.allocate_lifecycle_method("hasAttributes", BuiltinFunction::DomHasAttributes)?;
        self.object_mut(has_attrs)?
            .properties
            .insert("length".into(), JsValue::Number(0.0));
        let by_tag = self.allocate_lifecycle_method(
            "getElementsByTagName",
            BuiltinFunction::DomGetElementsByTagName,
        )?;
        self.object_mut(by_tag)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let query =
            self.allocate_lifecycle_method("querySelector", BuiltinFunction::DomQuerySelector)?;
        let query_all = self
            .allocate_lifecycle_method("querySelectorAll", BuiltinFunction::DomQuerySelectorAll)?;
        self.object_mut(query)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        self.object_mut(query_all)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let matches = self.allocate_lifecycle_method("matches", BuiltinFunction::DomMatches)?;
        let closest = self.allocate_lifecycle_method("closest", BuiltinFunction::DomClosest)?;
        self.object_mut(matches)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        self.object_mut(closest)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        let remove_attr =
            self.allocate_lifecycle_method("removeAttribute", BuiltinFunction::DomRemoveAttribute)?;
        let canvas_context = if self.dom_tags.get(&node).is_some_and(|tag| tag == "canvas") {
            Some(self.allocate_lifecycle_method("getContext", BuiltinFunction::CanvasGetContext)?)
        } else {
            None
        };
        let element = self.allocate_object(
            ObjectKind::DomElement(node),
            Some(self.element_interface_prototype(node)?),
            HashMap::from([
                ("id".into(), JsValue::String(id)),
                (
                    "textContent".into(),
                    JsValue::String(self.dom_text.get(&node).cloned().unwrap_or_default()),
                ),
                ("addEventListener".into(), JsValue::Object(listener)),
                (
                    "removeEventListener".into(),
                    JsValue::Object(remove_listener),
                ),
                ("append".into(), JsValue::Object(append_many)),
                ("remove".into(), JsValue::Object(remove_self)),
                ("setSelectionRange".into(), JsValue::Object(set_selection)),
                ("dispatchEvent".into(), JsValue::Object(dispatch)),
                ("setAttribute".into(), JsValue::Object(set_attr)),
                ("getAttribute".into(), JsValue::Object(get_attr)),
                ("hasAttribute".into(), JsValue::Object(has_attr)),
                ("hasAttributes".into(), JsValue::Object(has_attrs)),
                ("getElementsByTagName".into(), JsValue::Object(by_tag)),
                ("querySelector".into(), JsValue::Object(query)),
                ("querySelectorAll".into(), JsValue::Object(query_all)),
                ("matches".into(), JsValue::Object(matches)),
                ("closest".into(), JsValue::Object(closest)),
                ("removeAttribute".into(), JsValue::Object(remove_attr)),
            ]),
        )?;
        self.dom_node_objects.insert(node, element);
        if let Some(method) = canvas_context {
            self.object_mut(element)?
                .properties
                .insert("getContext".into(), JsValue::Object(method));
        }
        Ok(element)
    }

    fn prepare_event_callback(
        &mut self,
        event: ObjectId,
        receiver: ObjectId,
        phase: u8,
    ) -> Result<(), JsError> {
        self.object_mut(event)?
            .properties
            .insert("currentTarget".into(), JsValue::Object(receiver));
        self.object_mut(event)?
            .properties
            .insert("eventPhase".into(), JsValue::Number(f64::from(phase)));
        Ok(())
    }

    fn call_event_handler(
        &mut self,
        handler: JsValue,
        receiver: ObjectId,
        event: ObjectId,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        match self.call_value(
            handler,
            JsValue::Object(receiver),
            vec![JsValue::Object(event)],
            steps,
            1,
        )? {
            CallOutcome::Value(_) => Ok(()),
            CallOutcome::Thrown(value) => {
                Err(JsError::exception(self.describe_thrown_value(&value)))
            }
        }
    }

    /// Callback exceptions are reported but do not abort EventTarget delivery.
    /// Execution-budget failures remain fatal to protect the page worker.
    fn call_isolated_event_handler(
        &mut self,
        handler: JsValue,
        receiver: ObjectId,
        event: ObjectId,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        match self.call_event_handler(handler, receiver, event, steps) {
            Err(error) if error.kind != JsErrorKind::ExecutionLimit => {
                if self.event_listener_errors.len() < 32 {
                    self.event_listener_errors.push(error.to_string());
                }
                Ok(())
            }
            result => result,
        }
    }

    /// HTML event handler *properties* have an extra legacy rule:
    /// returning exactly false cancels a cancelable event. addEventListener
    /// callback return values are deliberately ignored.
    fn call_isolated_event_property_handler(
        &mut self,
        handler: JsValue,
        receiver: ObjectId,
        event: ObjectId,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        let result = self.call_value(
            handler,
            JsValue::Object(receiver),
            vec![JsValue::Object(event)],
            steps,
            1,
        );
        match result {
            Ok(CallOutcome::Value(JsValue::Boolean(false))) => {
                if self
                    .object(event)?
                    .properties
                    .get("cancelable")
                    .is_some_and(JsValue::is_truthy)
                {
                    self.object_mut(event)?
                        .properties
                        .insert("defaultPrevented".into(), JsValue::Boolean(true));
                }
                Ok(())
            }
            Ok(CallOutcome::Value(_)) => Ok(()),
            Ok(CallOutcome::Thrown(value)) => {
                if self.event_listener_errors.len() < 32 {
                    self.event_listener_errors
                        .push(JsError::exception(self.describe_thrown_value(&value)).to_string());
                }
                Ok(())
            }
            Err(error) if error.kind != JsErrorKind::ExecutionLimit => {
                if self.event_listener_errors.len() < 32 {
                    self.event_listener_errors.push(error.to_string());
                }
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// The EventListener WebIDL callback can be a function or an object
    /// with a handleEvent method. Resolve handleEvent at delivery time,
    /// and call it with the listener object as 'this', not currentTarget.
    fn call_isolated_registered_listener(
        &mut self,
        listener: JsValue,
        target: ObjectId,
        event: ObjectId,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        let JsValue::Object(callback) = listener else {
            return Ok(());
        };
        if self.object(callback)?.function.is_some() {
            return self.call_isolated_event_handler(listener, target, event, steps);
        }
        let handler = self.get_object_property(callback, "handleEvent")?;
        if let JsValue::Object(function) = handler
            && self.object(function)?.function.is_some()
        {
            self.call_isolated_event_handler(handler, callback, event, steps)
        } else {
            if self.event_listener_errors.len() < 32 {
                self.event_listener_errors
                    .push("TypeError: EventListener.handleEvent must be callable".into());
            }
            Ok(())
        }
    }

    /// Drain bounded listener diagnostics without exposing exceptions to the
    /// script that initiated dispatchEvent().
    pub fn take_event_listener_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.event_listener_errors)
    }

    /// Drain up to 64 bounded console records without echoing web content to stderr.
    pub fn take_console_records(&mut self) -> Vec<(String, String)> {
        self.console_records.drain(..).collect()
    }

    pub fn event_listener_errors(&self) -> &[String] {
        &self.event_listener_errors
    }

    fn deliver_element_listeners(
        &mut self,
        event: ObjectId,
        node: usize,
        event_type: &str,
        capture: bool,
        phase: u8,
        steps: &mut usize,
    ) -> Result<bool, JsError> {
        let handlers = if event_type == "click" {
            if capture {
                self.dom_click_capture_listeners.get(&node)
            } else {
                self.dom_click_listeners.get(&node)
            }
        } else {
            self.dom_typed_listeners
                .get(&(node, event_type.to_owned(), capture))
        }
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|handler| {
            let registration = if let JsValue::Object(callback) = handler {
                self.dom_listener_options
                    .get(&(node, event_type.to_owned(), capture, callback))
                    .map_or(0, |options| options.registration_id)
            } else {
                0
            };
            (handler, registration, false)
        })
        .collect::<Vec<_>>();
        let property_handler = if event_type == "click" && !capture {
            self.dom_onclick.get(&node).cloned().map(|handler| {
                (
                    handler,
                    self.dom_onclick_registration
                        .get(&node)
                        .copied()
                        .unwrap_or(0),
                )
            })
        } else {
            None
        };
        let mut handlers = handlers;
        if let Some((handler, registration)) = property_handler {
            handlers.push((handler, registration, true));
        }
        if handlers.is_empty() {
            return Ok(false);
        }
        handlers.sort_by_key(|(_, registration, _)| *registration);
        let receiver = self.dom_element_object(node)?;
        self.prepare_event_callback(event, receiver, phase)?;
        let mut delivered = false;
        for (callback, registration, is_property) in handlers {
            if is_property {
                if registration != 0
                    && self.dom_onclick.get(&node) == Some(&callback)
                    && self.dom_onclick_registration.get(&node).copied() == Some(registration)
                {
                    self.call_isolated_event_property_handler(callback, receiver, event, steps)?;
                    delivered = true;
                }
                if self.event_immediate_stopped(event)? {
                    break;
                }
                continue;
            }
            let JsValue::Object(function) = callback else {
                continue;
            };
            let active = if event_type == "click" {
                if capture {
                    self.dom_click_capture_listeners.get(&node)
                } else {
                    self.dom_click_listeners.get(&node)
                }
            } else {
                self.dom_typed_listeners
                    .get(&(node, event_type.to_owned(), capture))
            }
            .is_some_and(|registered| registered.contains(&callback));
            if !active {
                continue;
            }
            let key = (node, event_type.to_owned(), capture, function);
            let options = self
                .dom_listener_options
                .get(&key)
                .copied()
                .unwrap_or_default();
            if registration == 0 || options.registration_id != registration {
                continue;
            }
            if options.once {
                // Remove before invoking: nested dispatch cannot fire this entry twice.
                if event_type == "click" {
                    let table = if capture {
                        &mut self.dom_click_capture_listeners
                    } else {
                        &mut self.dom_click_listeners
                    };
                    if let Some(registered) = table.get_mut(&node) {
                        registered.retain(|item| item != &callback);
                    }
                } else if let Some(registered) =
                    self.dom_typed_listeners
                        .get_mut(&(node, event_type.to_owned(), capture))
                {
                    registered.retain(|item| item != &callback);
                }
                self.dom_listener_options.remove(&key);
            }
            self.object_mut(event)?.properties.insert(
                "__passiveListener".into(),
                JsValue::Boolean(options.passive),
            );
            let result = self.call_isolated_registered_listener(callback, receiver, event, steps);
            self.object_mut(event)?
                .properties
                .insert("__passiveListener".into(), JsValue::Boolean(false));
            result?;
            delivered = true;
            if self.event_immediate_stopped(event)? {
                break;
            }
        }
        Ok(delivered)
    }

    fn ensure_event_composed_path_method(&mut self, event: ObjectId) -> Result<(), JsError> {
        if !self.object(event)?.properties.contains_key("composedPath") {
            let method =
                self.allocate_lifecycle_method("composedPath", BuiltinFunction::EventComposedPath)?;
            self.object_mut(event)?
                .properties
                .insert("composedPath".into(), JsValue::Object(method));
        }
        Ok(())
    }

    /// Capture the original EventTarget route while dispatch is active.
    /// The public composedPath() method must not expose this route after
    /// dispatch returns, nor fabricate a path for an undispatched event.
    fn install_element_event_path(
        &mut self,
        event: ObjectId,
        path: &[usize],
    ) -> Result<(), JsError> {
        self.ensure_event_composed_path_method(event)?;
        let mut targets = Vec::new();
        for &node in path.iter().take(64) {
            targets.push(self.dom_any_node_object(node)?);
        }
        if self.path_reaches_document(path) {
            if let Some(document) = self.dom_document {
                targets.push(document);
            }
            targets.push(self.global_object);
        }
        self.event_paths.insert(event, targets);
        Ok(())
    }

    fn install_global_event_path(
        &mut self,
        event: ObjectId,
        receiver: ObjectId,
    ) -> Result<(), JsError> {
        self.ensure_event_composed_path_method(event)?;
        let mut path = vec![receiver];
        if Some(receiver) == self.dom_document {
            path.push(self.global_object);
        }
        self.event_paths.insert(event, path);
        Ok(())
    }

    fn event_immediate_stopped(&self, event: ObjectId) -> Result<bool, JsError> {
        Ok(self
            .object(event)?
            .properties
            .get("__stopImmediatePropagation")
            .is_some_and(JsValue::is_truthy))
    }

    fn event_propagation_stopped(&self, event: ObjectId) -> Result<bool, JsError> {
        Ok(matches!(
            self.object(event)?.properties.get("__stopPropagation"),
            Some(JsValue::Boolean(true))
        ))
    }

    fn finish_event_dispatch(&mut self, event: ObjectId) -> Result<(), JsError> {
        self.event_paths.remove(&event);
        self.object_mut(event)?
            .properties
            .insert("currentTarget".into(), JsValue::Null);
        self.object_mut(event)?
            .properties
            .insert("eventPhase".into(), JsValue::Number(0.0));
        self.object_mut(event)?
            .properties
            .insert("__stopPropagation".into(), JsValue::Boolean(false));
        self.object_mut(event)?
            .properties
            .insert("__stopImmediatePropagation".into(), JsValue::Boolean(false));
        // DOM event callbacks constitute one task. Flush queued microtasks
        // after all listeners have run, not between capture and bubble.
        let _ = self.drain_microtasks();
        Ok(())
    }

    pub fn has_dom_click_listener(&self, node: usize) -> bool {
        self.dom_click_listeners
            .get(&node)
            .is_some_and(|v| !v.is_empty())
            || self
                .dom_click_capture_listeners
                .get(&node)
                .is_some_and(|v| !v.is_empty())
            || self.dom_onclick.contains_key(&node)
    }

    /// Current allocated slots, including unreachable objects/environments.
    /// This is intentionally explicit about the absence of collection.
    /// Mark reachability from all retained VM/host roots. Only call after
    /// page tasks return to Rust; recursive interpreter/built-in frames are
    /// protected by a native execution barrier. Never sweep from this.
    pub fn trace_heap_reachability(&self) -> Result<JsHeapReachability, JsError> {
        self.trace_heap_reachability_with_roots(&[])
    }

    /// Include caller-owned temporary handles, such as values returned to Rust.
    /// Caller-provided roots last only for this mark-only snapshot.
    pub fn trace_heap_reachability_with_roots(
        &self,
        host_roots: &[JsValue],
    ) -> Result<JsHeapReachability, JsError> {
        let (object_marks, environment_marks) =
            self.trace_heap_marks(host_roots, &mut collections::WeakTrace::default())?;
        let reachable_objects = object_marks.iter().filter(|&&marked| marked).count();
        let reachable_environments = environment_marks.iter().filter(|&&marked| marked).count();
        Ok(JsHeapReachability {
            object_slots: self.heap.len(),
            reachable_objects,
            unreachable_objects: self.heap.iter().filter(|o| o.alive).count() - reachable_objects,
            environment_slots: self.environments.len(),
            reachable_environments,
            unreachable_environments: self.environments.iter().filter(|e| e.alive).count()
                - reachable_environments,
        })
    }

    /// Validates every retained reference before permitting a sweep.
    fn trace_heap_marks(
        &self,
        host_roots: &[JsValue],
        weak: &mut collections::WeakTrace,
    ) -> Result<(Vec<bool>, Vec<bool>), JsError> {
        if self.dom_dispatch_depth != 0
            || self.dom_programmatic_click_depth != 0
            || self.active_execution_depth.load(Ordering::Relaxed) != 0
        {
            return Err(JsError::type_error(
                "heap tracing requires an idle JavaScript task checkpoint",
            ));
        }
        let mut pending = Vec::new();
        pending.extend(
            self.template_sites
                .values()
                .map(|(_, id)| TraceWork::Object(*id)),
        );
        for root in host_roots {
            trace_js_value(&mut pending, root);
        }
        for id in [
            self.object_prototype,
            self.function_prototype,
            self.event_target_prototype,
            self.array_prototype,
            self.error_prototype,
            self.type_error_prototype,
            self.reference_error_prototype,
            self.syntax_error_prototype,
            self.range_error_prototype,
            self.global_object,
        ] {
            pending.push(TraceWork::Object(id));
        }
        pending.push(TraceWork::Environment(self.global_env));
        if let Some(registry) = &self.test_realms {
            registry.trace(&mut pending);
        }
        trace_js_value(&mut pending, &self.async_generator_factory);
        trace_js_value(&mut pending, &self.async_from_sync);
        if let Some(proto) = self.collections.iterator_prototype {
            pending.push(TraceWork::Object(proto));
        }
        // The page can import an already evaluated module again after idle GC.
        pending.extend(self.modules.keys().copied().map(TraceWork::Environment));
        self.trace_module_objects(&mut pending);
        if let Some(document) = self.dom_document {
            pending.push(TraceWork::Object(document));
        }
        for map in [&self.dom_node_objects] {
            for (&node, &id) in map {
                if self.dom_attached.contains(&self.resolve_dom_node(node)) {
                    pending.push(TraceWork::Object(id));
                }
            }
        }
        for listeners in self.microtasks.iter().chain(self.text_callbacks.values()) {
            trace_js_value(&mut pending, listeners);
        }
        // Cache and handler edges belong to a reachable node, not the
        // native side table containing its ID.
        let mut dom_edges: HashMap<ObjectId, Vec<TraceWork>> = HashMap::new();
        self.trace_observers(&mut dom_edges);
        for (&node, &owner) in &self.dom_node_objects {
            let edges = dom_edges.entry(owner).or_default();
            let mut ancestor = self.dom_pending_parents.get(&node).copied();
            let mut remaining = 20_000;
            while let Some(parent) = ancestor {
                if remaining == 0 {
                    return Err(JsError::execution_limit(
                        "native DOM ancestor trace limit exceeded",
                    ));
                }
                remaining -= 1;
                if let Some(&id) = self.dom_node_objects.get(&parent) {
                    edges.push(TraceWork::Object(id));
                    break;
                }
                ancestor = self.dom_pending_parents.get(&parent).copied();
            }
            if let Some(children) = self.dom_children.get(&node) {
                let has_native_edges = |child: &usize| {
                    self.dom_node_objects.contains_key(child)
                        || self.dom_children.contains_key(child)
                };
                let mut descendants = children
                    .iter()
                    .copied()
                    .filter(has_native_edges)
                    .collect::<Vec<_>>();
                let mut remaining = 20_000;
                while let Some(child) = descendants.pop() {
                    if remaining == 0 {
                        return Err(JsError::execution_limit(
                            "native DOM descendant trace limit exceeded",
                        ));
                    }
                    remaining -= 1;
                    if let Some(&id) = self.dom_node_objects.get(&child) {
                        edges.push(TraceWork::Object(id));
                    } else if let Some(children) = self.dom_children.get(&child) {
                        descendants.extend(children.iter().copied().filter(has_native_edges));
                    }
                }
            }
            for map in [
                &self.dom_class_lists,
                &self.dom_node_lists,
                &self.dom_html_collections,
                &self.dom_styles,
                &self.canvas_contexts,
            ] {
                if let Some(&id) = map.get(&node) {
                    edges.push(TraceWork::Object(id));
                }
            }
            for listeners in [
                self.dom_click_listeners.get(&node),
                self.dom_click_capture_listeners.get(&node),
            ]
            .into_iter()
            .flatten()
            {
                for handler in listeners {
                    trace_js_value(edges, handler);
                }
            }
            if let Some(handler) = self.dom_onclick.get(&node) {
                trace_js_value(edges, handler);
            }
        }
        for (&(node, _, _), handlers) in &self.dom_typed_listeners {
            if let Some(&owner) = self.dom_node_objects.get(&node) {
                let edges = dom_edges.entry(owner).or_default();
                for handler in handlers {
                    trace_js_value(edges, handler);
                }
            }
        }
        for (&(node, _, _, callback), options) in &self.dom_listener_options {
            if let Some(&owner) = self.dom_node_objects.get(&node) {
                let edges = dom_edges.entry(owner).or_default();
                edges.push(TraceWork::Object(callback));
                if let Some(signal) = options.signal {
                    edges.push(TraceWork::Object(signal));
                }
            }
        }
        // Lifecycle/AbortSignal listeners belong to their EventTarget.
        // Otherwise orphan signals with a listener capturing that signal
        // would be pinned forever by these host-side listener tables.
        let mut lifecycle_edges: HashMap<ObjectId, Vec<TraceWork>> = HashMap::new();
        for (&(receiver, _, _), listeners) in &self.lifecycle_listeners {
            let edges = lifecycle_edges.entry(receiver).or_default();
            for listener in listeners {
                trace_js_value(edges, listener);
            }
        }
        for (&(receiver, _, _, callback), options) in &self.lifecycle_listener_options {
            let edges = lifecycle_edges.entry(receiver).or_default();
            edges.push(TraceWork::Object(callback));
            if let Some(signal) = options.signal {
                edges.push(TraceWork::Object(signal));
            }
        }
        for (&event, targets) in &self.event_paths {
            pending.push(TraceWork::Object(event));
            for &target in targets {
                pending.push(TraceWork::Object(target));
            }
        }
        // An orphan timeout signal without an abort observer is weakly held.
        // A registered observer keeps the signal alive until delivery;
        // pending fetches and live composites trace their signals separately.
        let mut observed_abort_signals = std::collections::HashSet::new();
        for (&(owner, ref name, _), handlers) in &self.lifecycle_listeners {
            if name == "abort" && !handlers.is_empty() {
                observed_abort_signals.insert(owner);
            }
        }
        for &(owner, ref name) in self.lifecycle_property_registration.keys() {
            if name == "onabort" {
                observed_abort_signals.insert(owner);
            }
        }
        for item in &self.abort_deadlines {
            if observed_abort_signals.contains(&item.signal) {
                pending.push(TraceWork::Object(item.signal));
            }
        }
        // An AbortSignal.any() composite keeps its upstream sources alive.
        // The reverse is NOT true: sources alone must not pin abandoned
        // composites, nor should this metadata be an unconditional GC root.
        let mut abort_sources_by_follower: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
        for (&source, followers) in &self.abort_followers {
            for &follower in followers {
                abort_sources_by_follower
                    .entry(follower)
                    .or_default()
                    .push(source);
            }
        }
        for timer in &self.timers {
            trace_js_value(&mut pending, &timer.callback);
            for value in &timer.arguments {
                trace_js_value(&mut pending, value);
            }
        }
        for &signal in self.text_request_signals.values() {
            pending.push(TraceWork::Object(signal));
        }

        let mut object_marks = vec![false; self.heap.len()];
        let mut environment_marks = vec![false; self.environments.len()];
        while let Some(work) = pending.pop() {
            match work {
                TraceWork::Symbol(id) => weak.mark_symbol(id, &mut pending),
                TraceWork::Object(id) => {
                    let object = self.heap.get(id.slot()).ok_or_else(|| {
                        JsError::type_error("heap trace detected a dangling object handle")
                    })?;
                    if !object.alive || object.generation != id.generation() {
                        return Err(JsError::type_error(
                            "heap trace detected a stale object handle",
                        ));
                    }
                    if object_marks[id.slot()] {
                        continue;
                    }
                    object_marks[id.slot()] = true;
                    if let Some(Some(state)) = self.generators.get(&id) {
                        state.trace(&mut pending);
                    }
                    match object.kind {
                        ObjectKind::Proxy(Some((target, handler))) => {
                            pending.extend([TraceWork::Object(target), TraceWork::Object(handler)])
                        }
                        ObjectKind::Revoker(Some(proxy)) => pending.push(TraceWork::Object(proxy)),
                        _ => (),
                    }
                    weak.mark_owner(self, id, &object_marks, &mut pending)?;
                    if object.kind == ObjectKind::InertNode {
                        self.inert.trace(id, &mut pending);
                    }
                    if let Some(edges) = dom_edges.get(&id) {
                        pending.extend(edges.iter().copied());
                    }
                    // DOM views/collections must retain their backing node
                    // even when the node itself is detached from the tree.
                    let backing_node = match object.kind {
                        ObjectKind::DomClassList(node)
                        | ObjectKind::DomNodeList(node)
                        | ObjectKind::DomHtmlCollection(node)
                        | ObjectKind::DomStyle(node) => Some(node),
                        ObjectKind::DomTagCollection => {
                            self.dom_tag_collections.get(&id).map(|(node, _)| *node)
                        }
                        _ => None,
                    };
                    if let Some(node) = backing_node
                        && let Some(&owner) = self.dom_node_objects.get(&node)
                    {
                        pending.push(TraceWork::Object(owner));
                    }
                    if object.kind == ObjectKind::DomQueryNodeList
                        && let Some(nodes) = self.dom_query_lists.get(&id)
                    {
                        for node in nodes {
                            // A static query may contain a native child
                            // before any JavaScript wrapper was constructed.
                            // Its backing ancestor wrapper still owns the
                            // detached tree and must survive this sweep.
                            let mut cursor = Some(*node);
                            let mut remaining = 20_000;
                            while let Some(native_node) = cursor {
                                if remaining == 0 {
                                    return Err(JsError::execution_limit(
                                        "native DOM ancestor trace limit exceeded",
                                    ));
                                }
                                remaining -= 1;
                                if let Some(&owner) = self.dom_node_objects.get(&native_node) {
                                    pending.push(TraceWork::Object(owner));
                                    break;
                                }
                                cursor = self.dom_pending_parents.get(&native_node).copied();
                            }
                        }
                    }
                    if let Some(edges) = lifecycle_edges.get(&id) {
                        pending.extend(edges.iter().copied());
                    }
                    if let Some(sources) = abort_sources_by_follower.get(&id) {
                        for &source in sources {
                            pending.push(TraceWork::Object(source));
                        }
                    }
                    if let Some(parent) = object.prototype {
                        pending.push(TraceWork::Object(parent));
                    }
                    // Boxed values are owned by their JS wrapper object.
                    if let Some(boxed) = self.boxed_values.get(&id) {
                        trace_js_value(&mut pending, boxed);
                    }
                    if let Some(owner) = self.url_params.get(&id).and_then(|params| params.owner) {
                        pending.push(TraceWork::Object(owner));
                    }
                    for value in object.properties.values() {
                        trace_js_value(&mut pending, value);
                    }
                    if let Some(symbols) = &object.symbol_properties {
                        for (&symbol, value) in symbols.iter() {
                            weak.mark_symbol(symbol, &mut pending);
                            trace_js_value(&mut pending, value);
                        }
                    }
                    if let Some(FunctionObject { implementation }) = &object.function {
                        match implementation {
                            FunctionImplementation::User { closure, .. }
                            | FunctionImplementation::Class { closure, .. } => {
                                pending.push(TraceWork::Environment(*closure))
                            }
                            FunctionImplementation::Bound {
                                target,
                                receiver,
                                arguments,
                            } => {
                                trace_js_value(&mut pending, target);
                                trace_js_value(&mut pending, receiver);
                                for argument in arguments {
                                    trace_js_value(&mut pending, argument);
                                }
                            }
                            FunctionImplementation::Builtin(_) => {}
                        }
                    }
                }
                TraceWork::Environment(id) => {
                    let environment = self.environments.get(id.slot()).ok_or_else(|| {
                        JsError::type_error("heap trace detected a dangling environment handle")
                    })?;
                    if !environment.alive || environment.generation != id.generation() {
                        return Err(JsError::type_error(
                            "heap trace detected a stale environment",
                        ));
                    }
                    if environment_marks[id.slot()] {
                        continue;
                    }
                    environment_marks[id.slot()] = true;
                    if let Some(parent) = environment.parent {
                        pending.push(TraceWork::Environment(parent));
                    }
                    if let EnvironmentKind::With(object) = environment.kind {
                        pending.push(TraceWork::Object(object));
                    }
                    for binding in environment.bindings.values() {
                        trace_js_value(&mut pending, &binding.value);
                    }
                }
            }
        }
        Ok((object_marks, environment_marks))
    }

    /// Explicit stop-the-world GC at an idle host checkpoint. The host MUST
    /// supply every externally held JS object/function value in `host_roots`.
    /// No automatic collection occurs until host lifetime ownership is audited.
    /// A failed trace does not modify either arena.
    pub fn collect_garbage_with_roots(
        &mut self,
        host_roots: &[JsValue],
    ) -> Result<JsGcReport, JsError> {
        let mark_started = Instant::now();
        let mut weak = collections::WeakTrace::default();
        let (object_marks, environment_marks) = self.trace_heap_marks(host_roots, &mut weak)?;
        let mark = mark_started.elapsed();
        let metadata_started = Instant::now();
        // These maps are weak-keyed metadata, not separate ownership roots.
        // Drop dead owners before returning slots to the allocator.
        let heap = &self.heap;
        let marked_owner = |id: &ObjectId| {
            object_marks.get(id.slot()).copied().unwrap_or(false)
                && heap
                    .get(id.slot())
                    .is_some_and(|object| object.alive && object.generation == id.generation())
        };
        self.dom_tag_collections.retain(|id, _| marked_owner(id));
        self.dom_query_lists.retain(|id, _| marked_owner(id));
        self.header_values.retain(|id, _| marked_owner(id));
        self.generators.retain(|id, _| marked_owner(id));
        self.key_order.retain(|id, _| marked_owner(id));
        self.symbol_order.retain(|(id, _), _| marked_owner(id));
        self.boxed_values.retain(|id, _| marked_owner(id));
        self.url_params.retain(|id, _| marked_owner(id));
        self.buffers.sweep(marked_owner);
        self.collections.sweep(marked_owner, &weak);
        self.inert.sweep(marked_owner);
        Self::sweep_observers(&mut self.observers, marked_owner);
        // Owner-indexed native maps must not outlive an unreachable detached
        // node or silently resolve to a recycled generational object ID.
        let live_dom_nodes = self
            .dom_node_objects
            .iter()
            .filter_map(|(&node, &id)| marked_owner(&id).then_some(node))
            .collect::<std::collections::HashSet<_>>();
        let mut forgotten_nodes = self
            .dom_node_objects
            .iter()
            .filter_map(|(&node, &id)| (!marked_owner(&id)).then_some(node))
            .collect::<std::collections::HashSet<_>>();
        if !forgotten_nodes.is_empty() {
            // Unmaterialized descendants have no dom_node_objects entry, but
            // their native text, tag and attribute records still consume memory.
            // A reachable static query/tag collection can retain an unwrapped
            // node, so exclude such native roots before expanding the purge.
            let mut retained_native_nodes = std::collections::HashSet::new();
            for nodes in self.dom_query_lists.values() {
                retained_native_nodes.extend(nodes.iter().copied());
            }
            for &(root, _) in self.dom_tag_collections.values() {
                retained_native_nodes.insert(root);
            }
            let mut native_children: HashMap<usize, Vec<usize>> = HashMap::new();
            for (&child, &parent) in &self.dom_pending_parents {
                native_children.entry(parent).or_default().push(child);
            }
            for (&parent, children) in &self.dom_children {
                native_children
                    .entry(parent)
                    .or_default()
                    .extend(children.iter().copied());
            }
            let mut pending_native = forgotten_nodes.iter().copied().collect::<Vec<_>>();
            while let Some(parent) = pending_native.pop() {
                if let Some(children) = native_children.get(&parent) {
                    for &child in children {
                        if !self.dom_attached.contains(&child)
                            && !live_dom_nodes.contains(&child)
                            && !retained_native_nodes.contains(&child)
                            && forgotten_nodes.insert(child)
                        {
                            pending_native.push(child);
                        }
                    }
                }
            }
        }
        self.dom_node_objects.retain(|_, id| marked_owner(id));
        for map in [
            &mut self.dom_class_lists,
            &mut self.dom_node_lists,
            &mut self.dom_html_collections,
            &mut self.dom_styles,
        ] {
            map.retain(|_, id| marked_owner(id));
        }
        for map in [
            &mut self.dom_click_listeners,
            &mut self.dom_click_capture_listeners,
        ] {
            map.retain(|node, _| live_dom_nodes.contains(node));
        }
        self.dom_typed_listeners
            .retain(|(node, _, _), _| live_dom_nodes.contains(node));
        self.dom_onclick
            .retain(|node, _| live_dom_nodes.contains(node));
        self.dom_onclick_registration
            .retain(|node, _| live_dom_nodes.contains(node));
        self.dom_listener_options
            .retain(|(node, _, _, callback), _| {
                live_dom_nodes.contains(node) && marked_owner(callback)
            });
        self.lifecycle_listeners.retain(|(owner, _, _), listeners| {
            if !marked_owner(owner) {
                return false;
            }
            listeners.retain(|value| match value {
                JsValue::Object(id) => marked_owner(id),
                _ => true,
            });
            !listeners.is_empty()
        });
        self.lifecycle_listener_options
            .retain(|(owner, _, _, callback), _| marked_owner(owner) && marked_owner(callback));
        self.lifecycle_property_registration
            .retain(|(owner, _), _| marked_owner(owner));
        self.abort_deadlines
            .retain(|item| marked_owner(&item.signal));
        self.abort_followers.retain(|source, followers| {
            followers.retain(|follower| marked_owner(follower));
            marked_owner(source) && !followers.is_empty()
        });
        // Detachment only disconnects the JS wrapper from the document; the
        // host snapshot also owns strings, attributes and tree-link maps.
        // Release these records when no JavaScript view can access the node.
        self.prune_native_dom_metadata(&forgotten_nodes);
        let metadata = metadata_started.elapsed();
        let sweep_started = Instant::now();
        let mut freed_objects = 0;
        let mut freed_environments = 0;
        for (index, object) in self.heap.iter_mut().enumerate() {
            if !object.alive || object_marks[index] {
                continue;
            }
            // Replace, rather than clear, to actually release hashmap buckets.
            object.properties = HashMap::new();
            object.prototype = None;
            object.function = None;
            object.alive = false;
            freed_objects += 1;
            if object.generation < ObjectId::INDEX_MASK {
                object.generation += 1;
                self.free_objects.push(index);
            }
        }
        for (index, environment) in self.environments.iter_mut().enumerate() {
            if !environment.alive || environment_marks[index] {
                continue;
            }
            environment.bindings = HashMap::new();
            environment.parent = None;
            environment.alive = false;
            freed_environments += 1;
            if environment.generation < EnvironmentId::INDEX_MASK {
                environment.generation += 1;
                self.free_environments.push(index);
            }
        }
        let sweep = sweep_started.elapsed();
        self.last_gc_phase_timings = JsGcPhaseTimings {
            mark,
            metadata,
            sweep,
        };
        Ok(JsGcReport {
            freed_objects,
            freed_environments,
            live_objects: self.heap.iter().filter(|o| o.alive).count(),
            live_environments: self.environments.iter().filter(|e| e.alive).count(),
            reserved_object_slots: self.heap.len(),
            reserved_environment_slots: self.environments.len(),
        })
    }

    /// Browser-owned task checkpoint. Call only after callbacks finish,
    /// Hard arena headroom is also a reason to run a safe checkpoint.
    /// DOM operation queues are drained, and no JsValue escaped to Rust.
    /// Generic embedders must use collect_garbage_with_roots instead.
    pub fn collect_if_needed_at_idle(&mut self) -> Result<Option<JsGcReport>, JsError> {
        self.collect_if_needed_at_idle_with_host_pressure(false)
    }

    /// The native page host may force a validated pass for native allocation
    /// pressure or after its parser has released all temporary tree handles.
    pub fn collect_if_needed_at_idle_with_host_pressure(
        &mut self,
        host_pressure: bool,
    ) -> Result<Option<JsGcReport>, JsError> {
        let live = self.heap.iter().filter(|o| o.alive).count()
            + self.environments.iter().filter(|e| e.alive).count();
        // A pending script can need multiple allocations before its next
        // safe idle checkpoint. Keep some arena headroom for that burst.
        let object_headroom = (self.object_budget / 8).max(1);
        let environment_headroom = (self.environment_budget / 8).max(1);
        let object_pressure = self.heap.len() >= self.object_budget.saturating_sub(object_headroom)
            && self.free_objects.len() <= object_headroom;
        let environment_pressure = self.environments.len()
            >= self.environment_budget.saturating_sub(environment_headroom)
            && self.free_environments.len() <= environment_headroom;
        if live < self.next_gc_live_trigger
            && !object_pressure
            && !environment_pressure
            && !host_pressure
        {
            return Ok(None);
        }
        let started = Instant::now();
        let report = match self.collect_garbage_with_roots(&[]) {
            Ok(report) => report,
            Err(error) => {
                self.automatic_gc_failures = self.automatic_gc_failures.saturating_add(1);
                return Err(error);
            }
        };
        let pause = started.elapsed();
        self.last_gc_pause = Some(pause);
        if pause > self.max_gc_pause {
            self.max_gc_pause = pause;
            self.max_gc_pause_phases = Some(self.last_gc_phase_timings);
        }
        if pause >= Duration::from_millis(16) {
            self.gc_pauses_over_16ms = self.gc_pauses_over_16ms.saturating_add(1);
        }
        if pause >= Duration::from_millis(50) {
            self.gc_pauses_over_50ms = self.gc_pauses_over_50ms.saturating_add(1);
        }
        self.gc_pause_histogram.record(pause);
        self.automatic_gc_runs = self.automatic_gc_runs.saturating_add(1);
        self.last_gc_report = Some(report);
        let retained = report.live_objects.saturating_add(report.live_environments);
        self.next_gc_live_trigger = retained.saturating_mul(2).max(512);
        Ok(Some(report))
    }

    pub fn automatic_gc_runs(&self) -> usize {
        self.automatic_gc_runs
    }

    /// Number of failed automatic idle collection attempts.
    pub fn automatic_gc_failures(&self) -> usize {
        self.automatic_gc_failures
    }

    pub fn last_automatic_gc_report(&self) -> Option<JsGcReport> {
        self.last_gc_report
    }

    pub fn last_automatic_gc_pause(&self) -> Option<Duration> {
        self.last_gc_pause
    }

    pub fn max_automatic_gc_pause(&self) -> Duration {
        self.max_gc_pause
    }

    pub fn gc_telemetry(&self) -> JsGcTelemetry {
        JsGcTelemetry {
            successful: self.automatic_gc_runs,
            failed: self.automatic_gc_failures,
            last_report: self.last_gc_report,
            last_pause: self.last_gc_pause,
            max_pause: self.max_gc_pause,
            pause_histogram: self.gc_pause_histogram,
            max_pause_phases: self.max_gc_pause_phases,
            pauses_over_16ms: self.gc_pauses_over_16ms,
            pauses_over_50ms: self.gc_pauses_over_50ms,
            heap: self.heap_usage(),
            live_objects: self.heap.iter().filter(|obj| obj.alive).count(),
            live_environments: self.environments.iter().filter(|env| env.alive).count(),
        }
    }

    pub fn heap_usage(&self) -> JsHeapUsage {
        JsHeapUsage {
            object_slots: self.heap.len(),
            environment_slots: self.environments.len(),
            object_budget: self.object_budget,
            environment_budget: self.environment_budget,
        }
    }

    pub fn eval_script(&mut self, source: &str) -> Result<JsValue, JsError> {
        let script = compile_script(source)?;
        self.execute(&script)
    }

    pub fn execute(&mut self, script: &CompiledScript) -> Result<JsValue, JsError> {
        let result = self.execute_in(script, self.global_env);
        // Module graphs instead checkpoint once after their entry point.
        let _ = self.drain_microtasks();
        result
    }

    fn execute_in(
        &mut self,
        script: &CompiledScript,
        env: EnvironmentId,
    ) -> Result<JsValue, JsError> {
        let mut steps = 0usize;
        let outcome = self.run_code(&script.code, env, &mut steps, 0);
        match outcome {
            Ok(RunOutcome::Complete(value) | RunOutcome::Returned(value)) => Ok(value),
            Ok(RunOutcome::Thrown(value)) => {
                Err(JsError::exception(self.describe_thrown_value(&value)))
            }
            Ok(RunOutcome::Break(_)) => {
                Err(JsError::type_error("break escaped script control flow"))
            }
            Ok(RunOutcome::Continue(_)) => {
                Err(JsError::type_error("continue escaped script control flow"))
            }
            Err(error) => Err(error),
        }
    }

    fn run_code(
        &mut self,
        code: &[Instruction],
        start_env: EnvironmentId,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<RunOutcome, JsError> {
        self.run_frame(code, start_env, steps, call_depth, &mut None)
    }

    fn run_frame(
        &mut self,
        code: &[Instruction],
        start_env: EnvironmentId,
        steps: &mut usize,
        call_depth: usize,
        frame: &mut Option<generator::Frame>,
    ) -> Result<RunOutcome, JsError> {
        let mut iterators = frame
            .as_mut()
            .map(|state| std::mem::take(&mut state.iterators))
            .unwrap_or_default();
        let outcome =
            self.run_frame_inner(code, start_env, steps, call_depth, frame, &mut iterators);
        if let Some(state) = frame {
            state.iterators = iterators;
        } else if !iterators.is_empty() && *steps <= self.instruction_budget {
            let close = self.finish_iterators(&mut iterators, steps, call_depth);
            if matches!(
                outcome,
                Ok(RunOutcome::Returned(_)
                    | RunOutcome::Break(_)
                    | RunOutcome::Continue(_)
                    | RunOutcome::Complete(_))
            ) && let CallOutcome::Thrown(error) = close?
            {
                return Ok(RunOutcome::Thrown(error));
            }
        }
        outcome
    }

    fn run_frame_inner(
        &mut self,
        code: &[Instruction],
        start_env: EnvironmentId,
        steps: &mut usize,
        call_depth: usize,
        frame: &mut Option<generator::Frame>,
        iterators: &mut Vec<JsValue>,
    ) -> Result<RunOutcome, JsError> {
        let _execution = ActiveExecutionGuard::enter(Arc::clone(&self.active_execution_depth));
        let resumable = frame.is_some();
        let mut suspended_try = frame.as_mut().and_then(|state| state.child.take());
        let (mut stack, mut completion, mut env, mut ip) = match frame.take() {
            Some(generator::Frame {
                abrupt: Some(outcome),
                ..
            }) => return Ok(outcome),
            Some(state) => (state.stack, state.completion, state.env, state.ip),
            None => (Vec::new(), JsValue::Undefined, start_env, 0usize),
        };
        // Explicit, bounded call-site diagnostics for native page probes.
        // Never retain script bodies or record property values in public logs.
        let trace_calls = std::env::var_os("OPBROWSER_JS_ERROR_CONTEXT").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let mut recent_property_reads: Vec<(usize, JsValue, JsValue, String)> = Vec::new();
        let mut recent_nullish_reads: Vec<String> = Vec::new();

        while let Some(instruction) = code.get(ip) {
            *steps = steps.saturating_add(1);
            if *steps > self.instruction_budget {
                return Err(JsError::execution_limit(format!(
                    "script exceeded instruction budget of {}",
                    self.instruction_budget
                )));
            }

            match instruction {
                Instruction::Yield | Instruction::YieldStar | Instruction::GeneratorAwait => {
                    if !resumable {
                        return Err(JsError::type_error("suspension outside generator frame"));
                    }
                    let mut value = stack.pop().expect("compiler must push suspended value");
                    let mut delegated = None;
                    if matches!(instruction, Instruction::YieldStar) {
                        let mut delegate = if let JsValue::Object(id) = value
                            && self.object(id)?.kind == ObjectKind::Generator
                        {
                            generator::Delegate::Iterator(id)
                        } else {
                            generator::Delegate::Snapshot(self.iterable_snapshot(&value)?.into())
                        };
                        match delegate.advance(self, JsValue::Undefined, steps, call_depth)? {
                            generator::Step::Throw(e) => return Ok(RunOutcome::Thrown(e)),
                            generator::Step::Return(v) => {
                                stack.push(v);
                                ip += 1;
                                continue;
                            }
                            generator::Step::Yield(v) => value = v,
                            generator::Step::Await(_) => {
                                return Err(JsError::type_error("unsupported async delegate"));
                            }
                        }
                        delegated = Some(delegate);
                    }
                    *frame = Some(generator::Frame {
                        env,
                        stack,
                        ip: ip + 1,
                        completion,
                        delegated,
                        awaiting: matches!(instruction, Instruction::GeneratorAwait),
                        ..generator::Frame::new(env)
                    });
                    return Ok(RunOutcome::Complete(value));
                }
                Instruction::Push(value) => stack.push(value.clone()),
                Instruction::Load(name) if name == "\0super-object" => {
                    let JsValue::Object(home) = self.load_binding(env, "\0home")? else {
                        return Err(JsError::type_error("missing method home object"));
                    };
                    stack.push(
                        self.object(*home)?
                            .prototype
                            .map_or(JsValue::Null, JsValue::Object),
                    );
                }
                Instruction::Load(name)
                | Instruction::LoadCallee(name)
                | Instruction::TypeofBinding(name) => {
                    let type_query = matches!(instruction, Instruction::TypeofBinding(_));
                    let mut receiver = None;
                    let value = match self.read_binding(
                        env,
                        name,
                        type_query,
                        steps,
                        call_depth,
                        &mut receiver,
                    )? {
                        CallOutcome::Value(value) => value,
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                    };
                    if matches!(instruction, Instruction::LoadCallee(_)) {
                        stack.push(match receiver {
                            Some(id) => JsValue::Object(id),
                            // A sloppy foreign function substitutes its own global object.
                            None if self.is_strict_function(&value)
                                || self.foreign_realm(&value).is_some() =>
                            {
                                JsValue::Undefined
                            }
                            None => JsValue::Object(self.global_object),
                        });
                    }
                    stack.push(if type_query {
                        self.typeof_value(&value)?
                    } else {
                        value
                    });
                }
                Instruction::Declare {
                    name,
                    kind,
                    has_initializer,
                } => {
                    let value = stack
                        .pop()
                        .expect("compiler must push declaration initializer");
                    self.declare_binding(env, name, *kind, *has_initializer, value)?;
                }
                Instruction::CheckObjectBinding => {
                    if matches!(stack.last(), Some(JsValue::Null | JsValue::Undefined)) {
                        return Err(JsError::type_error("cannot destructure null or undefined"));
                    }
                }
                Instruction::DupAt(offset) => {
                    let index = stack.len() - 1 - *offset;
                    stack.push(stack[index].clone());
                }
                Instruction::PatternKey(offset) => {
                    let index = stack.len() - 1 - *offset;
                    let key = match self.coerce_with_methods(
                        stack[index].clone(),
                        ["toString", "valueOf"],
                        steps,
                        call_depth,
                    )? {
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                        CallOutcome::Value(value) => value,
                    };
                    stack[index] = match key {
                        JsValue::Symbol(_) | JsValue::String(_) | JsValue::Utf16(_) => key,
                        JsValue::Number(0.0) => JsValue::String("0".into()),
                        other => JsValue::String(to_property_key(other)),
                    };
                }
                Instruction::InferBindingName(name) => {
                    if let Some(JsValue::Object(id)) = stack.last()
                        && matches!(self.object(*id)?.properties.get("name"), Some(JsValue::String(value)) if value.is_empty())
                    {
                        self.object_mut(*id)?
                            .properties
                            .insert("name".into(), JsValue::String(name.clone()));
                    }
                }
                Instruction::PrepareParameters(names) => {
                    for name in names {
                        self.environments[env.slot()].bindings.insert(
                            name.clone(),
                            Binding {
                                value: JsValue::Symbol(JsSymbol {
                                    id: UNINITIALIZED_PARAMETER,
                                    description: None,
                                }),
                                mutable: true,
                                declaration_kind: VariableKind::Var,
                            },
                        );
                    }
                }
                Instruction::ObjectRest { saved, refs } => {
                    let end = stack.len() - *refs;
                    let start = end - *saved - 1;
                    let mut inputs = stack.drain(start..end);
                    let source = inputs.next().expect("binding source");
                    let excluded: Vec<PropertyKey> = inputs
                        .map(|key| match key {
                            JsValue::Symbol(symbol) => PropertyKey::Symbol(symbol.id),
                            other => PropertyKey::Name(to_property_key(other)),
                        })
                        .collect();
                    let target = self.allocate_object(
                        ObjectKind::Ordinary,
                        Some(self.object_prototype),
                        HashMap::new(),
                    )?;
                    self.copy_data_properties(target, source, &excluded)?;
                    stack.push(JsValue::Object(target));
                }
                Instruction::Assign(name) => {
                    let value = stack
                        .last()
                        .expect("compiler must leave assignment value on stack")
                        .clone();
                    if let CallOutcome::Thrown(value) =
                        self.write_binding(env, name, value, steps, call_depth)?
                    {
                        return Ok(RunOutcome::Thrown(value));
                    }
                }
                Instruction::UpdateBinding { name, op, prefix } => {
                    let previous =
                        match self.read_binding(env, name, false, steps, call_depth, &mut None)? {
                            CallOutcome::Value(value) => value,
                            CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                        };
                    if matches!(previous, JsValue::Symbol(_)) {
                        return Err(JsError::type_error("cannot convert Symbol to number"));
                    }
                    let previous = self
                        .bigint_value(&previous)
                        .map(JsValue::BigInt)
                        .unwrap_or(previous);
                    let updated = apply_update(*op, &previous)?;
                    if let CallOutcome::Thrown(value) =
                        self.write_binding(env, name, updated.clone(), steps, call_depth)?
                    {
                        return Ok(RunOutcome::Thrown(value));
                    }
                    stack.push(if *prefix { updated } else { previous });
                }
                Instruction::UpdateProperty { op, prefix } => {
                    let key = stack.pop().expect("compiler must push update property key");
                    let target = stack
                        .pop()
                        .expect("compiler must push update property target");
                    let previous = if let JsValue::Symbol(symbol) = &key {
                        self.get_symbol_property(&target, symbol)?
                    } else {
                        self.get_property(&target, &to_property_key(key.clone()))?
                    };
                    if matches!(previous, JsValue::Symbol(_)) {
                        return Err(JsError::type_error("cannot convert Symbol to number"));
                    }
                    let previous = self
                        .bigint_value(&previous)
                        .map(JsValue::BigInt)
                        .unwrap_or(previous);
                    let updated = apply_update(*op, &previous)?;
                    if let JsValue::Symbol(symbol) = key {
                        self.set_symbol_property(&target, &symbol, updated.clone())?;
                    } else {
                        self.set_property(&target, &to_property_key(key), updated.clone())?;
                    }
                    stack.push(if *prefix { updated } else { previous });
                }
                Instruction::CreateObject => {
                    let id = self.allocate_object(
                        ObjectKind::Ordinary,
                        Some(self.object_prototype),
                        HashMap::new(),
                    )?;
                    stack.push(JsValue::Object(id));
                }
                Instruction::DefineObjectProperty {
                    prototype_setter,
                    kind,
                } => {
                    let value = stack.pop().expect("compiler must push property value");
                    let key = stack.pop().expect("compiler must push property key");
                    let Some(JsValue::Object(target)) = stack.last() else {
                        unreachable!("compiler must leave an object for property initialization");
                    };
                    if *kind == ObjectPropertyKind::Spread {
                        self.copy_data_properties(*target, value, &[])?;
                    } else if *prototype_setter {
                        match value {
                            JsValue::Object(id) => self.object_mut(*target)?.prototype = Some(id),
                            JsValue::Null => self.object_mut(*target)?.prototype = None,
                            _ => {}
                        }
                    } else {
                        if let JsValue::Object(method) = value
                            && matches!(self.object(method)?.function.as_ref().map(|f|&f.implementation),Some(FunctionImplementation::User{template,..}) if template.is_method && template.name.is_none())
                        {
                            let base = match &key {
                                JsValue::Symbol(s) => s
                                    .description
                                    .as_ref()
                                    .map(|v| format!("[{v}]"))
                                    .unwrap_or_default(),
                                _ => key.to_js_string(),
                            };
                            let name = match kind {
                                ObjectPropertyKind::Getter => format!("get {base}"),
                                ObjectPropertyKind::Setter => format!("set {base}"),
                                _ => base,
                            };
                            self.object_mut(method)?
                                .properties
                                .insert("name".into(), JsValue::String(name));
                        }
                        let key = match key {
                            JsValue::Symbol(symbol) => PropertyKey::Symbol(symbol.id),
                            key => PropertyKey::Name(to_property_key(key)),
                        };
                        self.define_literal_property(*target, key, value, *kind)?;
                    }
                }
                Instruction::CreateRegExp { pattern, flags } => {
                    let value = self.allocate_regexp_object(pattern, flags)?;
                    stack.push(JsValue::Object(value));
                }
                Instruction::DynamicImport { phase, options } => {
                    let options = if *options {
                        stack.pop().expect("dynamic import options")
                    } else {
                        JsValue::Undefined
                    };
                    let specifier = stack.pop().expect("dynamic import operand");
                    stack.push(self.queue_import(
                        env,
                        specifier,
                        (*phase, options),
                        steps,
                        call_depth,
                    )?);
                }
                Instruction::ImportMeta => stack.push(self.import_meta(env)?),
                Instruction::TemplateStrings(site) => stack.push(self.template_strings(site)?),
                Instruction::CreateSpreadArray(present, spread) => {
                    let values = stack.split_off(stack.len() - present.len());
                    let mut props = HashMap::new();
                    let length = self.expand_items(values, spread, |index, source, value| {
                        if present[source] {
                            props.insert(index.to_string(), value);
                        }
                    })?;
                    props.insert("length".into(), JsValue::Number(length as f64));
                    let id =
                        self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)?;
                    stack.push(JsValue::Object(id));
                }
                Instruction::CreateArray(present) => {
                    let mut values = Vec::with_capacity(present.len());
                    for _ in 0..present.len() {
                        values.push(
                            stack
                                .pop()
                                .expect("compiler must push every array element slot"),
                        );
                    }
                    values.reverse();

                    let mut properties = HashMap::new();
                    for (index, (value, present)) in
                        values.into_iter().zip(present.iter().copied()).enumerate()
                    {
                        if present {
                            properties.insert(index.to_string(), value);
                        }
                    }
                    properties.insert("length".into(), JsValue::Number(present.len() as f64));
                    let id = self.allocate_object(
                        ObjectKind::Array,
                        Some(self.array_prototype),
                        properties,
                    )?;
                    stack.push(JsValue::Object(id));
                }
                Instruction::IteratorStart(_)
                | Instruction::IteratorUsing
                | Instruction::IteratorNext
                | Instruction::IteratorUnpack
                | Instruction::IteratorValue
                | Instruction::IteratorSkip
                | Instruction::IteratorRest
                | Instruction::IteratorClose(_) => {
                    if let Some(e) =
                        self.run_iterator_op(instruction, &mut stack, iterators, steps, call_depth)?
                    {
                        return Ok(RunOutcome::Thrown(e));
                    }
                }
                Instruction::ToForOfValues => {
                    let iterable = stack.pop().expect("compiler must push iterable");
                    let values = match self.snapshot_or_generator(&iterable, steps, call_depth)? {
                        Ok(values) => values,
                        Err(e) => return Ok(RunOutcome::Thrown(e)),
                    };
                    let mut properties = HashMap::new();
                    for (index, value) in values.iter().enumerate() {
                        properties.insert(index.to_string(), value.clone());
                    }
                    properties.insert("length".into(), JsValue::Number(values.len() as f64));
                    let snapshot = self.allocate_object(
                        ObjectKind::Array,
                        Some(self.array_prototype),
                        properties,
                    )?;
                    stack.push(JsValue::Object(snapshot));
                }
                Instruction::ToForInKeys => {
                    let object = stack.pop().expect("compiler must push enumeration target");
                    let mut keys = match &object {
                        JsValue::Object(id) => {
                            let value = self.object(*id)?;
                            let mut keys = value
                                .properties
                                .keys()
                                .filter(|key| {
                                    value
                                        .attributes
                                        .as_ref()
                                        .and_then(|attributes| {
                                            attributes.get(&PropertyKey::Name((*key).clone()))
                                        })
                                        .is_none_or(|flags| flags.enumerable)
                                })
                                .cloned()
                                .collect::<Vec<_>>();
                            if value.kind == ObjectKind::Array {
                                keys.retain(|key| key != "length");
                            }
                            keys
                        }
                        JsValue::String(value) => (0..value.encode_utf16().count())
                            .map(|index| index.to_string())
                            .collect::<Vec<_>>(),
                        JsValue::Undefined | JsValue::Null => Vec::new(),
                        _ => Vec::new(),
                    };
                    if keys.len() > 4096 {
                        return Err(JsError::execution_limit("for-in key budget exceeded"));
                    }
                    // Stable numeric order; insertion ordering and inherited
                    // enumerability require a later property-descriptor model.
                    keys.sort_by(|a, b| match (a.parse::<u32>(), b.parse::<u32>()) {
                        (Ok(left), Ok(right)) => left.cmp(&right),
                        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                        _ => a.cmp(b),
                    });
                    let mut properties = HashMap::new();
                    for (index, key) in keys.iter().enumerate() {
                        properties.insert(index.to_string(), JsValue::String(key.clone()));
                    }
                    properties.insert("length".into(), JsValue::Number(keys.len() as f64));
                    let snapshot = self.allocate_object(
                        ObjectKind::Array,
                        Some(self.array_prototype),
                        properties,
                    )?;
                    stack.push(JsValue::Object(snapshot));
                }
                Instruction::CreateFunction(template) => {
                    // For a concise method, capture the literal object itself.
                    // Reflecting its prototype at each access permits later
                    // prototype replacement and preserves a borrowed receiver.
                    let closure = if template.is_method {
                        let home = stack[stack.len() - 2].clone();
                        let scope = self.allocate_environment(Some(env), EnvironmentKind::Block)?;
                        self.declare_binding(scope, "\0home", VariableKind::Const, true, home)?;
                        scope
                    } else {
                        env
                    };
                    let id = self.allocate_function(template.clone(), closure)?;
                    stack.push(JsValue::Object(id));
                }
                Instruction::CreateClass(template) => {
                    match self.create_class(template, env, &mut stack, steps, call_depth)? {
                        CallOutcome::Value(value) => stack.push(value),
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                    }
                }
                Instruction::ConstructSuper(count, spread) => {
                    let arguments = self.call_arguments(&mut stack, *count, spread)?;
                    match self.call_super(env, arguments, steps, call_depth)? {
                        CallOutcome::Value(value) => stack.push(value),
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                    }
                }
                Instruction::GetSuper | Instruction::SetSuper | Instruction::UpdateSuper { .. } => {
                    self.super_property(instruction, env, &mut stack)?;
                }
                Instruction::GetProperty => {
                    let key = stack
                        .pop()
                        .expect("compiler must push computed property key");
                    let target = stack.pop().expect("compiler must push property target");
                    if let JsValue::Object(id) = target
                        && matches!(self.object(id)?.kind, ObjectKind::Proxy(_))
                    {
                        match self.proxy_op(id, "get", &[key, target], steps, call_depth)? {
                            CallOutcome::Value(v) => stack.push(v),
                            CallOutcome::Thrown(e) => return Ok(RunOutcome::Thrown(e)),
                        }
                        ip += 1;
                        continue;
                    }
                    let name = if trace_calls {
                        let raw = to_property_key(key.clone());
                        Some(
                            raw.chars()
                                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                                .take(48)
                                .collect::<String>(),
                        )
                    } else {
                        None
                    };
                    // Return an accessor to the interpreter so it runs under this
                    // frame's budget and preserves the exact thrown JS value.
                    let mut getter = None;
                    let result = if let JsValue::Symbol(symbol) = key {
                        self.read_symbol(&target, &symbol, Some(&mut getter))
                    } else {
                        self.read_property(&target, &to_property_key(key), Some(&mut getter))
                    };
                    if let Some(function) = getter {
                        match self.call_value(function, target, vec![], steps, call_depth + 1)? {
                            CallOutcome::Value(v) => stack.push(v),
                            CallOutcome::Thrown(e) => return Ok(RunOutcome::Thrown(e)),
                        }
                        ip += 1;
                        continue;
                    }
                    let result = result.map_err(|error| {
                        if trace_calls
                            && matches!(target, JsValue::Null | JsValue::Undefined)
                            && !recent_nullish_reads.is_empty()
                        {
                            JsError::type_error(format!(
                                "{} [recent nullish reads, not necessarily causal: {}]",
                                error.message,
                                recent_nullish_reads.join(", ")
                            ))
                        } else {
                            error
                        }
                    })?;
                    if let Some(name) = name {
                        if matches!(result, JsValue::Null | JsValue::Undefined) {
                            if recent_nullish_reads.len() == 4 {
                                recent_nullish_reads.remove(0);
                            }
                            recent_nullish_reads.push(format!("property {name}"));
                        }
                        if recent_property_reads.len() == 16 {
                            recent_property_reads.remove(0);
                        }
                        recent_property_reads.push((stack.len(), target, result.clone(), name));
                    }
                    stack.push(result);
                }
                Instruction::SetProperty => {
                    let value = stack
                        .pop()
                        .expect("compiler must push property assignment value");
                    let key = stack
                        .pop()
                        .expect("compiler must push property assignment key");
                    let target = stack
                        .pop()
                        .expect("compiler must push property assignment target");
                    if let JsValue::Object(id) = target
                        && matches!(self.object(id)?.kind, ObjectKind::Proxy(_))
                    {
                        match self.proxy_op(
                            id,
                            "set",
                            &[key, value.clone(), target],
                            steps,
                            call_depth,
                        )? {
                            CallOutcome::Value(_) => stack.push(value),
                            CallOutcome::Thrown(e) => return Ok(RunOutcome::Thrown(e)),
                        }
                        ip += 1;
                        continue;
                    }
                    if let JsValue::Symbol(symbol) = key {
                        self.set_symbol_property(&target, &symbol, value.clone())?;
                    } else {
                        self.set_property(&target, &to_property_key(key), value.clone())?;
                    }
                    stack.push(value);
                }
                Instruction::Call {
                    argument_count,
                    has_receiver,
                    spread,
                    direct_eval,
                } => {
                    let arguments = self.call_arguments(&mut stack, *argument_count, spread)?;
                    let callee_slot = stack.len().saturating_sub(1);
                    let callee = stack.pop().expect("compiler must push function callee");
                    let this_value = if *has_receiver {
                        stack
                            .pop()
                            .expect("compiler must preserve method receiver before callee")
                    } else if self.is_strict_function(&callee)
                        || self.foreign_realm(&callee).is_some()
                    {
                        JsValue::Undefined
                    } else {
                        JsValue::Object(self.global_object)
                    };
                    if trace_calls && *has_receiver {
                        let callable = match &callee {
                            JsValue::Object(id) => self.object(*id)?.function.is_some(),
                            _ => false,
                        };
                        if !callable
                            && let Some((_, _, _, name)) = recent_property_reads.iter().rev().find(
                                |(slot, receiver, value, _)| {
                                    *slot == callee_slot
                                        && receiver == &this_value
                                        && value == &callee
                                },
                            )
                        {
                            return Err(JsError::type_error(format!(
                                "value is not callable (member {name})"
                            )));
                        }
                    }
                    let call_name = if trace_calls && *has_receiver {
                        recent_property_reads
                            .iter()
                            .rev()
                            .find(|(slot, receiver, value, _)| {
                                *slot == callee_slot && receiver == &this_value && value == &callee
                            })
                            .map(|(_, _, _, name)| name.clone())
                    } else {
                        None
                    };
                    if !resumable
                        && env == start_env
                        && !*direct_eval
                        && self.restart_tail(code, ip, env, &callee, &arguments)
                    {
                        stack.clear();
                        completion = JsValue::Undefined;
                        ip = 0;
                        continue;
                    }
                    let result = if *direct_eval && self.is_intrinsic_eval(&callee)? {
                        self.dynamic_eval(arguments, env, steps, call_depth + 1)?
                    } else {
                        self.call_value(callee, this_value, arguments, steps, call_depth + 1)?
                    };
                    match result {
                        CallOutcome::Value(value) => {
                            if matches!(value, JsValue::Null | JsValue::Undefined)
                                && let Some(name) = call_name
                            {
                                if recent_nullish_reads.len() == 4 {
                                    recent_nullish_reads.remove(0);
                                }
                                recent_nullish_reads.push(format!("call {name}"));
                            }
                            stack.push(value)
                        }
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                    }
                }
                Instruction::Construct(argument_count, spread) => {
                    let arguments = self.call_arguments(&mut stack, *argument_count, spread)?;
                    let callee = stack.pop().expect("compiler must push constructor callee");
                    match self.construct_value(callee, arguments, steps, call_depth + 1)? {
                        CallOutcome::Value(value) => stack.push(value),
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                    }
                }
                Instruction::Unary(op) => {
                    let value = stack.pop().expect("compiler must push unary operand");
                    if matches!(value, JsValue::Symbol(_))
                        && matches!(op, UnaryOp::Plus | UnaryOp::Minus | UnaryOp::BitwiseNot)
                    {
                        return Err(JsError::type_error("cannot convert Symbol to number"));
                    }
                    let result = if *op == UnaryOp::Typeof {
                        self.typeof_value(&value)?
                    } else if let Some(n) = self.bigint_value(&value) {
                        match op {
                            UnaryOp::Plus => {
                                return Err(JsError::type_error(
                                    "unary plus cannot convert BigInt",
                                ));
                            }
                            UnaryOp::Minus => {
                                JsValue::BigInt(n.checked_neg().ok_or_else(bigint::overflow)?)
                            }
                            UnaryOp::BitwiseNot => JsValue::BigInt(!n),
                            _ => apply_unary(*op, value),
                        }
                    } else {
                        apply_unary(*op, value)
                    };
                    stack.push(result);
                }
                Instruction::DeleteBinding(name) => {
                    // An absent identifier is not a ReferenceError for delete.
                    match self.with_receiver(env, name, steps, call_depth)? {
                        CallOutcome::Thrown(e) => return Ok(RunOutcome::Thrown(e)),
                        CallOutcome::Value(object @ JsValue::Object(_)) => {
                            match self.with_property(
                                "deleteProperty",
                                vec![object, JsValue::String(name.clone())],
                                steps,
                                call_depth,
                            )? {
                                CallOutcome::Value(value) => stack.push(value),
                                CallOutcome::Thrown(e) => return Ok(RunOutcome::Thrown(e)),
                            }
                        }
                        _ => stack.push(JsValue::Boolean(
                            self.find_binding_environment(env, name).is_none(),
                        )),
                    }
                }
                Instruction::DeleteProperty => {
                    let key = stack.pop().expect("compiler must push delete key");
                    let target = stack.pop().expect("compiler must push delete target");
                    if let JsValue::Object(id) = target
                        && matches!(self.object(id)?.kind, ObjectKind::Proxy(_))
                    {
                        match self.proxy_op(id, "deleteProperty", &[key], steps, call_depth)? {
                            CallOutcome::Value(v) => stack.push(v),
                            CallOutcome::Thrown(e) => return Ok(RunOutcome::Thrown(e)),
                        }
                        ip += 1;
                        continue;
                    }
                    if let JsValue::Symbol(symbol) = key {
                        let deleted = match target {
                            JsValue::Null | JsValue::Undefined => {
                                return Err(JsError::type_error(
                                    "cannot delete properties of null or undefined",
                                ));
                            }
                            JsValue::Object(id) => {
                                let kind = self.object(id)?.kind;
                                if matches!(
                                    kind,
                                    ObjectKind::Ordinary | ObjectKind::Array | ObjectKind::Function
                                ) {
                                    let property = PropertyKey::Symbol(symbol.id);
                                    let exists = self
                                        .object(id)?
                                        .symbol_properties
                                        .as_ref()
                                        .is_some_and(|props| props.contains_key(&symbol.id));
                                    if exists
                                        && !self
                                            .own_property_attributes(id, &property)?
                                            .configurable
                                    {
                                        false
                                    } else {
                                        self.symbol_order.remove(&(id, symbol.id));
                                        let object = self.object_mut(id)?;
                                        if let Some(properties) = &mut object.symbol_properties {
                                            properties.remove(&symbol.id);
                                            if properties.is_empty() {
                                                object.symbol_properties = None;
                                            }
                                        }
                                        if let Some(attributes) = &mut object.attributes {
                                            attributes.remove(&property);
                                            if attributes.is_empty() {
                                                object.attributes = None;
                                            }
                                        }
                                        true
                                    }
                                } else {
                                    false
                                }
                            }
                            _ => true,
                        };
                        stack.push(JsValue::Boolean(deleted));
                        ip = ip.saturating_add(1);
                        continue;
                    }
                    let key = to_property_key(key);
                    let deleted = match target {
                        JsValue::Null | JsValue::Undefined => {
                            return Err(JsError::type_error(
                                "cannot delete properties of null or undefined",
                            ));
                        }
                        JsValue::Object(id) => {
                            let kind = self.object(id)?.kind;
                            if id == self.global_object
                                && self
                                    .find_binding_environment(self.global_env, &key)
                                    .is_some()
                                || kind == ObjectKind::Array && key == "length"
                            {
                                false
                            } else if matches!(
                                kind,
                                ObjectKind::Ordinary | ObjectKind::Array | ObjectKind::Function
                            ) {
                                let property = PropertyKey::Name(key.clone());
                                let exists = self.object(id)?.properties.contains_key(&key);
                                if exists
                                    && !self.own_property_attributes(id, &property)?.configurable
                                {
                                    false
                                } else {
                                    if let Some(keys) = self.key_order.get_mut(&id) {
                                        keys.remove(&key);
                                    }
                                    let object = self.object_mut(id)?;
                                    object.properties.remove(&key);
                                    if let Some(attributes) = &mut object.attributes {
                                        attributes.remove(&property);
                                        if attributes.is_empty() {
                                            object.attributes = None;
                                        }
                                    }
                                    true
                                }
                            } else {
                                // Host/DOM objects have separate backing state.
                                false
                            }
                        }
                        _ => true,
                    };
                    stack.push(JsValue::Boolean(deleted));
                }
                Instruction::Binary(op) => {
                    let right = stack.pop().expect("compiler must push right operand");
                    let left = stack.pop().expect("compiler must push left operand");
                    match self.binary_with_coercion(*op, left, right, steps, call_depth)? {
                        CallOutcome::Value(value) => stack.push(value),
                        CallOutcome::Thrown(value) => return Ok(RunOutcome::Thrown(value)),
                    }
                }
                Instruction::Dup => {
                    let value = stack
                        .last()
                        .expect("compiler must leave a value to duplicate")
                        .clone();
                    stack.push(value);
                }
                Instruction::Dup2 => {
                    let count = stack.len();
                    let object = stack[count - 2].clone();
                    let property = stack[count - 1].clone();
                    stack.push(object);
                    stack.push(property);
                }
                Instruction::DiscardPropertyReference => {
                    let value = stack.pop().expect("compiler must leave a property value");
                    stack.truncate(stack.len() - 2);
                    stack.push(value);
                }
                Instruction::Pop => {
                    stack.pop().expect("compiler must leave a value to pop");
                }
                Instruction::EnterScope => {
                    env = self.allocate_environment(Some(env), EnvironmentKind::Block)?;
                }
                Instruction::EnterWith => {
                    let value = stack.pop().expect("compiler must push the with object");
                    env = self.enter_with(env, value)?;
                }
                Instruction::ExitScope => {
                    env = self.parent_environment(env)?;
                }
                Instruction::UnwindScopes(count) => {
                    for _ in 0..*count {
                        env = self.parent_environment(env)?;
                    }
                }
                Instruction::Jump(target) => {
                    debug_assert!(*target <= code.len());
                    ip = *target;
                    continue;
                }
                Instruction::JumpIfFalse(target) => {
                    let value = stack
                        .last()
                        .expect("compiler must leave branch condition on stack");
                    if !value.is_truthy() {
                        debug_assert!(*target <= code.len());
                        ip = *target;
                        continue;
                    }
                }
                Instruction::JumpIfTrue(target) => {
                    let value = stack
                        .last()
                        .expect("compiler must leave branch condition on stack");
                    if value.is_truthy() {
                        debug_assert!(*target <= code.len());
                        ip = *target;
                        continue;
                    }
                }
                Instruction::JumpIfNullish(target) => {
                    let value = stack
                        .last()
                        .expect("compiler must leave branch condition on stack");
                    if matches!(value, JsValue::Null | JsValue::Undefined) {
                        debug_assert!(*target <= code.len());
                        ip = *target;
                        continue;
                    }
                }
                Instruction::Try {
                    template,
                    break_target,
                    break_unwind,
                    continue_target,
                    continue_unwind,
                    labeled_breaks,
                    labeled_continues,
                } => {
                    let result = if resumable {
                        if call_depth >= self.call_depth_budget {
                            return Err(JsError::execution_limit("try frame nesting exceeded"));
                        }
                        let mut child = Some(
                            suspended_try
                                .take()
                                .map(|state| *state)
                                .unwrap_or_else(|| generator::Frame::new(env)),
                        );
                        let outcome = match self.run_frame(
                            &template.try_code,
                            env,
                            steps,
                            call_depth + 1,
                            &mut child,
                        ) {
                            Ok(value) => value,
                            Err(error) => {
                                if let Some(value) = self.error_object_from_runtime_error(&error)? {
                                    RunOutcome::Thrown(value)
                                } else {
                                    return Err(error);
                                }
                            }
                        };
                        if let Some(child) = child {
                            *frame = Some(generator::Frame {
                                stack,
                                completion,
                                ip,
                                awaiting: child.awaiting,
                                child: Some(Box::new(child)),
                                ..generator::Frame::new(env)
                            });
                            return Ok(outcome);
                        }
                        outcome
                    } else {
                        self.run_code_catching_runtime_errors(
                            &template.try_code,
                            env,
                            steps,
                            call_depth,
                        )?
                    };
                    match self.complete_try(template, env, steps, call_depth, result)? {
                        RunOutcome::Complete(value) => completion = value,
                        RunOutcome::Break(label) => {
                            let destination = match &label {
                                Some(label) => labeled_breaks
                                    .iter()
                                    .find(|jump| &jump.name == label)
                                    .map(|jump| (jump.target, jump.unwind)),
                                None => break_target.map(|target| (target, *break_unwind)),
                            };
                            let Some((target, unwind)) = destination else {
                                return Ok(RunOutcome::Break(label));
                            };
                            debug_assert!(target != usize::MAX && target <= code.len());
                            for _ in 0..unwind {
                                env = self.parent_environment(env)?;
                            }
                            ip = target;
                            continue;
                        }
                        RunOutcome::Continue(label) => {
                            let destination = match &label {
                                Some(label) => labeled_continues
                                    .iter()
                                    .find(|jump| &jump.name == label)
                                    .map(|jump| (jump.target, jump.unwind)),
                                None => continue_target.map(|target| (target, *continue_unwind)),
                            };
                            let Some((target, unwind)) = destination else {
                                return Ok(RunOutcome::Continue(label));
                            };
                            debug_assert!(target != usize::MAX && target <= code.len());
                            for _ in 0..unwind {
                                env = self.parent_environment(env)?;
                            }
                            ip = target;
                            continue;
                        }
                        outcome => return Ok(outcome),
                    }
                }
                Instruction::Throw => {
                    let value = stack.pop().expect("compiler must push thrown value");
                    return Ok(RunOutcome::Thrown(value));
                }
                Instruction::BreakSignal(label) => return Ok(RunOutcome::Break(label.clone())),
                Instruction::ContinueSignal(label) => {
                    return Ok(RunOutcome::Continue(label.clone()));
                }
                Instruction::Return => {
                    let value = stack
                        .pop()
                        .expect("compiler must push function return value");
                    return Ok(RunOutcome::Returned(value));
                }
                Instruction::SetCompletion => {
                    completion = stack.pop().expect("compiler must push completion value");
                }
                Instruction::Halt => break,
            }

            ip = ip.saturating_add(1);
        }

        debug_assert!(stack.is_empty());
        Ok(RunOutcome::Complete(completion))
    }

    fn complete_try(
        &mut self,
        template: &TryTemplate,
        env: EnvironmentId,
        steps: &mut usize,
        call_depth: usize,
        mut outcome: RunOutcome,
    ) -> Result<RunOutcome, JsError> {
        if let RunOutcome::Thrown(value) = outcome.clone()
            && let Some(catch_code) = &template.catch_code
        {
            let catch_env = self.allocate_environment(Some(env), EnvironmentKind::Block)?;
            if let Some(param) = &template.catch_param {
                self.environments[catch_env.slot()].bindings.insert(
                    param.clone(),
                    Binding {
                        value,
                        mutable: true,
                        declaration_kind: VariableKind::Let,
                    },
                );
            }
            outcome =
                self.run_code_catching_runtime_errors(catch_code, catch_env, steps, call_depth)?;
        }

        if let Some(finally_code) = &template.finally_code {
            let finally_outcome =
                self.run_code_catching_runtime_errors(finally_code, env, steps, call_depth)?;
            if !matches!(finally_outcome, RunOutcome::Complete(_)) {
                outcome = finally_outcome;
            }
        }

        Ok(outcome)
    }

    fn run_code_catching_runtime_errors(
        &mut self,
        code: &[Instruction],
        env: EnvironmentId,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<RunOutcome, JsError> {
        match self.run_code(code, env, steps, call_depth) {
            Ok(outcome) => Ok(outcome),
            Err(error) => {
                if let Some(value) = self.error_object_from_runtime_error(&error)? {
                    Ok(RunOutcome::Thrown(value))
                } else {
                    Err(error)
                }
            }
        }
    }

    #[inline(always)]
    fn call_value(
        &mut self,
        callee: JsValue,
        this_value: JsValue,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if self.test_realms.is_some() {
            return self.call_in_test_realm(callee, this_value, arguments, steps, call_depth);
        }
        self.call_with_new_target(callee, this_value, arguments, steps, call_depth, None)
    }

    fn call_with_new_target(
        &mut self,
        callee: JsValue,
        this_value: JsValue,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        call_depth: usize,
        new_target: Option<ObjectId>,
    ) -> Result<CallOutcome, JsError> {
        let _execution = ActiveExecutionGuard::enter(Arc::clone(&self.active_execution_depth));
        if call_depth > self.call_depth_budget {
            return Err(JsError::execution_limit(format!(
                "script exceeded call depth budget of {}",
                self.call_depth_budget
            )));
        }

        let JsValue::Object(id) = callee else {
            return Err(JsError::type_error("value is not callable"));
        };
        let function = self
            .object(id)?
            .function
            .clone()
            .ok_or_else(|| JsError::type_error("value is not callable"))?;

        match function.implementation {
            FunctionImplementation::Builtin(
                op @ (BuiltinFunction::JsonParse | BuiltinFunction::JsonStringify),
            ) => self.call_json(op, arguments, steps, call_depth),
            FunctionImplementation::Builtin(BuiltinFunction::BigInt) => {
                self.bigint_constructor(arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Eval) => {
                self.dynamic_eval(arguments, self.global_env, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::FunctionConstructor) => {
                self.dynamic_function(arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Test262CreateRealm) => {
                self.create_test_realm()
            }
            FunctionImplementation::Builtin(BuiltinFunction::FunctionPrototype) => {
                Ok(CallOutcome::Value(JsValue::Undefined))
            }
            FunctionImplementation::Builtin(BuiltinFunction::ArrayOf)
                if self.is_custom_array_constructor(&this_value)? =>
            {
                self.array_of_constructor(this_value, arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::StringCharAt)
                if matches!(arguments.first(), Some(JsValue::Object(_)))
                    && !matches!(this_value, JsValue::Null | JsValue::Undefined) =>
            {
                match self.coerce_to_primitive(arguments[0].clone(), steps, call_depth)? {
                    CallOutcome::Value(v) => {
                        self.call_builtin(BuiltinFunction::StringCharAt, this_value, vec![v])
                    }
                    thrown => Ok(thrown),
                }
            }
            FunctionImplementation::Builtin(BuiltinFunction::Generator(op)) => {
                self.call_generator(op, this_value, arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Proxy(op)) => {
                self.call_proxy(id, op, this_value, arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Standard(op)) => {
                self.call_library(op, this_value, arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Walker(method)) => {
                self.call_walker(method, this_value, &arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Collection(op)) => {
                self.call_collection(op, this_value, arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Url(op)) => {
                self.call_url(op, this_value, arguments, steps, call_depth)
            }
            FunctionImplementation::Builtin(BuiltinFunction::Buffer(op)) => {
                self.call_buffer(op, this_value, &arguments, steps)
            }
            FunctionImplementation::Builtin(BuiltinFunction::FunctionCall) => {
                let receiver = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                self.call_value(
                    this_value,
                    receiver,
                    arguments.into_iter().skip(1).collect(),
                    steps,
                    call_depth + 1,
                )
            }
            FunctionImplementation::Builtin(BuiltinFunction::FunctionApply) => {
                // Validate the callable before reading an array-like object's getters.
                if !matches!(this_value, JsValue::Object(id) if self.object(id)?.function.is_some())
                {
                    return Err(JsError::type_error(
                        "Function.prototype.apply needs a callable receiver",
                    ));
                }
                let receiver = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                let values = match arguments.get(1) {
                    None | Some(JsValue::Undefined | JsValue::Null) => Vec::new(),
                    Some(source @ JsValue::Object(_)) => {
                        let length = self.get_property(source, "length")?;
                        if matches!(length, JsValue::Symbol(_)) {
                            return Err(JsError::type_error("cannot convert Symbol to number"));
                        }
                        let count = length.to_number().trunc() as usize;
                        if count > MAX_CALL_ARGUMENTS {
                            return Err(JsError::execution_limit("apply argument budget exceeded"));
                        }
                        let mut values = Vec::with_capacity(count);
                        for index in 0..count {
                            values.push(self.get_property(source, &index.to_string())?);
                        }
                        values
                    }
                    _ => return Err(JsError::type_error("apply arguments must be array-like")),
                };
                self.call_value(this_value, receiver, values, steps, call_depth + 1)
            }
            FunctionImplementation::Builtin(BuiltinFunction::FunctionBind) => {
                let JsValue::Object(target) = this_value.clone() else {
                    return Err(JsError::type_error(
                        "Function.prototype.bind needs a callable receiver",
                    ));
                };
                if self.object(target)?.function.is_none() {
                    return Err(JsError::type_error(
                        "Function.prototype.bind needs a callable receiver",
                    ));
                }
                let receiver = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                let pre_args: Vec<_> = arguments.into_iter().skip(1).collect();
                if pre_args.len() > MAX_CALL_ARGUMENTS {
                    return Err(JsError::execution_limit(
                        "bound function argument budget exceeded",
                    ));
                }
                let original_length = self.get_object_property(target, "length")?.to_number();
                let length = if original_length.is_nan() {
                    0.0
                } else {
                    (original_length - pre_args.len() as f64).max(0.0)
                };
                let original_name = self.get_object_property(target, "name")?.to_js_string();
                let bound = self.allocate_object_with_function(
                    ObjectKind::Function,
                    Some(self.function_prototype),
                    HashMap::from([
                        ("length".into(), JsValue::Number(length)),
                        (
                            "name".into(),
                            JsValue::String(format!("bound {original_name}")),
                        ),
                    ]),
                    Some(FunctionObject {
                        implementation: FunctionImplementation::Bound {
                            target: this_value,
                            receiver,
                            arguments: pre_args,
                        },
                    }),
                )?;
                Ok(CallOutcome::Value(JsValue::Object(bound)))
            }
            FunctionImplementation::Bound {
                target,
                receiver,
                arguments: pre_args,
            } => {
                if pre_args.len().saturating_add(arguments.len()) > MAX_CALL_ARGUMENTS {
                    return Err(JsError::execution_limit(
                        "bound function argument budget exceeded",
                    ));
                }
                let mut merged = pre_args;
                merged.extend(arguments);
                self.call_value(target, receiver, merged, steps, call_depth + 1)
            }
            FunctionImplementation::Builtin(BuiltinFunction::ArrayForEach) => {
                let JsValue::Object(array) = this_value.clone() else {
                    return Err(JsError::type_error(
                        "Array.forEach receiver must be an array",
                    ));
                };
                if self.object(array)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error(
                        "Array.forEach receiver must be an array",
                    ));
                }
                let callback = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                if !matches!(&callback, JsValue::Object(id) if self.object(*id)?.function.is_some())
                {
                    return Err(JsError::type_error(
                        "Array.forEach callback must be callable",
                    ));
                }
                let receiver = arguments.get(1).cloned().unwrap_or(JsValue::Undefined);
                let length = self.array_length(array)?;
                for index in 0..length {
                    if !self
                        .object(array)?
                        .properties
                        .contains_key(&index.to_string())
                    {
                        continue;
                    }
                    let value = self.get_property(&this_value, &index.to_string())?;
                    match self.call_value(
                        callback.clone(),
                        receiver.clone(),
                        vec![value, JsValue::Number(index as f64), this_value.clone()],
                        steps,
                        call_depth + 1,
                    )? {
                        CallOutcome::Value(_) => {}
                        CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                    }
                }
                Ok(CallOutcome::Value(JsValue::Undefined))
            }
            FunctionImplementation::Builtin(BuiltinFunction::ArrayMap) => {
                let JsValue::Object(array) = this_value.clone() else {
                    return Err(JsError::type_error("Array.map receiver must be an array"));
                };
                if self.object(array)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error("Array.map receiver must be an array"));
                }
                let callback = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                if !matches!(&callback, JsValue::Object(id) if self.object(*id)?.function.is_some())
                {
                    return Err(JsError::type_error("Array.map callback must be callable"));
                }
                let receiver = arguments.get(1).cloned().unwrap_or(JsValue::Undefined);
                let length = self.array_length(array)?;
                let mut properties = HashMap::new();
                for index in 0..length {
                    // Preserve holes and observe deletion/addition before each visit.
                    if !self
                        .object(array)?
                        .properties
                        .contains_key(&index.to_string())
                    {
                        continue;
                    }
                    let value = self.get_property(&this_value, &index.to_string())?;
                    let mapped = match self.call_value(
                        callback.clone(),
                        receiver.clone(),
                        vec![value, JsValue::Number(index as f64), this_value.clone()],
                        steps,
                        call_depth + 1,
                    )? {
                        CallOutcome::Value(value) => value,
                        CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                    };
                    properties.insert(index.to_string(), mapped);
                }
                properties.insert("length".into(), JsValue::Number(length as f64));
                let result = self.allocate_object(
                    ObjectKind::Array,
                    Some(self.array_prototype),
                    properties,
                )?;
                Ok(CallOutcome::Value(JsValue::Object(result)))
            }
            FunctionImplementation::Builtin(BuiltinFunction::ArrayFilter) => {
                let JsValue::Object(array) = this_value.clone() else {
                    return Err(JsError::type_error(
                        "Array.filter receiver must be an array",
                    ));
                };
                if self.object(array)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error(
                        "Array.filter receiver must be an array",
                    ));
                }
                let callback = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                if !matches!(&callback, JsValue::Object(id) if self.object(*id)?.function.is_some())
                {
                    return Err(JsError::type_error(
                        "Array.filter callback must be callable",
                    ));
                }
                let receiver = arguments.get(1).cloned().unwrap_or(JsValue::Undefined);
                let length = self.array_length(array)?;
                let mut properties = HashMap::new();
                let mut kept = 0_usize;
                for index in 0..length {
                    if !self
                        .object(array)?
                        .properties
                        .contains_key(&index.to_string())
                    {
                        continue;
                    }
                    let value = self.get_property(&this_value, &index.to_string())?;
                    let selected = match self.call_value(
                        callback.clone(),
                        receiver.clone(),
                        vec![
                            value.clone(),
                            JsValue::Number(index as f64),
                            this_value.clone(),
                        ],
                        steps,
                        call_depth + 1,
                    )? {
                        CallOutcome::Value(result) => result.is_truthy(),
                        CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                    };
                    if selected {
                        properties.insert(kept.to_string(), value);
                        kept += 1;
                    }
                }
                properties.insert("length".into(), JsValue::Number(kept as f64));
                let result = self.allocate_object(
                    ObjectKind::Array,
                    Some(self.array_prototype),
                    properties,
                )?;
                Ok(CallOutcome::Value(JsValue::Object(result)))
            }
            FunctionImplementation::Builtin(BuiltinFunction::ArraySort) => {
                let JsValue::Object(array) = this_value.clone() else {
                    return Err(JsError::type_error("Array.sort receiver must be an array"));
                };
                if self.object(array)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error("Array.sort receiver must be an array"));
                }
                let compare = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                if !matches!(compare, JsValue::Undefined)
                    && !matches!(&compare, JsValue::Object(id) if self.object(*id)?.function.is_some())
                {
                    return Err(JsError::type_error(
                        "Array.sort comparator must be callable",
                    ));
                }
                let length = self.array_length(array)?;
                let mut values = Vec::with_capacity(length);
                let mut undefined_count = 0;
                for index in 0..length {
                    let key = index.to_string();
                    if self.object(array)?.properties.contains_key(&key) {
                        let value = self.get_property(&this_value, &key)?;
                        if matches!(value, JsValue::Undefined) {
                            undefined_count += 1;
                        } else {
                            values.push(value);
                        }
                    }
                }
                // Bottom-up merge sort preserves equal-element order and bounds comparisons.
                let mut width = 1;
                while width < values.len() {
                    let mut merged = Vec::with_capacity(values.len());
                    for chunk in values.chunks(width * 2) {
                        let mid = width.min(chunk.len());
                        let (mut left, mut right) = (0, mid);
                        while left < mid && right < chunk.len() {
                            let order = if matches!(compare, JsValue::Undefined) {
                                chunk[left]
                                    .to_js_string()
                                    .encode_utf16()
                                    .cmp(chunk[right].to_js_string().encode_utf16())
                            } else {
                                let result = match self.call_value(
                                    compare.clone(),
                                    JsValue::Undefined,
                                    vec![chunk[left].clone(), chunk[right].clone()],
                                    steps,
                                    call_depth + 1,
                                )? {
                                    CallOutcome::Value(value) => value.to_number(),
                                    CallOutcome::Thrown(value) => {
                                        return Ok(CallOutcome::Thrown(value));
                                    }
                                };
                                if result < 0.0 {
                                    std::cmp::Ordering::Less
                                } else if result > 0.0 {
                                    std::cmp::Ordering::Greater
                                } else {
                                    std::cmp::Ordering::Equal
                                }
                            };
                            if order != std::cmp::Ordering::Greater {
                                merged.push(chunk[left].clone());
                                left += 1;
                            } else {
                                merged.push(chunk[right].clone());
                                right += 1;
                            }
                        }
                        merged.extend_from_slice(&chunk[left..mid]);
                        merged.extend_from_slice(&chunk[right..]);
                    }
                    values = merged;
                    width *= 2;
                }
                let defined_count = values.len();
                for (index, value) in values.into_iter().enumerate() {
                    self.set_property(&this_value, &index.to_string(), value)?;
                }
                for index in defined_count..defined_count + undefined_count {
                    self.set_property(&this_value, &index.to_string(), JsValue::Undefined)?;
                }
                for index in defined_count + undefined_count..length {
                    self.object_mut(array)?
                        .properties
                        .remove(&index.to_string());
                }
                Ok(CallOutcome::Value(this_value))
            }
            FunctionImplementation::Builtin(builtin) => {
                self.call_builtin(builtin, this_value, arguments)
            }
            FunctionImplementation::Class { .. } => {
                Err(JsError::type_error("class constructor requires new"))
            }
            FunctionImplementation::User { template, closure } => self.call_user_function(
                id, template, closure, this_value, arguments, steps, call_depth, new_target,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call_user_function(
        &mut self,
        function_id: ObjectId,
        template: Arc<FunctionTemplate>,
        closure: EnvironmentId,
        this_value: JsValue,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        call_depth: usize,
        new_target: Option<ObjectId>,
    ) -> Result<CallOutcome, JsError> {
        // Sloppy user functions substitute the global object for null/undefined
        // this. Builtins are strict: they must receive the original receiver.
        let this_value = if !template.is_arrow
            && !template.is_method
            && matches!(this_value, JsValue::Null | JsValue::Undefined)
            && !template.strict
            && !self.environments[closure.slot()].strict
        {
            JsValue::Object(self.global_object)
        } else {
            this_value
        };
        let function_env = self.allocate_environment(Some(closure), EnvironmentKind::Function)?;
        self.environments[function_env.slot()].strict |= template.strict || template.is_method;

        if !template.is_arrow {
            self.environments[function_env.slot()].bindings.insert(
                "\0new-target".into(),
                Binding {
                    value: new_target.map_or(JsValue::Undefined, JsValue::Object),
                    mutable: false,
                    declaration_kind: VariableKind::Const,
                },
            );
            self.environments[function_env.slot()].bindings.insert(
                "this".into(),
                Binding {
                    value: this_value,
                    mutable: false,
                    declaration_kind: VariableKind::Const,
                },
            );
            let arguments_object = self.allocate_arguments_object(&arguments)?;
            self.environments[function_env.slot()].bindings.insert(
                "arguments".into(),
                Binding {
                    value: JsValue::Object(arguments_object),
                    mutable: true,
                    declaration_kind: VariableKind::Var,
                },
            );
        }

        if !template.is_method
            && let Some(name) = &template.name
        {
            self.environments[function_env.slot()].bindings.insert(
                name.clone(),
                Binding {
                    value: JsValue::Object(function_id),
                    mutable: false,
                    declaration_kind: VariableKind::Const,
                },
            );
        }

        for (index, parameter) in template.params.iter().enumerate() {
            let value = arguments.get(index).cloned().unwrap_or(JsValue::Undefined);
            self.environments[function_env.slot()].bindings.insert(
                parameter.clone(),
                Binding {
                    value,
                    mutable: true,
                    declaration_kind: VariableKind::Var,
                },
            );
        }

        if let Some(name) = &template.rest {
            let rest = arguments.get(template.params.len()..).unwrap_or_default();
            let value = self.js_array_from_values(rest.to_vec())?;
            self.environments[function_env.slot()].bindings.insert(
                name.clone(),
                Binding {
                    value,
                    mutable: true,
                    declaration_kind: VariableKind::Var,
                },
            );
        }
        if template.is_generator
            || (template.is_async && template.code.iter().any(Instruction::suspends_async))
        {
            return self.start_generator(function_id, template, function_env, steps, call_depth);
        }
        let outcome = self.run_code(&template.code, function_env, steps, call_depth);
        if template.is_method
            && template.name.as_deref() == Some("constructor")
            && let Some(FunctionImplementation::Class { template, .. }) = self
                .object(function_id)?
                .function
                .as_ref()
                .map(|f| &f.implementation)
        {
            return self.class_constructor_result(outcome?, function_env, template.derived);
        }
        if template.is_async {
            let (method, value) = match outcome {
                Ok(RunOutcome::Returned(value)) => ("resolve", value),
                Ok(RunOutcome::Complete(_)) => ("resolve", JsValue::Undefined),
                Ok(RunOutcome::Thrown(value)) => ("reject", value),
                Err(error) if error.kind == JsErrorKind::ExecutionLimit => return Err(error),
                Err(error) => {
                    let constructor_name = match error.kind {
                        JsErrorKind::Reference => "ReferenceError",
                        JsErrorKind::Syntax => "SyntaxError",
                        _ => "TypeError",
                    };
                    let constructor = self
                        .global(constructor_name)
                        .cloned()
                        .ok_or_else(|| JsError::type_error("missing standard Error constructor"))?;
                    let value = match self.construct_value(
                        constructor,
                        vec![JsValue::String(error.message)],
                        steps,
                        call_depth + 1,
                    )? {
                        CallOutcome::Value(value) | CallOutcome::Thrown(value) => value,
                    };
                    ("reject", value)
                }
                Ok(RunOutcome::Break(_) | RunOutcome::Continue(_)) => {
                    return Err(JsError::type_error("jump escaped an async function body"));
                }
            };
            let promise = self
                .global("Promise")
                .cloned()
                .ok_or_else(|| JsError::type_error("missing Promise constructor"))?;
            let operation = self.get_property(&promise, method)?;
            return self.call_value(operation, promise, vec![value], steps, call_depth + 1);
        }
        match outcome? {
            RunOutcome::Returned(value) => Ok(CallOutcome::Value(value)),
            RunOutcome::Complete(_) => Ok(CallOutcome::Value(JsValue::Undefined)),
            RunOutcome::Thrown(value) => Ok(CallOutcome::Thrown(value)),
            RunOutcome::Break(_) => Err(JsError::type_error("break escaped a function body")),
            RunOutcome::Continue(_) => Err(JsError::type_error("continue escaped a function body")),
        }
    }

    fn call_builtin(
        &mut self,
        builtin: BuiltinFunction,
        this_value: JsValue,
        arguments: Vec<JsValue>,
    ) -> Result<CallOutcome, JsError> {
        if builtin == BuiltinFunction::DomCreateHtmlDocument {
            return self.create_html_document(this_value, &arguments);
        }
        if let JsValue::Object(id) = this_value
            && self.object(id)?.kind == ObjectKind::InertNode
            && let Some(result) = self.call_inert(id, builtin, &arguments)?
        {
            return Ok(result);
        }
        match builtin {
            BuiltinFunction::CanvasGetContext => {
                return self.canvas_get_context(this_value, arguments);
            }
            BuiltinFunction::CanvasFillRect => {
                return self.canvas_rect(this_value, arguments, false);
            }
            BuiltinFunction::CanvasClearRect => {
                return self.canvas_rect(this_value, arguments, true);
            }
            BuiltinFunction::DomElementConstructor
            | BuiltinFunction::DomNodeConstructor
            | BuiltinFunction::DomTextConstructor
            | BuiltinFunction::DomCommentConstructor
            | BuiltinFunction::DomFragmentConstructor
            | BuiltinFunction::DomCustomEventConstructor
            | BuiltinFunction::DomMouseEventConstructor => {
                return Err(JsError::type_error(
                    "DOM interface constructor requires new",
                ));
            }
            BuiltinFunction::Console(index) => {
                let mut line = String::new();
                for value in arguments {
                    if !line.is_empty() && line.len() < 2048 {
                        line.push(' ');
                    }
                    for ch in value.to_js_string().chars() {
                        if line.len() + ch.len_utf8() > 2048 {
                            break;
                        }
                        line.push(ch);
                    }
                    if line.len() >= 2048 {
                        break;
                    }
                }
                let level = ["log", "info", "warn", "error", "debug"][index];
                if self.console_records.len() >= 64 {
                    self.console_records.pop_front();
                }
                self.console_records.push_back((level.into(), line));
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            BuiltinFunction::StringConcat => {
                if matches!(this_value, JsValue::Null | JsValue::Undefined) {
                    return Err(JsError::type_error(
                        "String.concat requires non-null receiver",
                    ));
                }
                let mut text = match &this_value {
                    JsValue::Object(id) => self
                        .boxed_values
                        .get(id)
                        .unwrap_or(&this_value)
                        .to_js_string(),
                    _ => this_value.to_js_string(),
                };
                for argument in arguments {
                    let addition = argument.to_js_string();
                    if text.len().saturating_add(addition.len()) > 64 * 1024 {
                        return Err(JsError::execution_limit(
                            "String.concat output budget exceeded",
                        ));
                    }
                    text.push_str(&addition);
                }
                return Ok(CallOutcome::Value(JsValue::String(text)));
            }
            BuiltinFunction::ArrayConcat => {
                let JsValue::Object(id) = this_value.clone() else {
                    return Err(JsError::type_error("Array.concat requires array receiver"));
                };
                if self.object(id)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error("Array.concat requires array receiver"));
                }
                let mut props = HashMap::new();
                let mut length = 0_usize;
                for item in std::iter::once(this_value).chain(arguments) {
                    if let JsValue::Object(source) = &item
                        && self.object(*source)?.kind == ObjectKind::Array
                    {
                        let source_len = self.array_length(*source)?;
                        if length.saturating_add(source_len) > 4096 {
                            return Err(JsError::execution_limit(
                                "Array.concat output budget exceeded",
                            ));
                        }
                        let source_properties = &self.object(*source)?.properties;
                        for index in 0..source_len {
                            if let Some(value) = source_properties.get(&index.to_string()) {
                                props.insert((length + index).to_string(), value.clone());
                            }
                        }
                        length += source_len;
                    } else {
                        if length >= 4096 {
                            return Err(JsError::execution_limit(
                                "Array.concat output budget exceeded",
                            ));
                        }
                        props.insert(length.to_string(), item);
                        length += 1;
                    }
                }
                props.insert("length".into(), JsValue::Number(length as f64));
                let result =
                    self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)?;
                return Ok(CallOutcome::Value(JsValue::Object(result)));
            }
            BuiltinFunction::DateNow => {
                return Ok(CallOutcome::Value(JsValue::Number(
                    Self::epoch_milliseconds(),
                )));
            }
            BuiltinFunction::DateConstructor => {
                // Calling Date without new always returns the current textual date.
                return Ok(CallOutcome::Value(JsValue::String(
                    crate::date::utc_string(Self::epoch_milliseconds()),
                )));
            }
            BuiltinFunction::DateParse => {
                let milliseconds = arguments.first().map_or(f64::NAN, |value| {
                    crate::date::parse_iso(&value.to_js_string())
                });
                return Ok(CallOutcome::Value(JsValue::Number(milliseconds)));
            }
            BuiltinFunction::DateUtc => {
                let milliseconds = if arguments.is_empty() {
                    f64::NAN
                } else {
                    Self::date_fields_from_arguments(&arguments)
                };
                return Ok(CallOutcome::Value(JsValue::Number(milliseconds)));
            }
            BuiltinFunction::DateGetTime => {
                return Ok(CallOutcome::Value(JsValue::Number(
                    self.date_milliseconds(&this_value)?,
                )));
            }
            BuiltinFunction::DateToISOString => {
                let ms = self.date_milliseconds(&this_value)?;
                let string = crate::date::iso(ms).ok_or_else(|| {
                    JsError::type_error("Invalid time value for Date.toISOString")
                })?;
                return Ok(CallOutcome::Value(JsValue::String(string)));
            }
            BuiltinFunction::DateToUTCString => {
                return Ok(CallOutcome::Value(JsValue::String(
                    crate::date::utc_string(self.date_milliseconds(&this_value)?),
                )));
            }
            BuiltinFunction::DateUtcField(index) => {
                let ms = self.date_milliseconds(&this_value)?;
                return Ok(CallOutcome::Value(JsValue::Number(
                    crate::date::fields(ms).map_or(f64::NAN, |fields| fields[index] as f64),
                )));
            }
            BuiltinFunction::DateWeekday => {
                let current = self.date_milliseconds(&this_value)?;
                return Ok(CallOutcome::Value(JsValue::Number(crate::date::weekday(
                    current,
                ))));
            }
            BuiltinFunction::DateTimezoneOffset => {
                let current = self.date_milliseconds(&this_value)?;
                return Ok(CallOutcome::Value(JsValue::Number(if current.is_nan() {
                    f64::NAN
                } else {
                    0.0
                })));
            }
            BuiltinFunction::DateSetField(_) | BuiltinFunction::DateSetTime => {
                let current = self.date_milliseconds(&this_value)?;
                let count = match builtin {
                    BuiltinFunction::DateSetField(i) if i < 3 => 3 - i,
                    BuiltinFunction::DateSetField(i) => 7 - i,
                    _ => 1,
                };
                let mut input = [f64::NAN; 4];
                for (i, argument) in arguments.iter().take(count).enumerate() {
                    if matches!(argument, JsValue::Symbol(_)) {
                        return Err(JsError::type_error("cannot convert Symbol to number"));
                    }
                    input[i] = argument.to_number();
                }
                let updated = if let BuiltinFunction::DateSetField(index) = builtin {
                    crate::date::replace_fields(
                        current,
                        index,
                        &input[..arguments.len().clamp(1, count)],
                    )
                } else {
                    crate::date::clip(input[0])
                };
                let JsValue::Object(id) = this_value else {
                    unreachable!("validated Date receiver")
                };
                self.boxed_values.insert(id, JsValue::Number(updated));
                return Ok(CallOutcome::Value(JsValue::Number(updated)));
            }
            BuiltinFunction::SymbolConstructor => {
                let description = match arguments.first() {
                    None | Some(JsValue::Undefined) => None,
                    Some(JsValue::Symbol(_)) => {
                        return Err(JsError::type_error("cannot convert Symbol to string"));
                    }
                    Some(value) => Some(value.to_js_string()),
                };
                return Ok(CallOutcome::Value(self.next_symbol(description)?));
            }
            BuiltinFunction::SymbolFor => {
                let Some(input) = arguments.first() else {
                    let value = self.symbol_registry.get("undefined").cloned();
                    if let Some(value) = value {
                        return Ok(CallOutcome::Value(value));
                    }
                    let value = self.next_symbol(Some("undefined".into()))?;
                    self.symbol_registry
                        .insert("undefined".into(), value.clone());
                    return Ok(CallOutcome::Value(value));
                };
                if matches!(input, JsValue::Symbol(_)) {
                    return Err(JsError::type_error("cannot convert Symbol to registry key"));
                }
                let key = input.to_js_string();
                if let Some(existing) = self.symbol_registry.get(&key) {
                    return Ok(CallOutcome::Value(existing.clone()));
                }
                if self.symbol_registry.len() >= 4096 {
                    return Err(JsError::execution_limit(
                        "Symbol registry capacity exceeded",
                    ));
                }
                let symbol = self.next_symbol(Some(key.clone()))?;
                self.symbol_registry.insert(key, symbol.clone());
                return Ok(CallOutcome::Value(symbol));
            }
            BuiltinFunction::SymbolKeyFor => {
                let Some(JsValue::Symbol(symbol)) = arguments.first() else {
                    return Err(JsError::type_error("Symbol.keyFor requires a Symbol"));
                };
                return Ok(CallOutcome::Value(
                    self.symbol_registry.iter()
                        .find(|(_, value)| matches!(value, JsValue::Symbol(candidate) if candidate.id == symbol.id))
                        .map_or(JsValue::Undefined, |(key, _)| JsValue::String(key.clone())),
                ));
            }
            BuiltinFunction::SymbolToString | BuiltinFunction::SymbolValueOf => {
                let JsValue::Symbol(_) = this_value else {
                    return Err(JsError::type_error(
                        "Symbol method requires a Symbol receiver",
                    ));
                };
                if builtin == BuiltinFunction::SymbolToString {
                    return Ok(CallOutcome::Value(JsValue::String(
                        this_value.to_js_string(),
                    )));
                }
                return Ok(CallOutcome::Value(this_value));
            }
            BuiltinFunction::Math(method) => {
                if arguments.iter().any(|value| {
                    matches!(value, JsValue::Symbol(_)) || self.bigint_value(value).is_some()
                }) {
                    return Err(JsError::type_error(
                        "cannot convert Symbol or BigInt to number",
                    ));
                }
                return Ok(CallOutcome::Value(apply_math_builtin(method, &arguments)));
            }
            BuiltinFunction::ImageConstructor => {
                let Some(document) = self.dom_document else {
                    return Err(JsError::type_error("Image requires a document"));
                };
                // Validate arguments before allocating a staged DOM node.
                let mut dimensions = Vec::new();
                for (index, attribute) in [(0, "width"), (1, "height")] {
                    if let Some(dimension) = arguments.get(index) {
                        let n = dimension.to_number();
                        if !n.is_finite() || n < 0.0 || n > 8192.0 {
                            return Err(JsError::type_error("invalid Image dimensions"));
                        }
                        dimensions.push((attribute, (n as u32).to_string()));
                    }
                }
                let created = self.call_builtin(
                    BuiltinFunction::DomCreateElement,
                    JsValue::Object(document),
                    vec![JsValue::String("img".into())],
                )?;
                let CallOutcome::Value(JsValue::Object(image)) = created else {
                    unreachable!("createElement(img) produces a DOM image");
                };
                let ObjectKind::DomElement(node) = self.object(image)?.kind else {
                    unreachable!("createElement(img) produces a DOM element");
                };
                for (attribute, value) in dimensions {
                    self.stage_dom_attribute(node, attribute, value)?;
                }
                return Ok(CallOutcome::Value(JsValue::Object(image)));
            }
            BuiltinFunction::PerformanceNow => {
                let JsValue::Object(receiver) = this_value else {
                    return Err(JsError::type_error("illegal performance.now invocation"));
                };
                if self.object(receiver)?.kind != ObjectKind::Performance {
                    return Err(JsError::type_error("illegal performance.now invocation"));
                }
                return Ok(CallOutcome::Value(JsValue::Number(
                    self.performance_origin.elapsed().as_secs_f64() * 1000.0,
                )));
            }
            BuiltinFunction::ObjectPrototypeValueOf => {
                return Ok(CallOutcome::Value(this_value));
            }
            BuiltinFunction::ObjectPrototypeToString => {
                let tag = if matches!(this_value, JsValue::BigInt(_))
                    || matches!(this_value, JsValue::Object(id) if matches!(self.boxed_values.get(&id), Some(JsValue::BigInt(_))))
                {
                    "BigInt"
                } else if let JsValue::Object(id) = this_value {
                    if self.object(id)?.kind == ObjectKind::Array {
                        "Array"
                    } else {
                        "Object"
                    }
                } else {
                    "Object"
                };
                return Ok(CallOutcome::Value(JsValue::String(format!(
                    "[object {tag}]"
                ))));
            }
            BuiltinFunction::BoxedPrimitiveValueOf(class)
            | BuiltinFunction::BoxedPrimitiveToString(class) => {
                let primitive = match this_value {
                    JsValue::Object(id) => self
                        .boxed_values
                        .get(&id)
                        .cloned()
                        .unwrap_or(JsValue::Undefined),
                    v => v,
                };
                if !matches!(
                    (class, &primitive),
                    ("String", JsValue::String(_) | JsValue::Utf16(_))
                        | ("Number", JsValue::Number(_))
                        | ("BigInt", JsValue::BigInt(_))
                        | ("Boolean", JsValue::Boolean(_))
                ) {
                    return Err(JsError::type_error("incompatible primitive receiver"));
                }
                let value = if matches!(builtin, BuiltinFunction::BoxedPrimitiveValueOf(_)) {
                    primitive
                } else if let JsValue::BigInt(value) = primitive {
                    return self.bigint_string(value, arguments.first());
                } else {
                    JsValue::String(primitive.to_js_string())
                };
                return Ok(CallOutcome::Value(value));
            }
            BuiltinFunction::RegExpConstructor => {
                let previous = if let Some(JsValue::Object(id)) = arguments.first() {
                    if self.object(*id)?.kind == ObjectKind::RegExp {
                        Some((
                            self.get_object_property(*id, "source")?.to_js_string(),
                            self.get_object_property(*id, "flags")?.to_js_string(),
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                };
                let pattern = if let Some((source, _)) = &previous {
                    source.clone()
                } else {
                    match arguments.first() {
                        None | Some(JsValue::Undefined) => String::new(),
                        Some(value) => value.to_js_string(),
                    }
                };
                let flags = match arguments.get(1) {
                    None | Some(JsValue::Undefined) => {
                        previous.map_or_else(String::new, |(_, flags)| flags)
                    }
                    Some(value) => value.to_js_string(),
                };
                let id = self.allocate_regexp_object(&pattern, &flags)?;
                return Ok(CallOutcome::Value(JsValue::Object(id)));
            }
            BuiltinFunction::RegExpTest | BuiltinFunction::RegExpExec => {
                let JsValue::Object(id) = this_value else {
                    return Err(JsError::type_error("RegExp method requires a RegExp"));
                };
                if self.object(id)?.kind != ObjectKind::RegExp {
                    return Err(JsError::type_error("RegExp method requires a RegExp"));
                }
                let source = self.get_object_property(id, "source")?.to_js_string();
                let flags = self.get_object_property(id, "flags")?.to_js_string();
                let regex = build_js_regex(&source, &flags)?;
                let input = arguments
                    .first()
                    .map_or_else(|| "undefined".to_owned(), JsValue::to_js_string);
                if input.len() > 65536 {
                    return Err(JsError::execution_limit("RegExp input budget exceeded"));
                }
                let sticky = flags.contains('y');
                let stateful = flags.contains('g') || sticky;
                let start = if stateful {
                    js_utf16_to_byte(
                        &input,
                        self.get_object_property(id, "lastIndex")?
                            .to_number()
                            .max(0.0) as usize,
                    )
                    .unwrap_or(input.len().saturating_add(1))
                } else {
                    0
                };
                let found = if start <= input.len() && input.is_char_boundary(start) {
                    regex
                        .at(&input, start)
                        .filter(|caps| !sticky || caps.start == start)
                } else {
                    None
                };
                if stateful {
                    let next = found
                        .as_ref()
                        .map_or(0, |m| js_byte_to_utf16(&input, m.end));
                    self.object_mut(id)?
                        .properties
                        .insert("lastIndex".into(), JsValue::Number(next as f64));
                }
                if builtin == BuiltinFunction::RegExpTest {
                    return Ok(CallOutcome::Value(JsValue::Boolean(found.is_some())));
                }
                let Some(caps) = found else {
                    return Ok(CallOutcome::Value(JsValue::Null));
                };
                let result = self.js_array_from_values(caps.values())?;
                if let JsValue::Object(array) = result {
                    let index = js_byte_to_utf16(&input, caps.start);
                    self.object_mut(array)?
                        .properties
                        .insert("index".into(), JsValue::Number(index as f64));
                    self.object_mut(array)?
                        .properties
                        .insert("input".into(), JsValue::String(input));
                }
                return Ok(CallOutcome::Value(result));
            }
            BuiltinFunction::StringReplace
            | BuiltinFunction::StringMatch
            | BuiltinFunction::StringSplit => {
                let receiver = match &this_value {
                    JsValue::Object(id) => self.boxed_values.get(id).cloned().unwrap_or(this_value),
                    _ => this_value,
                };
                if matches!(receiver, JsValue::Null | JsValue::Undefined) {
                    return Err(JsError::type_error(
                        "String method called on null or undefined",
                    ));
                }
                let input = receiver.to_js_string();
                if input.len() > 65536 {
                    return Err(JsError::execution_limit(
                        "String RegExp input budget exceeded",
                    ));
                }
                let pattern = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                let regexp = if let JsValue::Object(id) = &pattern {
                    self.object(*id)?.kind == ObjectKind::RegExp
                } else {
                    false
                };
                let (pattern_text, flags) = if let JsValue::Object(id) = &pattern
                    && regexp
                {
                    (
                        self.get_object_property(*id, "source")?.to_js_string(),
                        self.get_object_property(*id, "flags")?.to_js_string(),
                    )
                } else {
                    (pattern.to_js_string(), String::new())
                };
                if builtin == BuiltinFunction::StringReplace && !regexp {
                    let replacement = arguments
                        .get(1)
                        .map_or_else(|| "undefined".to_owned(), JsValue::to_js_string);
                    let result = input.replacen(&pattern_text, &replacement, 1);
                    return Ok(CallOutcome::Value(JsValue::String(result)));
                }
                if builtin == BuiltinFunction::StringSplit && !regexp {
                    let chunks: Vec<String> = if arguments.is_empty() {
                        vec![input.clone()]
                    } else if pattern_text.is_empty() {
                        input.chars().take(257).map(|ch| ch.to_string()).collect()
                    } else {
                        input
                            .split(&pattern_text)
                            .take(257)
                            .map(str::to_owned)
                            .collect()
                    };
                    if chunks.len() > 256 {
                        return Err(JsError::execution_limit(
                            "String.split result budget exceeded",
                        ));
                    }
                    return Ok(CallOutcome::Value(self.js_array_from_values(
                        chunks.into_iter().map(JsValue::String).collect(),
                    )?));
                }
                let regex = build_js_regex(&pattern_text, &flags)?;
                let replacement = if builtin == BuiltinFunction::StringReplace {
                    arguments
                        .get(1)
                        .map_or_else(|| "undefined".to_owned(), JsValue::to_js_string)
                } else {
                    String::new()
                };
                let mut values =
                    regex.strings(builtin, &input, flags.contains('g'), &replacement)?;
                if builtin == BuiltinFunction::StringReplace {
                    return Ok(CallOutcome::Value(
                        values.pop().expect("replacement generated"),
                    ));
                }
                if builtin == BuiltinFunction::StringMatch && values.is_empty() {
                    return Ok(CallOutcome::Value(JsValue::Null));
                }
                return Ok(CallOutcome::Value(self.js_array_from_values(values)?));
            }
            BuiltinFunction::StringIndexOf | BuiltinFunction::StringIncludes => {
                let primitive = match &this_value {
                    JsValue::Object(id) => self
                        .boxed_values
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| this_value.clone()),
                    JsValue::Null | JsValue::Undefined => {
                        return Err(JsError::type_error(
                            "String search requires a non-null receiver",
                        ));
                    }
                    _ => this_value.clone(),
                };
                let text = primitive.to_js_string();
                let needle = arguments
                    .first()
                    .map_or_else(|| "undefined".to_owned(), JsValue::to_js_string);
                if text.len() > 65536 || needle.len() > 8192 {
                    return Err(JsError::execution_limit(
                        "String search input budget exceeded",
                    ));
                }
                let haystack = text.encode_utf16().collect::<Vec<_>>();
                let sought = needle.encode_utf16().collect::<Vec<_>>();
                let position = arguments.get(1).map_or(0.0, JsValue::to_number);
                let position = if position.is_nan() || position < 0.0 {
                    0
                } else {
                    (position.trunc() as usize).min(haystack.len())
                };
                let index = if sought.is_empty() {
                    Some(position)
                } else {
                    haystack.get(position..).and_then(|remaining| {
                        remaining
                            .windows(sought.len())
                            .position(|window| window == sought)
                            .map(|index| position + index)
                    })
                };
                return Ok(CallOutcome::Value(
                    if builtin == BuiltinFunction::StringIndexOf {
                        JsValue::Number(index.map_or(-1.0, |value| value as f64))
                    } else {
                        JsValue::Boolean(index.is_some())
                    },
                ));
            }
            BuiltinFunction::StringCharAt => {
                let primitive = match &this_value {
                    JsValue::String(text) => JsValue::String(text.clone()),
                    JsValue::Object(id) => self
                        .boxed_values
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| this_value.clone()),
                    JsValue::Null | JsValue::Undefined => {
                        return Err(JsError::type_error(
                            "String.prototype.charAt receiver is null or undefined",
                        ));
                    }
                    _ => this_value.clone(),
                };
                let units = primitive.units();
                let index = arguments.first().map(JsValue::to_number).unwrap_or(0.0);
                let index = if index.is_nan() { 0.0 } else { index.trunc() };
                if index < 0.0 || index >= units.len() as f64 {
                    return Ok(CallOutcome::Value(JsValue::String(String::new())));
                }
                return Ok(CallOutcome::Value(JsValue::from_units(vec![
                    units[index as usize],
                ])));
            }
            BuiltinFunction::ArrayShift | BuiltinFunction::ArrayUnshift => {
                let JsValue::Object(id) = this_value else {
                    return Err(JsError::type_error("Array shift/unshift requires an array"));
                };
                if self.object(id)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error("Array shift/unshift requires an array"));
                }
                let length = self.array_length(id)?;
                if builtin == BuiltinFunction::ArrayShift {
                    if length == 0 {
                        return Ok(CallOutcome::Value(JsValue::Undefined));
                    }
                    let first = self.get_object_property(id, "0")?;
                    for index in 1..length {
                        let from = index.to_string();
                        let into = (index - 1).to_string();
                        if self.has_property(id, &from)? {
                            let value = self.get_object_property(id, &from)?;
                            self.object_mut(id)?.properties.insert(into, value);
                        } else {
                            self.object_mut(id)?.properties.remove(&into);
                        }
                    }
                    self.object_mut(id)?
                        .properties
                        .remove(&(length - 1).to_string());
                    self.object_mut(id)?
                        .properties
                        .insert("length".into(), JsValue::Number((length - 1) as f64));
                    return Ok(CallOutcome::Value(first));
                }
                let count = arguments.len();
                let new_length = length
                    .checked_add(count)
                    .ok_or_else(|| JsError::execution_limit("array length overflow"))?;
                if new_length > 4096 {
                    return Err(JsError::execution_limit("Array.unshift capacity exceeded"));
                }
                for index in (0..length).rev() {
                    let from = index.to_string();
                    let to = (index + count).to_string();
                    if self.has_property(id, &from)? {
                        let value = self.get_object_property(id, &from)?;
                        self.object_mut(id)?.properties.insert(to, value);
                    } else {
                        self.object_mut(id)?.properties.remove(&to);
                    }
                }
                for (index, value) in arguments.into_iter().enumerate() {
                    self.object_mut(id)?
                        .properties
                        .insert(index.to_string(), value);
                }
                self.object_mut(id)?
                    .properties
                    .insert("length".into(), JsValue::Number(new_length as f64));
                return Ok(CallOutcome::Value(JsValue::Number(new_length as f64)));
            }
            BuiltinFunction::ArrayIncludes
            | BuiltinFunction::ArrayIndexOf
            | BuiltinFunction::ArraySlice
            | BuiltinFunction::ArraySplice => {
                let id = match this_value {
                    JsValue::Object(id) if self.object(id)?.kind == ObjectKind::Array => id,
                    _ => return Err(JsError::type_error("array method requires an array")),
                };
                let length = self.array_length(id)?;
                let relative_index = |arg: Option<&JsValue>, default| {
                    let Some(value) = arg.filter(|v| !matches!(v, JsValue::Undefined)) else {
                        return Ok(default);
                    };
                    if matches!(value, JsValue::Symbol(_)) {
                        return Err(JsError::type_error("cannot convert Symbol to number"));
                    }
                    let index = value.to_number().trunc();
                    Ok(if index < 0.0 {
                        (length as f64 + index).max(0.0) as usize
                    } else {
                        index.clamp(0.0, length as f64) as usize
                    })
                };
                let splice = builtin == BuiltinFunction::ArraySplice;
                if splice || builtin == BuiltinFunction::ArraySlice {
                    let start = relative_index(arguments.first(), 0)?;
                    let end = if splice {
                        let deleted = match arguments.as_slice() {
                            [] => 0,
                            [_] => length - start,
                            [_, JsValue::Symbol(_), ..] => {
                                return Err(JsError::type_error("cannot convert Symbol to number"));
                            }
                            [_, count, ..] => {
                                (count.to_number().trunc() as usize).min(length - start)
                            }
                        };
                        if arguments.len().saturating_sub(2) > 4096 - (length - deleted) {
                            return Err(JsError::execution_limit("Array.splice capacity exceeded"));
                        }
                        start + deleted
                    } else {
                        relative_index(arguments.get(1), length)?
                    };
                    let mut props = HashMap::new();
                    for index in start..end {
                        let key = index.to_string();
                        if self.has_property(id, &key)? {
                            let value = self.get_property(&this_value, &key)?;
                            props.insert((index - start).to_string(), value);
                        }
                    }
                    props.insert(
                        "length".into(),
                        JsValue::Number(end.saturating_sub(start) as f64),
                    );
                    let copy =
                        self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)?;
                    if splice {
                        self.splice_array(id, length, start, end, arguments.into_iter().skip(2))?;
                    }
                    return Ok(CallOutcome::Value(JsValue::Object(copy)));
                }
                let index_of = builtin == BuiltinFunction::ArrayIndexOf;
                let needle = arguments.first().cloned().unwrap_or(JsValue::Undefined);
                let start = if length == 0 {
                    0
                } else {
                    relative_index(arguments.get(1), 0)?
                };
                for index in start..length {
                    let key = index.to_string();
                    // indexOf skips holes and uses strict equality. includes
                    // reads every index and treats NaN as equal to NaN.
                    if index_of && !self.has_property(id, &key)? {
                        continue;
                    }
                    let value = self.get_property(&this_value, &key)?;
                    let same = strict_equal(&value, &needle)
                        || !index_of
                            && matches!((&value, &needle),
                            (JsValue::Number(a), JsValue::Number(b)) if a.is_nan() && b.is_nan());
                    if same {
                        return Ok(CallOutcome::Value(if index_of {
                            JsValue::Number(index as f64)
                        } else {
                            JsValue::Boolean(true)
                        }));
                    }
                }
                return Ok(CallOutcome::Value(if index_of {
                    JsValue::Number(-1.0)
                } else {
                    JsValue::Boolean(false)
                }));
            }
            BuiltinFunction::ArrayPush => {
                let JsValue::Object(id) = this_value else {
                    return Err(JsError::type_error("Array.push receiver must be an array"));
                };
                if self.object(id)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error("Array.push receiver must be an array"));
                }
                let length = self.array_length(id)?;
                let next = length
                    .checked_add(arguments.len())
                    .ok_or_else(|| JsError::execution_limit("array size overflow"))?;
                if next > 4096 {
                    return Err(JsError::execution_limit("Array.push capacity exceeded"));
                }
                for (index, value) in arguments.into_iter().enumerate() {
                    self.object_mut(id)?
                        .properties
                        .insert((length + index).to_string(), value);
                }
                self.object_mut(id)?
                    .properties
                    .insert("length".into(), JsValue::Number(next as f64));
                return Ok(CallOutcome::Value(JsValue::Number(next as f64)));
            }
            BuiltinFunction::ArrayPop => {
                let JsValue::Object(id) = this_value else {
                    return Err(JsError::type_error("Array.pop receiver must be an array"));
                };
                if self.object(id)?.kind != ObjectKind::Array {
                    return Err(JsError::type_error("Array.pop receiver must be an array"));
                }
                let length = self.array_length(id)?;
                if length == 0 {
                    return Ok(CallOutcome::Value(JsValue::Undefined));
                }
                let key = (length - 1).to_string();
                let value = self.get_object_property(id, &key)?;
                self.object_mut(id)?.properties.remove(&key);
                self.object_mut(id)?
                    .properties
                    .insert("length".into(), JsValue::Number((length - 1) as f64));
                return Ok(CallOutcome::Value(value));
            }
            BuiltinFunction::BooleanConstructor => {
                return Ok(CallOutcome::Value(JsValue::Boolean(
                    arguments.first().is_some_and(JsValue::is_truthy),
                )));
            }
            BuiltinFunction::NumberConstructor => {
                if let Some(n) = arguments.first().and_then(|value| self.bigint_value(value)) {
                    return Ok(CallOutcome::Value(JsValue::Number(n as f64)));
                }
                if arguments
                    .first()
                    .is_some_and(|value| matches!(value, JsValue::Symbol(_)))
                {
                    return Err(JsError::type_error("cannot convert Symbol to number"));
                }
                return Ok(CallOutcome::Value(JsValue::Number(
                    arguments.first().map(JsValue::to_number).unwrap_or(0.0),
                )));
            }
            BuiltinFunction::StringConstructor => {
                if let Some(n) = arguments.first().and_then(|value| self.bigint_value(value)) {
                    return Ok(CallOutcome::Value(JsValue::String(n.to_string())));
                }
                if let Some(value @ JsValue::Object(id)) = arguments.first()
                    && (self.object(*id)?.kind == ObjectKind::Url
                        || self.url_params.contains_key(id))
                {
                    return Ok(CallOutcome::Value(JsValue::String(self.url_text(value)?)));
                }
                return Ok(CallOutcome::Value(JsValue::String(
                    arguments
                        .first()
                        .map(JsValue::to_js_string)
                        .unwrap_or_default(),
                )));
            }
            BuiltinFunction::IsNaN | BuiltinFunction::IsFinite
                if arguments
                    .first()
                    .and_then(|value| self.bigint_value(value))
                    .is_some() =>
            {
                return Err(JsError::type_error("cannot convert BigInt to number"));
            }
            BuiltinFunction::IsNaN => {
                return Ok(CallOutcome::Value(JsValue::Boolean(
                    arguments
                        .first()
                        .unwrap_or(&JsValue::Undefined)
                        .to_number()
                        .is_nan(),
                )));
            }
            BuiltinFunction::IsFinite => {
                return Ok(CallOutcome::Value(JsValue::Boolean(
                    arguments
                        .first()
                        .unwrap_or(&JsValue::Undefined)
                        .to_number()
                        .is_finite(),
                )));
            }
            BuiltinFunction::ArrayIsArray => {
                let is_array = match arguments.first() {
                    Some(JsValue::Object(id)) => self.array_target(*id)?.is_some(),
                    _ => false,
                };
                return Ok(CallOutcome::Value(JsValue::Boolean(is_array)));
            }
            BuiltinFunction::ArrayOf => {
                if arguments.len() > 4096 {
                    return Err(JsError::execution_limit("Array.of length budget exceeded"));
                }
                let mut props = HashMap::new();
                for (index, value) in arguments.iter().enumerate() {
                    props.insert(index.to_string(), value.clone());
                }
                props.insert("length".into(), JsValue::Number(arguments.len() as f64));
                let id =
                    self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)?;
                return Ok(CallOutcome::Value(JsValue::Object(id)));
            }
            BuiltinFunction::NumberIsNaN => {
                return Ok(CallOutcome::Value(JsValue::Boolean(matches!(
                    arguments.first(), Some(JsValue::Number(value)) if value.is_nan()
                ))));
            }
            BuiltinFunction::NumberIsFinite => {
                return Ok(CallOutcome::Value(JsValue::Boolean(matches!(
                    arguments.first(), Some(JsValue::Number(value)) if value.is_finite()
                ))));
            }
            BuiltinFunction::ObjectCreate => {
                let prototype = match arguments.first() {
                    Some(JsValue::Object(id)) => {
                        self.object(*id)?;
                        Some(*id)
                    }
                    Some(JsValue::Null) => None,
                    _ => {
                        return Err(JsError::type_error(
                            "Object.create prototype must be an object or null",
                        ));
                    }
                };
                if arguments
                    .get(1)
                    .is_some_and(|value| !matches!(value, JsValue::Undefined))
                {
                    return Err(JsError::type_error(
                        "Object.create property descriptors are not implemented",
                    ));
                }
                let id = self.allocate_object(ObjectKind::Ordinary, prototype, HashMap::new())?;
                return Ok(CallOutcome::Value(JsValue::Object(id)));
            }
            BuiltinFunction::ObjectDefineProperty => {
                return self
                    .define_property_builtin(&arguments)
                    .map(CallOutcome::Value);
            }
            BuiltinFunction::ObjectHasOwn | BuiltinFunction::ObjectHasOwnProperty => {
                let mut args = arguments.into_iter();
                let receiver = if builtin == BuiltinFunction::ObjectHasOwn {
                    args.next().unwrap_or(JsValue::Undefined)
                } else {
                    this_value
                };
                let property = args.next().unwrap_or(JsValue::Undefined);
                let present = self.has_own_property(&receiver, property)?;
                return Ok(CallOutcome::Value(JsValue::Boolean(present)));
            }
            BuiltinFunction::ObjectGetOwnPropertyDescriptor => {
                let Some(JsValue::Object(id)) = arguments.first() else {
                    return Err(JsError::type_error(
                        "Object.getOwnPropertyDescriptor needs an object",
                    ));
                };
                let property = arguments.get(1).cloned().unwrap_or(JsValue::Undefined);
                let key = to_property_key(property.clone());
                let own = self.object(*id)?;
                let entry = if let JsValue::Symbol(symbol) = &property {
                    own.symbol_properties
                        .as_ref()
                        .and_then(|map| map.get(&symbol.id))
                        .cloned()
                } else {
                    own.properties.get(&key).cloned()
                };
                let Some(value) = entry else {
                    return Ok(CallOutcome::Value(JsValue::Undefined));
                };
                let prop_key = match &property {
                    JsValue::Symbol(symbol) => PropertyKey::Symbol(symbol.id),
                    _ => PropertyKey::Name(key.clone()),
                };
                let flags = self.own_property_attributes(*id, &prop_key)?;
                let mut fields = HashMap::from([
                    ("enumerable".into(), JsValue::Boolean(flags.enumerable)),
                    ("configurable".into(), JsValue::Boolean(flags.configurable)),
                ]);
                if let JsValue::Object(descriptor_id) = &value
                    && self.object(*descriptor_id)?.kind == ObjectKind::AccessorDescriptor
                {
                    let descriptor = self.object(*descriptor_id)?;
                    fields.insert(
                        "get".into(),
                        descriptor
                            .properties
                            .get("get")
                            .cloned()
                            .unwrap_or(JsValue::Undefined),
                    );
                    fields.insert(
                        "set".into(),
                        descriptor
                            .properties
                            .get("set")
                            .cloned()
                            .unwrap_or(JsValue::Undefined),
                    );
                } else {
                    fields.insert("value".into(), value);
                    fields.insert("writable".into(), JsValue::Boolean(flags.writable));
                }
                let descriptor = self.allocate_object(
                    ObjectKind::Ordinary,
                    Some(self.object_prototype),
                    fields,
                )?;
                return Ok(CallOutcome::Value(JsValue::Object(descriptor)));
            }
            BuiltinFunction::ObjectIs => {
                let first = arguments.first().unwrap_or(&JsValue::Undefined);
                let second = arguments.get(1).unwrap_or(&JsValue::Undefined);
                let equal = match (first, second) {
                    (JsValue::Number(a), JsValue::Number(b)) => {
                        (a.is_nan() && b.is_nan())
                            || a.to_bits() == b.to_bits()
                            || (*a != 0.0 && *b != 0.0 && a == b)
                    }
                    _ => strict_equal(first, second),
                };
                return Ok(CallOutcome::Value(JsValue::Boolean(equal)));
            }
            BuiltinFunction::ObjectConstructor => {
                if let Some(JsValue::Object(id)) = arguments.first() {
                    return Ok(CallOutcome::Value(JsValue::Object(*id)));
                }
                if let Some(
                    value @ (JsValue::Boolean(_)
                    | JsValue::Number(_)
                    | JsValue::String(_)
                    | JsValue::Utf16(_)
                    | JsValue::BigInt(_)),
                ) = arguments.first()
                {
                    let class = match value {
                        JsValue::Boolean(_) => "Boolean",
                        JsValue::Number(_) => "Number",
                        JsValue::BigInt(_) => "BigInt",
                        _ => "String",
                    };
                    return Ok(CallOutcome::Value(
                        self.box_primitive(value.clone(), class)?,
                    ));
                }
                let id = self.allocate_object(
                    ObjectKind::Ordinary,
                    Some(self.object_prototype),
                    HashMap::new(),
                )?;
                return Ok(CallOutcome::Value(JsValue::Object(id)));
            }
            BuiltinFunction::ArrayConstructor => {
                let mut props = HashMap::new();
                let length = if arguments.len() == 1 {
                    match &arguments[0] {
                        JsValue::Number(n) => {
                            if !n.is_finite()
                                || *n < 0.0
                                || n.fract() != 0.0
                                || *n > u32::MAX as f64
                            {
                                return Err(JsError::type_error("invalid array length"));
                            }
                            *n
                        }
                        value => {
                            props.insert("0".into(), value.clone());
                            1.0
                        }
                    }
                } else {
                    for (index, value) in arguments.iter().enumerate() {
                        props.insert(index.to_string(), value.clone());
                    }
                    arguments.len() as f64
                };
                // Protect bounded memory and Promise array-like iteration.
                if length > 4096.0 {
                    return Err(JsError::execution_limit("Array length budget exceeded"));
                }
                props.insert("length".into(), JsValue::Number(length));
                let id =
                    self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)?;
                return Ok(CallOutcome::Value(JsValue::Object(id)));
            }
            _ => {}
        }
        if builtin == BuiltinFunction::OpFetchText {
            let url = arguments
                .first()
                .map(JsValue::to_js_string)
                .unwrap_or_default();
            if url.is_empty() || url.len() > 2048 || url.chars().any(char::is_control) {
                return Err(JsError::type_error("invalid opFetchText URL"));
            }
            let Some(JsValue::Object(callback)) = arguments.get(1) else {
                return Err(JsError::type_error("opFetchText callback must be callable"));
            };
            if self.object(*callback)?.function.is_none() {
                return Err(JsError::type_error("opFetchText callback must be callable"));
            }
            let include_http_errors = matches!(arguments.get(2), Some(JsValue::Boolean(true)));
            let request_headers = if let Some(value) = arguments.get(3) {
                self.allowed_request_headers(value)?
            } else {
                Vec::new()
            };
            let reject_redirect = matches!(arguments.get(4), Some(JsValue::Boolean(true)));
            let signal = match arguments.get(5) {
                None | Some(JsValue::Undefined | JsValue::Null) => None,
                Some(JsValue::Object(id)) if self.object(*id)?.kind == ObjectKind::AbortSignal => {
                    Some(*id)
                }
                _ => return Err(JsError::type_error("fetch signal must be AbortSignal")),
            };
            if signal.is_some_and(|id| {
                self.object(id).ok().is_some_and(|object| {
                    object
                        .properties
                        .get("aborted")
                        .is_some_and(JsValue::is_truthy)
                })
            }) {
                return Ok(CallOutcome::Value(JsValue::Number(0.0)));
            }
            if self.text_callbacks.len() >= MAX_PENDING_TEXT_REQUESTS
                || self.next_text_request_id > MAX_TOTAL_TEXT_REQUESTS
            {
                return Err(JsError::execution_limit("network task budget exceeded"));
            }
            let id = self.next_text_request_id;
            self.next_text_request_id += 1;
            self.text_callbacks.insert(id, JsValue::Object(*callback));
            if let Some(signal) = signal {
                self.text_request_signals.insert(id, signal);
            }
            self.text_requests.push_back(TextRequest {
                id,
                url,
                include_http_errors,
                request_headers,
                reject_redirect,
            });
            return Ok(CallOutcome::Value(JsValue::Number(f64::from(id))));
        }
        if builtin == BuiltinFunction::HeadersConstructor {
            let values = self.read_headers_init(arguments.first())?;
            let id = self.make_headers(values)?;
            return Ok(CallOutcome::Value(JsValue::Object(id)));
        }
        if matches!(
            builtin,
            BuiltinFunction::HeadersGet
                | BuiltinFunction::HeadersHas
                | BuiltinFunction::HeadersSet
                | BuiltinFunction::HeadersAppend
                | BuiltinFunction::HeadersDelete
        ) {
            let JsValue::Object(id) = this_value else {
                return Err(JsError::type_error("Headers receiver must be Headers"));
            };
            if self.object(id)?.kind != ObjectKind::Headers {
                return Err(JsError::type_error("Headers receiver must be Headers"));
            }
            let name = Self::header_name(arguments.first().unwrap_or(&JsValue::Undefined))?;
            if matches!(
                builtin,
                BuiltinFunction::HeadersGet | BuiltinFunction::HeadersHas
            ) {
                let value = self.header_values.get(&id).and_then(|v| v.get(&name));
                return Ok(CallOutcome::Value(
                    if builtin == BuiltinFunction::HeadersHas {
                        JsValue::Boolean(value.is_some())
                    } else {
                        value
                            .map(|v| JsValue::String(v.clone()))
                            .unwrap_or(JsValue::Null)
                    },
                ));
            }
            if builtin == BuiltinFunction::HeadersDelete {
                if let Some(v) = self.header_values.get_mut(&id) {
                    v.remove(&name);
                }
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let value = Self::header_value(arguments.get(1).unwrap_or(&JsValue::Undefined))?;
            let mut updated = self.header_values.get(&id).cloned().unwrap_or_default();
            if builtin == BuiltinFunction::HeadersAppend {
                let existing = updated.entry(name).or_default();
                if !existing.is_empty() {
                    existing.push_str(", ");
                }
                existing.push_str(&value);
            } else {
                updated.insert(name, value);
            }
            Self::check_header_budget(&updated)?;
            self.header_values.insert(id, updated);
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if matches!(
            builtin,
            BuiltinFunction::SetTimeout
                | BuiltinFunction::RequestAnimationFrame
                | BuiltinFunction::CancelAnimationFrame
                | BuiltinFunction::ClearTimeout
                | BuiltinFunction::SetInterval
                | BuiltinFunction::ClearInterval
                | BuiltinFunction::QueueMicrotask
        ) {
            if matches!(
                builtin,
                BuiltinFunction::ClearTimeout
                    | BuiltinFunction::ClearInterval
                    | BuiltinFunction::CancelAnimationFrame
            ) {
                let id = arguments
                    .first()
                    .map(JsValue::to_number)
                    .unwrap_or(f64::NAN);
                if id.is_finite() && id >= 1.0 && id <= f64::from(u32::MAX) {
                    let frame = builtin == BuiltinFunction::CancelAnimationFrame;
                    self.timers.retain(|timer| {
                        (timer.kind == TimerKind::AnimationFrame) != frame
                            || f64::from(timer.id) != id
                    });
                }
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let callback = match arguments.first() {
                Some(JsValue::Object(id)) if self.object(*id)?.function.is_some() => *id,
                _ => return Err(JsError::type_error("scheduled callback must be callable")),
            };
            if matches!(builtin, BuiltinFunction::QueueMicrotask) {
                if self.microtasks.len() >= MAX_PENDING_MICROTASKS
                    || self.microtasks_scheduled >= MAX_TOTAL_MICROTASKS
                {
                    return Err(JsError::execution_limit("microtask budget exceeded"));
                }
                self.microtasks_scheduled += 1;
                self.microtasks.push_back(JsValue::Object(callback));
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            if self.timers.len() >= MAX_PENDING_TIMERS || self.next_timer_id > MAX_TOTAL_TIMERS {
                return Err(JsError::execution_limit("timer budget exceeded"));
            }
            let now = Instant::now();
            let (due, kind, arguments) = if builtin == BuiltinFunction::RequestAnimationFrame {
                let due = self
                    .timers
                    .iter()
                    .find(|timer| timer.kind == TimerKind::AnimationFrame && timer.due > now)
                    .map_or(now + FRAME_INTERVAL, |timer| timer.due);
                (due, TimerKind::AnimationFrame, Vec::new())
            } else {
                let raw_delay = arguments.get(1).map(JsValue::to_number).unwrap_or(0.0);
                let delay_ms = if raw_delay.is_nan() || raw_delay <= 0.0 {
                    0
                } else {
                    raw_delay.min(MAX_TIMER_DELAY_MS as f64) as u64
                };
                let (delay, kind) = if builtin == BuiltinFunction::SetInterval {
                    let period = Duration::from_millis(delay_ms.max(MIN_INTERVAL_DELAY_MS));
                    (period, TimerKind::Interval(period))
                } else {
                    (Duration::from_millis(delay_ms), TimerKind::Timeout)
                };
                (now + delay, kind, arguments.into_iter().skip(2).collect())
            };
            let id = self.next_timer_id;
            self.next_timer_id += 1;
            self.timers.push(PendingTimer {
                id,
                due,
                callback: JsValue::Object(callback),
                arguments,
                kind,
            });
            return Ok(CallOutcome::Value(JsValue::Number(f64::from(id))));
        }
        if builtin == BuiltinFunction::EventComposedPath {
            let JsValue::Object(event) = this_value else {
                return Err(JsError::type_error(
                    "composedPath requires an Event receiver",
                ));
            };
            let valid_event = self.object(event)?.kind == ObjectKind::DomEvent
                || self
                    .object(event)?
                    .properties
                    .contains_key("__stopPropagation");
            if !valid_event {
                return Err(JsError::type_error(
                    "composedPath requires an Event receiver",
                ));
            }
            let entries = self.event_paths.get(&event).cloned().unwrap_or_default();
            let mut properties = HashMap::new();
            for (index, target) in entries.iter().enumerate() {
                properties.insert(index.to_string(), JsValue::Object(*target));
            }
            properties.insert("length".into(), JsValue::Number(entries.len() as f64));
            let list =
                self.allocate_object(ObjectKind::Array, Some(self.array_prototype), properties)?;
            return Ok(CallOutcome::Value(JsValue::Object(list)));
        }
        if matches!(
            builtin,
            BuiltinFunction::EventStopPropagation
                | BuiltinFunction::EventStopImmediatePropagation
                | BuiltinFunction::EventPreventDefault
        ) {
            let JsValue::Object(event) = this_value else {
                return Err(JsError::type_error(
                    "event method receiver is not an object",
                ));
            };
            match builtin {
                BuiltinFunction::EventStopPropagation => {
                    self.object_mut(event)?
                        .properties
                        .insert("__stopPropagation".into(), JsValue::Boolean(true));
                }
                BuiltinFunction::EventStopImmediatePropagation => {
                    let properties = &mut self.object_mut(event)?.properties;
                    properties.insert("__stopPropagation".into(), JsValue::Boolean(true));
                    properties.insert("__stopImmediatePropagation".into(), JsValue::Boolean(true));
                }
                BuiltinFunction::EventPreventDefault => {
                    if self
                        .object(event)?
                        .properties
                        .get("cancelable")
                        .is_some_and(JsValue::is_truthy)
                        && !self
                            .object(event)?
                            .properties
                            .get("__passiveListener")
                            .is_some_and(JsValue::is_truthy)
                    {
                        self.object_mut(event)?
                            .properties
                            .insert("defaultPrevented".into(), JsValue::Boolean(true));
                    }
                }
                _ => unreachable!(),
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomExceptionToString {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error(
                    "DOMException.toString receiver invalid",
                ));
            };
            if self.object(receiver)?.kind != ObjectKind::DomException {
                return Err(JsError::type_error(
                    "DOMException.toString receiver invalid",
                ));
            }
            let name = self.get_object_property(receiver, "name")?.to_js_string();
            let message = self
                .get_object_property(receiver, "message")?
                .to_js_string();
            let string = if name.is_empty() {
                message
            } else if message.is_empty() {
                name
            } else {
                format!("{name}: {message}")
            };
            return Ok(CallOutcome::Value(JsValue::String(string)));
        }
        if builtin == BuiltinFunction::DomExceptionConstructor {
            let message = arguments
                .first()
                .map(JsValue::to_js_string)
                .unwrap_or_default();
            let name = arguments
                .get(1)
                .map(JsValue::to_js_string)
                .unwrap_or_else(|| "Error".into());
            let exception = self.new_dom_exception(&message, &name)?;
            return Ok(CallOutcome::Value(JsValue::Object(exception)));
        }
        if builtin == BuiltinFunction::AbortSignalConstructor {
            return Err(JsError::type_error("Illegal constructor: AbortSignal"));
        }
        if builtin == BuiltinFunction::AbortSignalAbortStatic {
            let signal = self.new_abort_signal()?;
            let reason = if let Some(reason) = arguments.first() {
                reason.clone()
            } else {
                JsValue::Object(self.new_dom_exception("This operation was aborted", "AbortError")?)
            };
            self.object_mut(signal)?
                .properties
                .insert("aborted".into(), JsValue::Boolean(true));
            self.object_mut(signal)?
                .properties
                .insert("reason".into(), reason);
            return Ok(CallOutcome::Value(JsValue::Object(signal)));
        }
        if builtin == BuiltinFunction::AbortSignalTimeoutStatic {
            let duration = arguments
                .first()
                .map(JsValue::to_number)
                .unwrap_or(f64::NAN);
            if !duration.is_finite()
                || duration < 0.0
                || duration.fract() != 0.0
                || duration > MAX_TIMER_DELAY_MS as f64
            {
                return Err(JsError::type_error(
                    "AbortSignal.timeout requires an integer 0..60000 milliseconds",
                ));
            }
            if self.abort_deadlines.len() >= 64 {
                return Err(JsError::execution_limit("abort timeout budget exceeded"));
            }
            let signal = self.new_abort_signal()?;
            self.abort_deadlines.push(PendingAbortDeadline {
                signal,
                due: Instant::now() + Duration::from_millis(duration as u64),
            });
            return Ok(CallOutcome::Value(JsValue::Object(signal)));
        }
        if builtin == BuiltinFunction::AbortSignalAnyStatic {
            let Some(JsValue::Object(source)) = arguments.first() else {
                return Err(JsError::type_error(
                    "AbortSignal.any requires an array-like list of AbortSignal objects",
                ));
            };
            let length = self.get_object_property(*source, "length")?.to_number();
            if !length.is_finite() || length < 0.0 || length.fract() != 0.0 || length > 64.0 {
                return Err(JsError::type_error(
                    "AbortSignal.any list length must be 0..64",
                ));
            }
            let mut sources = Vec::new();
            for index in 0..length as usize {
                let JsValue::Object(signal) =
                    self.get_object_property(*source, &index.to_string())?
                else {
                    return Err(JsError::type_error(
                        "AbortSignal.any entries must be AbortSignal",
                    ));
                };
                if self.object(signal)?.kind != ObjectKind::AbortSignal {
                    return Err(JsError::type_error(
                        "AbortSignal.any entries must be AbortSignal",
                    ));
                }
                if !sources.contains(&signal) {
                    sources.push(signal);
                }
            }
            if self.abort_followers.values().map(Vec::len).sum::<usize>() + sources.len() > 256 {
                return Err(JsError::execution_limit(
                    "AbortSignal.any follower budget exceeded",
                ));
            }
            let composite = self.new_abort_signal()?;
            let aborted = sources.iter().find(|&&source| {
                self.object(source).ok().is_some_and(|object| {
                    object
                        .properties
                        .get("aborted")
                        .is_some_and(JsValue::is_truthy)
                })
            });
            if let Some(source) = aborted {
                let reason = self.get_object_property(*source, "reason")?;
                self.object_mut(composite)?
                    .properties
                    .insert("aborted".into(), JsValue::Boolean(true));
                self.object_mut(composite)?
                    .properties
                    .insert("reason".into(), reason);
            } else {
                for source in sources {
                    self.abort_followers
                        .entry(source)
                        .or_default()
                        .push(composite);
                }
            }
            return Ok(CallOutcome::Value(JsValue::Object(composite)));
        }
        if builtin == BuiltinFunction::AbortSignalThrowIfAborted {
            let JsValue::Object(signal) = this_value else {
                return Err(JsError::type_error("throwIfAborted requires AbortSignal"));
            };
            if self.object(signal)?.kind != ObjectKind::AbortSignal {
                return Err(JsError::type_error("throwIfAborted requires AbortSignal"));
            }
            if self
                .object(signal)?
                .properties
                .get("aborted")
                .is_some_and(JsValue::is_truthy)
            {
                let reason = self.get_object_property(signal, "reason")?;
                return Ok(CallOutcome::Thrown(reason));
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::EventTargetConstructor {
            // The original VM passes a fresh receiver to 'new', while
            // unbound function calls receive the global window object.
            if this_value == JsValue::Object(self.global_object) {
                return Err(JsError::type_error("EventTarget constructor requires new"));
            }
            let instance = self.allocate_object(
                ObjectKind::EventTarget,
                Some(self.event_target_prototype),
                HashMap::new(),
            )?;
            return Ok(CallOutcome::Value(JsValue::Object(instance)));
        }
        if builtin == BuiltinFunction::AbortControllerConstructor {
            let signal = self.new_abort_signal()?;
            let abort =
                self.allocate_lifecycle_method("abort", BuiltinFunction::AbortControllerAbort)?;
            let controller = self.allocate_object(
                ObjectKind::AbortController,
                Some(self.object_prototype),
                HashMap::from([
                    ("signal".into(), JsValue::Object(signal)),
                    ("abort".into(), JsValue::Object(abort)),
                ]),
            )?;
            return Ok(CallOutcome::Value(JsValue::Object(controller)));
        }
        if builtin == BuiltinFunction::AbortControllerAbort {
            let JsValue::Object(controller) = this_value else {
                return Err(JsError::type_error(
                    "abort requires AbortController receiver",
                ));
            };
            if self.object(controller)?.kind != ObjectKind::AbortController {
                return Err(JsError::type_error(
                    "abort requires AbortController receiver",
                ));
            }
            let JsValue::Object(signal) = self.get_object_property(controller, "signal")? else {
                return Err(JsError::type_error("AbortController has invalid signal"));
            };
            if self
                .object(signal)?
                .properties
                .get("aborted")
                .is_some_and(JsValue::is_truthy)
            {
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let reason = if let Some(reason) = arguments.first() {
                reason.clone()
            } else {
                JsValue::Object(self.new_dom_exception("This operation was aborted", "AbortError")?)
            };
            self.abort_signal(signal, reason)?;
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::LifecycleDispatchEvent {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("dispatchEvent requires an EventTarget"));
            };
            if !self.is_global_event_target(receiver)? {
                return Err(JsError::type_error("unsupported event target"));
            }
            let Some(JsValue::Object(event)) = arguments.first() else {
                return Err(JsError::type_error("dispatchEvent requires an Event"));
            };
            if self.object(*event)?.kind != ObjectKind::DomEvent {
                return Err(JsError::type_error("dispatchEvent requires an Event"));
            }
            let uncanceled = self.dispatch_global_custom_event(*event, receiver)?;
            return Ok(CallOutcome::Value(JsValue::Boolean(uncanceled)));
        }
        if matches!(
            builtin,
            BuiltinFunction::LifecycleAddEventListener
                | BuiltinFunction::LifecycleRemoveEventListener
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("event target must be an EventTarget"));
            };
            if !self.is_global_event_target(receiver)? {
                return Err(JsError::type_error("unsupported event target"));
            }
            let event = arguments
                .first()
                .map(JsValue::to_js_string)
                .unwrap_or_default();
            if event.len() > 128 {
                return Err(JsError::execution_limit(
                    "lifecycle listener type budget exceeded",
                ));
            }
            let remove = matches!(builtin, BuiltinFunction::LifecycleRemoveEventListener);
            let callback = match arguments.get(1) {
                Some(JsValue::Object(callback)) => *callback,
                None | Some(JsValue::Null | JsValue::Undefined) => {
                    return Ok(CallOutcome::Value(JsValue::Undefined));
                }
                _ if remove => return Ok(CallOutcome::Value(JsValue::Undefined)),
                _ => {
                    return Err(JsError::type_error(
                        "event listener callback must be a function, object or null",
                    ));
                }
            };
            let raw_options = arguments.get(2).cloned().unwrap_or(JsValue::Undefined);
            let capture = if let JsValue::Object(id) = raw_options {
                self.get_object_property(id, "capture")?.is_truthy()
            } else {
                raw_options.is_truthy()
            };
            let options = if !remove {
                if let JsValue::Object(id) = raw_options {
                    DomListenerOptions {
                        once: self.get_object_property(id, "once")?.is_truthy(),
                        passive: self.get_object_property(id, "passive")?.is_truthy(),
                        signal: self.listener_abort_signal(&raw_options)?,
                        registration_id: 0,
                    }
                } else {
                    DomListenerOptions::default()
                }
            } else {
                DomListenerOptions::default()
            };
            if !remove
                && options.signal.is_some_and(|id| {
                    self.object(id).ok().is_some_and(|signal| {
                        signal
                            .properties
                            .get("aborted")
                            .is_some_and(JsValue::is_truthy)
                    })
                })
            {
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let options = if remove {
                options
            } else {
                self.version_listener_options(options)
            };
            let key = (receiver, event, capture);
            let option_key = (receiver, key.1.clone(), capture, callback);
            if remove {
                if let Some(handlers) = self.lifecycle_listeners.get_mut(&key) {
                    handlers.retain(|existing| existing != &JsValue::Object(callback));
                }
                self.lifecycle_listener_options.remove(&option_key);
            } else {
                if self
                    .lifecycle_listeners
                    .values()
                    .map(Vec::len)
                    .sum::<usize>()
                    >= 256
                {
                    return Err(JsError::execution_limit(
                        "lifecycle listener budget exceeded",
                    ));
                }
                let handlers = self.lifecycle_listeners.entry(key).or_default();
                if !handlers.contains(&JsValue::Object(callback)) {
                    handlers.push(JsValue::Object(callback));
                    self.lifecycle_listener_options.insert(option_key, options);
                }
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if let BuiltinFunction::Observer(method) = builtin {
            return self.call_observer(method, this_value, &arguments);
        }
        if builtin == BuiltinFunction::DomCreateFragment {
            if !matches!(this_value, JsValue::Object(id) if Some(id) == self.dom_document) {
                return Err(JsError::type_error(
                    "createDocumentFragment requires a document",
                ));
            }
            return self.create_fragment();
        }
        if matches!(
            builtin,
            BuiltinFunction::DomAppendChild
                | BuiltinFunction::DomInsertBefore
                | BuiltinFunction::DomRemoveChild
                | BuiltinFunction::DomReplaceChild
        ) && (self.fragment_node(&this_value)?.is_some()
            || self
                .fragment_node(arguments.first().unwrap_or(&JsValue::Undefined))?
                .is_some())
        {
            return self.mutate_fragment(builtin, &this_value, &arguments);
        }
        if matches!(builtin, BuiltinFunction::DomGetElementById) {
            let Some(id) = arguments.first().map(JsValue::to_js_string) else {
                return Ok(CallOutcome::Value(JsValue::Null));
            };
            if let Some(root) = self.fragment_node(&this_value)? {
                let found = self.query_descendants(root, "*")?.into_iter().find(|node| {
                    !id.is_empty()
                        && (self.dom_pending_ids.get(node) == Some(&id)
                            || self
                                .dom_attributes
                                .get(node)
                                .and_then(|attrs| attrs.get("id"))
                                == Some(&id))
                });
                let value = match found {
                    Some(node) => JsValue::Object(self.dom_element_object(node)?),
                    None => JsValue::Null,
                };
                return Ok(CallOutcome::Value(value));
            }
            if !matches!(this_value, JsValue::Object(object) if Some(object) == self.dom_document) {
                return Err(JsError::type_error(
                    "getElementById needs a document or fragment",
                ));
            }
            let Some(node) = self.dom_ids.get(&id).copied() else {
                return Ok(CallOutcome::Value(JsValue::Null));
            };
            let element = self.dom_element_object(node)?;
            return Ok(CallOutcome::Value(JsValue::Object(element)));
        }
        if builtin == BuiltinFunction::DomCreateElementNS {
            if !matches!(this_value, JsValue::Object(object) if Some(object) == self.dom_document) {
                return Err(JsError::type_error(
                    "createElementNS requires document receiver",
                ));
            }
            let (qualified_name, namespace) = Self::checked_dom_namespace(&arguments)?;
            let node = self.allocate_virtual_dom_node()?;
            self.dom_tags.insert(node, qualified_name.clone());
            self.dom_namespaces.insert(node, namespace.clone());
            self.dom_operations.push(DomOperation::CreateElementNS {
                node,
                qualified_name,
                namespace_uri: namespace,
            });
            let object = self.dom_element_object(node)?;
            return Ok(CallOutcome::Value(JsValue::Object(object)));
        }
        if builtin == BuiltinFunction::DomCreateElement {
            if !matches!(this_value,JsValue::Object(object) if Some(object)==self.dom_document) {
                return Err(JsError::type_error(
                    "createElement requires document receiver",
                ));
            }
            let tag = Self::checked_html_tag(&arguments)?;
            let virtual_node = self.allocate_virtual_dom_node()?;
            self.dom_tags.insert(virtual_node, tag.clone());
            self.dom_namespaces
                .insert(virtual_node, Some("http://www.w3.org/1999/xhtml".into()));
            self.dom_operations.push(DomOperation::CreateElement {
                node: virtual_node,
                tag,
            });
            let object = self.dom_element_object(virtual_node)?;
            return Ok(CallOutcome::Value(JsValue::Object(object)));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomCreateTextNode | BuiltinFunction::DomCreateComment
        ) {
            if !matches!(this_value,JsValue::Object(object) if Some(object)==self.dom_document) {
                return Err(JsError::type_error(
                    "character data creation requires document receiver",
                ));
            }
            let text = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if text.len() > 64 * 1024 {
                return Err(JsError::execution_limit("character data budget exceeded"));
            }
            let node = self.allocate_virtual_dom_node()?;
            self.dom_text.insert(node, text.clone());
            if builtin == BuiltinFunction::DomCreateComment {
                self.dom_comment_nodes.insert(node);
                self.dom_operations
                    .push(DomOperation::CreateComment { node, data: text });
            } else {
                self.dom_text_nodes.insert(node);
                self.dom_operations
                    .push(DomOperation::CreateText { node, text });
            }
            let object = self.dom_any_node_object(node)?;
            return Ok(CallOutcome::Value(JsValue::Object(object)));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomStyleSetProperty
                | BuiltinFunction::DomStyleGetPropertyValue
                | BuiltinFunction::DomStyleRemoveProperty
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error(
                    "style method requires CSSStyleDeclaration",
                ));
            };
            let ObjectKind::DomStyle(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error(
                    "style method requires CSSStyleDeclaration",
                ));
            };
            let name = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            let name = Self::style_property_name(name.trim());
            if builtin == BuiltinFunction::DomStyleGetPropertyValue {
                let value = self
                    .dom_style_declarations(node)
                    .into_iter()
                    .find(|(key, _)| key == &name)
                    .map_or_else(String::new, |(_, value)| value);
                return Ok(CallOutcome::Value(JsValue::String(value)));
            }
            if builtin == BuiltinFunction::DomStyleRemoveProperty {
                let previous = self.set_dom_style_property(node, &name, None)?;
                return Ok(CallOutcome::Value(JsValue::String(previous)));
            }
            let value = arguments
                .get(1)
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if value.len() > 64 * 1024 {
                return Err(JsError::execution_limit(
                    "CSS property value budget exceeded",
                ));
            }
            self.set_dom_style_property(node, &name, Some(value))?;
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomCreateEvent {
            if Some(this_value.clone()) != self.dom_document.map(JsValue::Object) {
                return Err(JsError::type_error("createEvent requires Document"));
            }
            let name = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if !matches!(name.as_str(), "Event" | "Events" | "HTMLEvents") {
                return Err(JsError::type_error("unsupported legacy event interface"));
            }
            let stop = self.allocate_lifecycle_method(
                "stopPropagation",
                BuiltinFunction::EventStopPropagation,
            )?;
            let immediate = self.allocate_lifecycle_method(
                "stopImmediatePropagation",
                BuiltinFunction::EventStopImmediatePropagation,
            )?;
            let prevent = self.allocate_lifecycle_method(
                "preventDefault",
                BuiltinFunction::EventPreventDefault,
            )?;
            let init =
                self.allocate_lifecycle_method("initEvent", BuiltinFunction::DomInitEvent)?;
            let event = self.allocate_object(
                ObjectKind::DomEvent,
                match self.global("Event").cloned() {
                    Some(JsValue::Object(constructor)) => {
                        match self.get_object_property(constructor, "prototype")? {
                            JsValue::Object(proto) => Some(proto),
                            _ => Some(self.object_prototype),
                        }
                    }
                    _ => Some(self.object_prototype),
                },
                HashMap::from([
                    ("type".into(), JsValue::String(String::new())),
                    ("target".into(), JsValue::Null),
                    ("currentTarget".into(), JsValue::Null),
                    ("bubbles".into(), JsValue::Boolean(false)),
                    ("cancelable".into(), JsValue::Boolean(false)),
                    ("composed".into(), JsValue::Boolean(false)),
                    ("defaultPrevented".into(), JsValue::Boolean(false)),
                    ("isTrusted".into(), JsValue::Boolean(false)),
                    ("eventPhase".into(), JsValue::Number(0.0)),
                    ("stopPropagation".into(), JsValue::Object(stop)),
                    (
                        "stopImmediatePropagation".into(),
                        JsValue::Object(immediate),
                    ),
                    ("preventDefault".into(), JsValue::Object(prevent)),
                    ("initEvent".into(), JsValue::Object(init)),
                    ("__initialized".into(), JsValue::Boolean(false)),
                    ("__dispatching".into(), JsValue::Boolean(false)),
                    ("__stopPropagation".into(), JsValue::Boolean(false)),
                    ("__stopImmediatePropagation".into(), JsValue::Boolean(false)),
                ]),
            )?;
            self.ensure_event_composed_path_method(event)?;
            return Ok(CallOutcome::Value(JsValue::Object(event)));
        }
        if builtin == BuiltinFunction::DomInitEvent {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("initEvent receiver is not Event"));
            };
            if self.object(receiver)?.kind != ObjectKind::DomEvent {
                return Err(JsError::type_error("initEvent requires Event"));
            }
            if self
                .object(receiver)?
                .properties
                .get("__dispatching")
                .is_some_and(JsValue::is_truthy)
            {
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let kind = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if kind.len() > 128 {
                return Err(JsError::execution_limit("event type budget exceeded"));
            }
            let bubbles = arguments.get(1).is_some_and(JsValue::is_truthy);
            let cancelable = arguments.get(2).is_some_and(JsValue::is_truthy);
            let properties = &mut self.object_mut(receiver)?.properties;
            properties.insert("type".into(), JsValue::String(kind));
            properties.insert("bubbles".into(), JsValue::Boolean(bubbles));
            properties.insert("cancelable".into(), JsValue::Boolean(cancelable));
            properties.insert("defaultPrevented".into(), JsValue::Boolean(false));
            properties.insert("__stopPropagation".into(), JsValue::Boolean(false));
            properties.insert("__stopImmediatePropagation".into(), JsValue::Boolean(false));
            properties.insert("__initialized".into(), JsValue::Boolean(true));
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomEventConstructor {
            // HTML interface constructors are not ordinary callable functions.
            // CustomEvent is invoked only from construct_value, which creates
            // a genuine dispatchable DomEvent with its own detail field.
            let event_type = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if event_type.len() > 128 {
                return Err(JsError::execution_limit(
                    "Event.type length budget exceeded",
                ));
            }
            let options = arguments.get(1).cloned().unwrap_or(JsValue::Undefined);
            let bubbles = if let JsValue::Object(id) = options {
                self.get_object_property(id, "bubbles")?.is_truthy()
            } else {
                false
            };
            let cancelable = if let JsValue::Object(id) = options {
                self.get_object_property(id, "cancelable")?.is_truthy()
            } else {
                false
            };
            let composed = if let JsValue::Object(id) = options {
                self.get_object_property(id, "composed")?.is_truthy()
            } else {
                false
            };
            let stop = self.allocate_lifecycle_method(
                "stopPropagation",
                BuiltinFunction::EventStopPropagation,
            )?;
            let immediate = self.allocate_lifecycle_method(
                "stopImmediatePropagation",
                BuiltinFunction::EventStopImmediatePropagation,
            )?;
            let prevent = self.allocate_lifecycle_method(
                "preventDefault",
                BuiltinFunction::EventPreventDefault,
            )?;
            let init =
                self.allocate_lifecycle_method("initEvent", BuiltinFunction::DomInitEvent)?;
            let event = self.allocate_object(
                ObjectKind::DomEvent,
                match self.global("Event").cloned() {
                    Some(JsValue::Object(constructor)) => {
                        match self.get_object_property(constructor, "prototype")? {
                            JsValue::Object(proto) => Some(proto),
                            _ => Some(self.object_prototype),
                        }
                    }
                    _ => Some(self.object_prototype),
                },
                HashMap::from([
                    ("initEvent".into(), JsValue::Object(init)),
                    ("__initialized".into(), JsValue::Boolean(true)),
                    ("type".into(), JsValue::String(event_type)),
                    ("target".into(), JsValue::Null),
                    ("currentTarget".into(), JsValue::Null),
                    ("bubbles".into(), JsValue::Boolean(bubbles)),
                    ("cancelable".into(), JsValue::Boolean(cancelable)),
                    ("composed".into(), JsValue::Boolean(composed)),
                    ("defaultPrevented".into(), JsValue::Boolean(false)),
                    ("isTrusted".into(), JsValue::Boolean(false)),
                    ("eventPhase".into(), JsValue::Number(0.0)),
                    ("stopPropagation".into(), JsValue::Object(stop)),
                    (
                        "stopImmediatePropagation".into(),
                        JsValue::Object(immediate),
                    ),
                    ("preventDefault".into(), JsValue::Object(prevent)),
                    ("__dispatching".into(), JsValue::Boolean(false)),
                    ("__stopPropagation".into(), JsValue::Boolean(false)),
                    ("__stopImmediatePropagation".into(), JsValue::Boolean(false)),
                ]),
            )?;
            self.ensure_event_composed_path_method(event)?;
            return Ok(CallOutcome::Value(JsValue::Object(event)));
        }
        if builtin == BuiltinFunction::DomDispatchEvent {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("dispatchEvent needs Element receiver"));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("dispatchEvent needs Element receiver"));
            };
            let Some(JsValue::Object(event)) = arguments.first() else {
                return Err(JsError::type_error("dispatchEvent requires an Event"));
            };
            if self.object(*event)?.kind != ObjectKind::DomEvent {
                return Err(JsError::type_error("dispatchEvent requires an Event"));
            }
            let path = self.element_event_path(node)?;
            let uncanceled = self.dispatch_custom_event(*event, &path)?;
            return Ok(CallOutcome::Value(JsValue::Boolean(uncanceled)));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomFocus | BuiltinFunction::DomBlur
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("focus/blur needs an element receiver"));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("focus/blur needs an element receiver"));
            };
            if builtin == BuiltinFunction::DomFocus {
                if self.focusable_dom_element(node) {
                    self.change_programmatic_dom_focus(Some(node))?;
                }
            } else if self.dom_focused_node == Some(node) {
                self.change_programmatic_dom_focus(None)?;
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomSetSelectionRange {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error(
                    "setSelectionRange needs a text control",
                ));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error(
                    "setSelectionRange needs a text control",
                ));
            };
            let Some(len) = self.control_text_length(node) else {
                return Err(JsError::type_error(
                    "setSelectionRange unsupported for this element",
                ));
            };
            let offset = |arg: Option<&JsValue>| -> usize {
                let value = arg.map_or(0.0, JsValue::to_number);
                if value.is_nan() {
                    0
                } else {
                    (value.max(0.0) as usize).min(len)
                }
            };
            let end = offset(arguments.get(1));
            let start = offset(arguments.first()).min(end);
            let direction = match arguments.get(2).map(JsValue::to_js_string).as_deref() {
                Some("forward") => 1,
                Some("backward") => 2,
                _ => 0,
            };
            self.dom_text_selections
                .insert(node, (start, end, direction));
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomClick {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("click requires an element"));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("click requires an element"));
            };
            if self.dom_programmatic_click_depth >= 8 {
                return Err(JsError::execution_limit(
                    "nested programmatic click budget exceeded",
                ));
            }
            let path = self.element_event_path(node)?;
            self.dom_programmatic_click_depth += 1;
            let dispatched = self.dispatch_dom_click_path_with_trust(&path, false);
            self.dom_programmatic_click_depth -= 1;
            dispatched?;
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if let BuiltinFunction::DomCharacterData(operation) = builtin {
            return self.character_data(operation, this_value, &arguments);
        }
        if builtin == BuiltinFunction::DomGetRootNode {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("getRootNode requires a DOM node"));
            };
            return Ok(CallOutcome::Value(JsValue::Object(
                self.node_root(receiver)?,
            )));
        }
        if builtin == BuiltinFunction::DomContains {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("contains requires DOM node receiver"));
            };
            if self.dom_document == Some(receiver) {
                let contained = match arguments.first() {
                    Some(JsValue::Object(id)) if *id == receiver => true,
                    Some(JsValue::Object(id))
                        if matches!(
                            self.object(*id)?.kind,
                            ObjectKind::DomElement(_) | ObjectKind::DomCharacterData(_)
                        ) =>
                    {
                        self.node_root(*id)? == receiver
                    }
                    _ => false,
                };
                return Ok(CallOutcome::Value(JsValue::Boolean(contained)));
            }
            let root = match self.object(receiver)?.kind {
                ObjectKind::DomElement(node)
                | ObjectKind::DomCharacterData(node)
                | ObjectKind::DomFragment(node) => node,
                _ => return Err(JsError::type_error("contains requires DOM node receiver")),
            };
            let Some(JsValue::Object(argument)) = arguments.first() else {
                return Ok(CallOutcome::Value(JsValue::Boolean(false)));
            };
            let current = match self.object(*argument)?.kind {
                ObjectKind::DomElement(node)
                | ObjectKind::DomCharacterData(node)
                | ObjectKind::DomFragment(node) => Some(node),
                _ => None,
            };
            let mut cursor = current;
            for _ in 0..=20_000 {
                let Some(node) = cursor else {
                    return Ok(CallOutcome::Value(JsValue::Boolean(false)));
                };
                if node == root {
                    return Ok(CallOutcome::Value(JsValue::Boolean(true)));
                }
                cursor = self.dom_pending_parents.get(&node).copied();
            }
            return Err(JsError::execution_limit("DOM ancestor depth exceeded"));
        }
        if builtin == BuiltinFunction::DomHtmlCollectionNamedItem {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("namedItem requires HTMLCollection"));
            };
            let ObjectKind::DomHtmlCollection(parent) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("namedItem requires HTMLCollection"));
            };
            let name = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            return match self.html_collection_named(parent, &name) {
                Some(node) => self
                    .dom_any_node_object(node)
                    .map(|obj| CallOutcome::Value(JsValue::Object(obj))),
                None => Ok(CallOutcome::Value(JsValue::Null)),
            };
        }
        if builtin == BuiltinFunction::DomNodeListItem {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("item requires NodeList"));
            };
            let kind = self.object(receiver)?.kind;
            if kind == ObjectKind::DomQueryNodeList {
                let index = arguments.first().unwrap_or(&JsValue::Undefined).to_number();
                let found = if index.is_finite() && index >= 0.0 && index.fract() == 0.0 {
                    self.dom_query_lists
                        .get(&receiver)
                        .and_then(|nodes| nodes.get(index as usize))
                        .copied()
                } else {
                    None
                };
                return match found {
                    Some(node) => self
                        .dom_any_node_object(node)
                        .map(|id| CallOutcome::Value(JsValue::Object(id))),
                    None => Ok(CallOutcome::Value(JsValue::Null)),
                };
            }
            let parent = match kind {
                ObjectKind::DomNodeList(parent) | ObjectKind::DomHtmlCollection(parent) => parent,
                ObjectKind::DomTagCollection => {
                    let (root, tag) = self
                        .dom_tag_collections
                        .get(&receiver)
                        .ok_or_else(|| JsError::type_error("invalid tag collection"))?;
                    let number = arguments.first().unwrap_or(&JsValue::Undefined).to_number();
                    let child = if number.is_finite() && number >= 0.0 && number.fract() == 0.0 {
                        self.elements_by_tag(*root, tag)
                            .get(number as usize)
                            .copied()
                    } else {
                        None
                    };
                    return match child {
                        Some(child) => self
                            .dom_any_node_object(child)
                            .map(|id| CallOutcome::Value(JsValue::Object(id))),
                        None => Ok(CallOutcome::Value(JsValue::Null)),
                    };
                }
                _ => {
                    return Err(JsError::type_error(
                        "item requires NodeList or HTMLCollection",
                    ));
                }
            };
            let number = arguments.first().unwrap_or(&JsValue::Undefined).to_number();
            let child = if number.is_finite() && number >= 0.0 && number.fract() == 0.0 {
                if matches!(kind, ObjectKind::DomHtmlCollection(_)) {
                    self.html_collection_nodes(parent)
                        .get(number as usize)
                        .copied()
                } else {
                    self.dom_children
                        .get(&parent)
                        .and_then(|children| children.get(number as usize))
                        .copied()
                }
            } else {
                None
            };
            return match child {
                Some(child) => self
                    .dom_any_node_object(child)
                    .map(|id| CallOutcome::Value(JsValue::Object(id))),
                None => Ok(CallOutcome::Value(JsValue::Null)),
            };
        }
        if matches!(
            builtin,
            BuiltinFunction::DomClassAdd
                | BuiltinFunction::DomClassRemove
                | BuiltinFunction::DomClassContains
                | BuiltinFunction::DomClassToggle
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error(
                    "classList method requires a DOMTokenList",
                ));
            };
            let ObjectKind::DomClassList(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error(
                    "classList method requires a DOMTokenList",
                ));
            };
            let mut incoming = Vec::new();
            let operands = if matches!(
                builtin,
                BuiltinFunction::DomClassAdd | BuiltinFunction::DomClassRemove
            ) {
                arguments.as_slice()
            } else {
                &arguments[..arguments.len().min(1)]
            };
            for arg in operands {
                let token = arg.to_js_string();
                if token.is_empty() || token.len() > 512 || token.chars().any(char::is_whitespace) {
                    return Err(JsError::type_error("classList token invalid"));
                }
                incoming.push(token);
            }
            if builtin == BuiltinFunction::DomClassAdd || builtin == BuiltinFunction::DomClassRemove
            {
                let mut tokens = self.class_tokens(node);
                let original = tokens.clone();
                for token in incoming {
                    let contains = tokens.contains(&token);
                    if builtin == BuiltinFunction::DomClassAdd && !contains {
                        tokens.push(token);
                    } else if builtin == BuiltinFunction::DomClassRemove && contains {
                        tokens.retain(|current| current != &token);
                    }
                }
                if tokens != original {
                    self.stage_dom_attribute(node, "class", tokens.join(" "))?;
                }
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let Some(token) = incoming.into_iter().next() else {
                return Err(JsError::type_error("classList token argument is required"));
            };
            let mut tokens = self.class_tokens(node);
            let exists = tokens.contains(&token);
            if builtin == BuiltinFunction::DomClassContains {
                return Ok(CallOutcome::Value(JsValue::Boolean(exists)));
            }
            let desired = arguments.get(1).map(JsValue::is_truthy).unwrap_or(!exists);
            if desired != exists {
                if desired {
                    tokens.push(token);
                } else {
                    tokens.retain(|current| current != &token);
                }
                self.stage_dom_attribute(node, "class", tokens.join(" "))?;
            }
            return Ok(CallOutcome::Value(JsValue::Boolean(desired)));
        }
        if builtin == BuiltinFunction::DomRemoveSelf {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("remove needs an element receiver"));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("remove needs an element receiver"));
            };
            if let Some(&parent) = self.dom_pending_parents.get(&node) {
                if self.dom_operations.len() >= 256 {
                    return Err(JsError::execution_limit("DOM mutation budget exceeded"));
                }
                self.observe_children(parent, &[], &[node], None)?;
                self.dom_pending_parents.remove(&node);
                if !self.is_fragment_parent(parent) {
                    self.dom_operations.push(DomOperation::RemoveChild {
                        parent,
                        child: node,
                    });
                }
                self.detach_dom_subtree(node)?;
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomReplaceChild {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("replaceChild needs element receiver"));
            };
            let ObjectKind::DomElement(parent) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("replaceChild needs element receiver"));
            };
            let node_arg = |at: usize| -> Result<(usize, ObjectId), JsError> {
                let Some(JsValue::Object(id)) = arguments.get(at) else {
                    return Err(JsError::type_error("replaceChild expects two nodes"));
                };
                let node = match self.object(*id)?.kind {
                    ObjectKind::DomElement(n) | ObjectKind::DomCharacterData(n) => n,
                    _ => return Err(JsError::type_error("replaceChild expects DOM nodes")),
                };
                Ok((node, *id))
            };
            let (new_child, _) = node_arg(0)?;
            let (old_child, old_object) = node_arg(1)?;
            if self.dom_pending_parents.get(&old_child).copied() != Some(parent) {
                return Err(JsError::type_error("replaceChild old node is not a child"));
            }
            let mut cursor = Some(parent);
            for _ in 0..=20_000 {
                let Some(current) = cursor else {
                    break;
                };
                if current == new_child && new_child != old_child {
                    return Err(JsError::type_error("cyclic DOM replacement"));
                }
                cursor = self.dom_pending_parents.get(&current).copied();
            }
            if cursor.is_some() || self.dom_operations.len() >= 256 {
                return Err(JsError::execution_limit("DOM replace budget exceeded"));
            }
            if new_child != old_child {
                self.observe_move(parent, new_child, Some(old_child), &[old_child])?;
                self.dom_operations.push(DomOperation::ReplaceChild {
                    parent,
                    new_child,
                    old_child,
                });
                self.stage_dom_move(parent, new_child, Some(old_child));
                self.attach_dom_subtree(new_child);
                self.dom_pending_parents.remove(&old_child);
                self.detach_dom_subtree(old_child)?;
            }
            return Ok(CallOutcome::Value(JsValue::Object(old_object)));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomMatches | BuiltinFunction::DomClosest
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("matches/closest requires an Element"));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("matches/closest requires an Element"));
            };
            let selector = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            let groups = Self::selector_groups(&selector)?;
            let mut cursor = Some(node);
            let mut visited = std::collections::HashSet::new();
            while let Some(current) = cursor {
                if !visited.insert(current) || visited.len() > 256 {
                    return Err(JsError::execution_limit("closest ancestor budget exceeded"));
                }
                if groups
                    .iter()
                    .any(|group| self.selector_chain_matches(current, 0, group))
                {
                    if builtin == BuiltinFunction::DomMatches {
                        return Ok(CallOutcome::Value(JsValue::Boolean(true)));
                    }
                    return self
                        .dom_any_node_object(current)
                        .map(|id| CallOutcome::Value(JsValue::Object(id)));
                }
                if builtin == BuiltinFunction::DomMatches {
                    break;
                }
                cursor = self.dom_pending_parents.get(&current).copied();
            }
            return Ok(CallOutcome::Value(
                if builtin == BuiltinFunction::DomMatches {
                    JsValue::Boolean(false)
                } else {
                    JsValue::Null
                },
            ));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomQuerySelector | BuiltinFunction::DomQuerySelectorAll
        ) {
            let root = match this_value {
                JsValue::Object(id) if Some(id) == self.dom_document => 0,
                JsValue::Object(id) => match self.object(id)?.kind {
                    ObjectKind::DomElement(node) | ObjectKind::DomFragment(node) => node,
                    _ => return Err(JsError::type_error("invalid selector root")),
                },
                _ => return Err(JsError::type_error("selector requires DOM receiver")),
            };
            let selector = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            let nodes = self.query_descendants(root, &selector)?;
            if builtin == BuiltinFunction::DomQuerySelector {
                return match nodes.first().copied() {
                    Some(node) => self
                        .dom_any_node_object(node)
                        .map(|id| CallOutcome::Value(JsValue::Object(id))),
                    None => Ok(CallOutcome::Value(JsValue::Null)),
                };
            }
            let list = self.static_node_list(nodes)?;
            return Ok(CallOutcome::Value(JsValue::Object(list)));
        }
        if builtin == BuiltinFunction::DomGetElementsByTagName {
            let root = match this_value {
                JsValue::Object(id) if Some(id) == self.dom_document => 0,
                JsValue::Object(id) => match self.object(id)?.kind {
                    ObjectKind::DomElement(root) => root,
                    _ => {
                        return Err(JsError::type_error(
                            "getElementsByTagName needs Document or Element",
                        ));
                    }
                },
                _ => {
                    return Err(JsError::type_error(
                        "getElementsByTagName needs DOM receiver",
                    ));
                }
            };
            let tag = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string()
                .to_ascii_lowercase();
            if tag.len() > 128 {
                return Err(JsError::execution_limit("tag name too long"));
            }
            let list = self.dom_tag_collection_object(root, tag)?;
            return Ok(CallOutcome::Value(JsValue::Object(list)));
        }
        if builtin == BuiltinFunction::DomHasAttributes {
            let JsValue::Object(id) = this_value else {
                return Err(JsError::type_error("hasAttributes requires an Element"));
            };
            let ObjectKind::DomElement(node) = self.object(id)?.kind else {
                return Err(JsError::type_error("hasAttributes requires an Element"));
            };
            return Ok(CallOutcome::Value(JsValue::Boolean(
                self.dom_attributes
                    .get(&node)
                    .is_some_and(|attrs| !attrs.is_empty()),
            )));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomSetAttribute
                | BuiltinFunction::DomGetAttribute
                | BuiltinFunction::DomHasAttribute
                | BuiltinFunction::DomRemoveAttribute
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error(
                    "attribute method requires element receiver",
                ));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error(
                    "attribute method requires element receiver",
                ));
            };
            let Some(name_value) = arguments.first() else {
                return Err(JsError::type_error("attribute name is missing"));
            };
            let name = name_value.to_js_string().to_ascii_lowercase();
            if name.is_empty()
                || name.len() > 128
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':')
            {
                return Err(JsError::type_error("invalid attribute name"));
            }
            if builtin == BuiltinFunction::DomHasAttribute {
                return Ok(CallOutcome::Value(JsValue::Boolean(
                    self.dom_attributes
                        .get(&node)
                        .is_some_and(|attrs| attrs.contains_key(&name)),
                )));
            }
            if builtin == BuiltinFunction::DomGetAttribute {
                return Ok(CallOutcome::Value(
                    self.dom_attributes
                        .get(&node)
                        .and_then(|attrs| attrs.get(&name))
                        .map(|text| JsValue::String(text.clone()))
                        .unwrap_or(JsValue::Null),
                ));
            }
            if self.dom_operations.len() >= 256 {
                return Err(JsError::execution_limit(
                    "DOM attribute mutation budget exceeded",
                ));
            }
            if builtin == BuiltinFunction::DomRemoveAttribute {
                if self
                    .dom_attributes
                    .get(&node)
                    .is_some_and(|attrs| attrs.contains_key(&name))
                {
                    self.observe_attribute(node, &name)?;
                }
                self.dom_attributes.entry(node).or_default().remove(&name);
                if name == "id" {
                    self.dom_ids.retain(|_, value| *value != node);
                    self.dom_pending_ids.remove(&node);
                    self.object_mut(receiver)?
                        .properties
                        .insert("id".into(), JsValue::String(String::new()));
                }
                self.dom_operations
                    .push(DomOperation::RemoveAttribute { node, name });
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let value = arguments
                .get(1)
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if value.len() > 64 * 1024 {
                return Err(JsError::execution_limit(
                    "DOM attribute value length budget exceeded",
                ));
            }
            self.observe_attribute(node, &name)?;
            if name == "id" {
                self.dom_ids.retain(|_, old| *old != node);
                self.dom_pending_ids.insert(node, value.clone());
                if self.dom_attached.contains(&node) && !value.is_empty() {
                    self.dom_ids.insert(value.clone(), node);
                }
                self.object_mut(receiver)?
                    .properties
                    .insert("id".into(), JsValue::String(value.clone()));
            }
            self.dom_attributes
                .entry(node)
                .or_default()
                .insert(name.clone(), value.clone());
            if matches!(name.as_str(), "checked" | "type" | "form" | "name")
                && self.checkable_input(node)
            {
                self.uncheck_radio_peers(node);
            }
            self.dom_operations
                .push(DomOperation::SetAttribute { node, name, value });
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomInsertBefore | BuiltinFunction::DomRemoveChild
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error("DOM parent receiver required"));
            };
            let ObjectKind::DomElement(parent) = self.object(receiver)?.kind else {
                return Err(JsError::type_error("DOM parent receiver required"));
            };
            let Some(JsValue::Object(child_object)) = arguments.first() else {
                return Err(JsError::type_error("DOM child argument required"));
            };
            let child = match self.object(*child_object)?.kind {
                ObjectKind::DomElement(node) | ObjectKind::DomCharacterData(node) => node,
                _ => return Err(JsError::type_error("DOM child argument must be a node")),
            };
            if builtin == BuiltinFunction::DomRemoveChild {
                if self.dom_pending_parents.get(&child).copied() != Some(parent) {
                    return Err(JsError::type_error(
                        "removeChild target is not a direct child",
                    ));
                }
                if self.dom_operations.len() >= 256 {
                    return Err(JsError::execution_limit("DOM operation budget exceeded"));
                }
                self.observe_children(parent, &[], &[child], None)?;
                self.dom_pending_parents.remove(&child);
                self.dom_operations
                    .push(DomOperation::RemoveChild { parent, child });
                self.detach_dom_subtree(child)?;
                return Ok(CallOutcome::Value(JsValue::Object(*child_object)));
            }
            let reference = match arguments.get(1) {
                Some(JsValue::Object(ref_object)) => {
                    let reference = match self.object(*ref_object)?.kind {
                        ObjectKind::DomElement(node) | ObjectKind::DomCharacterData(node) => node,
                        _ => return Err(JsError::type_error("invalid insertBefore reference")),
                    };
                    Some(reference)
                }
                Some(JsValue::Null) => None,
                _ => {
                    return Err(JsError::type_error(
                        "insertBefore requires reference or null",
                    ));
                }
            };
            if reference.is_some_and(|reference| {
                self.dom_pending_parents.get(&reference).copied() != Some(parent)
            }) {
                return Err(JsError::type_error("reference is not a direct child"));
            }
            if child == parent {
                return Err(JsError::type_error("cannot insert element into itself"));
            }
            let mut cursor = Some(parent);
            for _ in 0..=20_000 {
                let Some(current) = cursor else {
                    break;
                };
                if current == child {
                    return Err(JsError::type_error("cyclic DOM insertion"));
                }
                cursor = self.dom_pending_parents.get(&current).copied();
            }
            if cursor.is_some() {
                return Err(JsError::execution_limit("DOM ancestor depth exceeded"));
            }
            if self.dom_operations.len() >= 256 {
                return Err(JsError::execution_limit("DOM operation budget exceeded"));
            }
            self.observe_move(parent, child, reference, &[])?;
            self.stage_dom_move(parent, child, reference);
            self.dom_operations.push(DomOperation::InsertBefore {
                parent,
                child,
                reference,
            });
            if self.dom_attached.contains(&parent) {
                self.attach_dom_subtree(child);
            }
            return Ok(CallOutcome::Value(JsValue::Object(*child_object)));
        }
        if builtin == BuiltinFunction::DomAppend {
            let JsValue::Object(parent_id) = this_value.clone() else {
                return Err(JsError::type_error("append requires element receiver"));
            };
            if !matches!(
                self.object(parent_id)?.kind,
                ObjectKind::DomElement(_) | ObjectKind::DomFragment(_)
            ) {
                return Err(JsError::type_error("append requires element receiver"));
            }
            if arguments.len() > 256 {
                return Err(JsError::execution_limit("append argument budget exceeded"));
            }
            if arguments.iter().any(|arg| {
                matches!(arg, JsValue::Object(id)
                if self.object(*id).is_ok_and(|o| o.kind == ObjectKind::InertNode))
            }) {
                return Err(JsError::type_error(
                    "cross-document insertion is not supported",
                ));
            }
            for value in arguments {
                let node = match value {
                    JsValue::Object(id)
                        if matches!(
                            self.object(id)?.kind,
                            ObjectKind::DomElement(_)
                                | ObjectKind::DomCharacterData(_)
                                | ObjectKind::DomFragment(_)
                        ) =>
                    {
                        JsValue::Object(id)
                    }
                    other => {
                        let document = self.dom_document.ok_or_else(|| {
                            JsError::type_error("append requires document context")
                        })?;
                        match self.call_builtin(
                            BuiltinFunction::DomCreateTextNode,
                            JsValue::Object(document),
                            vec![JsValue::String(other.to_js_string())],
                        )? {
                            CallOutcome::Value(node) => node,
                            CallOutcome::Thrown(error) => return Ok(CallOutcome::Thrown(error)),
                        }
                    }
                };
                match self.call_builtin(
                    BuiltinFunction::DomAppendChild,
                    this_value.clone(),
                    vec![node],
                )? {
                    CallOutcome::Value(_) => {}
                    CallOutcome::Thrown(error) => return Ok(CallOutcome::Thrown(error)),
                }
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        if builtin == BuiltinFunction::DomAppendChild {
            let JsValue::Object(parent_id) = this_value else {
                return Err(JsError::type_error("appendChild requires element receiver"));
            };
            let ObjectKind::DomElement(parent) = self.object(parent_id)?.kind else {
                return Err(JsError::type_error("appendChild requires element receiver"));
            };
            let Some(JsValue::Object(child_id)) = arguments.first() else {
                return Err(JsError::type_error("appendChild requires a DOM element"));
            };
            let child = match self.object(*child_id)?.kind {
                ObjectKind::DomElement(node) | ObjectKind::DomCharacterData(node) => node,
                _ => return Err(JsError::type_error("appendChild requires a DOM node")),
            };
            if parent == child {
                return Err(JsError::type_error("cannot append element to itself"));
            }
            // Detect cycles among nodes whose relationships were created
            // during this script, before committing them to the host tree.
            let mut cursor = Some(parent);
            for _ in 0..=256 {
                let Some(current) = cursor else { break };
                if current == child {
                    return Err(JsError::type_error("cyclic DOM attachment"));
                }
                cursor = self.dom_pending_parents.get(&current).copied();
            }
            if cursor.is_some() {
                return Err(JsError::execution_limit("DOM attachment depth exceeded"));
            }
            if self.dom_operations.len() >= 256 {
                return Err(JsError::execution_limit(
                    "dynamic DOM mutation budget exceeded",
                ));
            }
            self.observe_move(parent, child, None, &[])?;
            self.stage_dom_move(parent, child, None);
            self.dom_operations
                .push(DomOperation::AppendChild { parent, child });
            if self.dom_attached.contains(&parent) {
                self.attach_dom_subtree(child);
            }
            return Ok(CallOutcome::Value(JsValue::Object(*child_id)));
        }
        if matches!(
            builtin,
            BuiltinFunction::DomAddEventListener | BuiltinFunction::DomRemoveEventListener
        ) {
            let JsValue::Object(receiver) = this_value else {
                return Err(JsError::type_error(
                    "addEventListener receiver is not an element",
                ));
            };
            let ObjectKind::DomElement(node) = self.object(receiver)?.kind else {
                return Err(JsError::type_error(
                    "addEventListener receiver is not an element",
                ));
            };
            let event_type = arguments
                .first()
                .unwrap_or(&JsValue::Undefined)
                .to_js_string();
            if event_type.len() > 128 {
                return Err(JsError::execution_limit("listener type budget exceeded"));
            }

            let function = match arguments.get(1) {
                Some(JsValue::Object(callback)) => *callback,
                None | Some(JsValue::Null | JsValue::Undefined) => {
                    return Ok(CallOutcome::Value(JsValue::Undefined));
                }
                _ if matches!(builtin, BuiltinFunction::DomRemoveEventListener) => {
                    return Ok(CallOutcome::Value(JsValue::Undefined));
                }
                _ => {
                    return Err(JsError::type_error(
                        "event listener callback must be a function, object or null",
                    ));
                }
            };
            let raw_options = arguments.get(2).cloned().unwrap_or(JsValue::Undefined);
            let capture = if let JsValue::Object(id) = raw_options {
                self.get_object_property(id, "capture")?.is_truthy()
            } else {
                raw_options.is_truthy()
            };
            let options = if matches!(builtin, BuiltinFunction::DomAddEventListener) {
                if let JsValue::Object(id) = raw_options {
                    DomListenerOptions {
                        once: self.get_object_property(id, "once")?.is_truthy(),
                        passive: self.get_object_property(id, "passive")?.is_truthy(),
                        signal: self.listener_abort_signal(&raw_options)?,
                        registration_id: 0,
                    }
                } else {
                    DomListenerOptions::default()
                }
            } else {
                DomListenerOptions::default()
            };
            if matches!(builtin, BuiltinFunction::DomAddEventListener)
                && options.signal.is_some_and(|id| {
                    self.object(id).ok().is_some_and(|signal| {
                        signal
                            .properties
                            .get("aborted")
                            .is_some_and(JsValue::is_truthy)
                    })
                })
            {
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let options = if matches!(builtin, BuiltinFunction::DomAddEventListener) {
                self.version_listener_options(options)
            } else {
                options
            };
            let option_key = (node, event_type.clone(), capture, function);
            if event_type != "click" {
                let key = (node, event_type, capture);
                if matches!(builtin, BuiltinFunction::DomRemoveEventListener) {
                    if let Some(listeners) = self.dom_typed_listeners.get_mut(&key) {
                        listeners.retain(|value| value != &JsValue::Object(function));
                    }
                    self.dom_listener_options.remove(&option_key);
                    return Ok(CallOutcome::Value(JsValue::Undefined));
                }
                if self
                    .dom_typed_listeners
                    .values()
                    .map(Vec::len)
                    .sum::<usize>()
                    >= 256
                {
                    return Err(JsError::execution_limit("typed listener budget exceeded"));
                }
                let listeners = self.dom_typed_listeners.entry(key).or_default();
                if !listeners.contains(&JsValue::Object(function)) {
                    listeners.push(JsValue::Object(function));
                    self.dom_listener_options.insert(option_key, options);
                }
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            if matches!(builtin, BuiltinFunction::DomRemoveEventListener) {
                let listeners = if capture {
                    self.dom_click_capture_listeners.get_mut(&node)
                } else {
                    self.dom_click_listeners.get_mut(&node)
                };
                if let Some(listeners) = listeners {
                    listeners.retain(|listener| listener != &JsValue::Object(function));
                }
                self.dom_listener_options.remove(&option_key);
                return Ok(CallOutcome::Value(JsValue::Undefined));
            }
            let total = self
                .dom_click_listeners
                .values()
                .map(Vec::len)
                .sum::<usize>()
                + self
                    .dom_click_capture_listeners
                    .values()
                    .map(Vec::len)
                    .sum::<usize>();
            if total >= 256 {
                return Err(JsError::execution_limit(
                    "DOM event listener budget exceeded",
                ));
            }
            let listeners = if capture {
                self.dom_click_capture_listeners.entry(node).or_default()
            } else {
                self.dom_click_listeners.entry(node).or_default()
            };
            if !listeners.contains(&JsValue::Object(function)) {
                listeners.push(JsValue::Object(function));
                self.dom_listener_options.insert(option_key, options);
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        let message = arguments
            .first()
            .filter(|value| !matches!(value, JsValue::Undefined))
            .map(JsValue::to_js_string)
            .unwrap_or_default();
        let (name, prototype) = match builtin {
            BuiltinFunction::Error => ("Error", self.error_prototype),
            BuiltinFunction::TypeError => ("TypeError", self.type_error_prototype),
            BuiltinFunction::ReferenceError => ("ReferenceError", self.reference_error_prototype),
            BuiltinFunction::SyntaxError => ("SyntaxError", self.syntax_error_prototype),
            BuiltinFunction::RangeError => ("RangeError", self.range_error_prototype),
            BuiltinFunction::DomGetElementById
            | BuiltinFunction::DomGetElementsByTagName
            | BuiltinFunction::DomQuerySelector
            | BuiltinFunction::DomQuerySelectorAll
            | BuiltinFunction::DomMatches
            | BuiltinFunction::DomClosest
            | BuiltinFunction::DomHasAttribute
            | BuiltinFunction::DomHasAttributes
            | BuiltinFunction::DomCreateElement
            | BuiltinFunction::DomCreateElementNS
            | BuiltinFunction::DomCreateTextNode
            | BuiltinFunction::DomCreateComment
            | BuiltinFunction::DomAppendChild
            | BuiltinFunction::DomAppend
            | BuiltinFunction::DomInsertBefore
            | BuiltinFunction::DomRemoveChild
            | BuiltinFunction::DomReplaceChild
            | BuiltinFunction::DomRemoveSelf
            | BuiltinFunction::DomClassAdd
            | BuiltinFunction::DomClassRemove
            | BuiltinFunction::DomClassContains
            | BuiltinFunction::DomClassToggle
            | BuiltinFunction::DomNodeListItem
            | BuiltinFunction::DomHtmlCollectionNamedItem
            | BuiltinFunction::DomContains
            | BuiltinFunction::DomClick
            | BuiltinFunction::DomFocus
            | BuiltinFunction::DomBlur
            | BuiltinFunction::DomSetSelectionRange
            | BuiltinFunction::DomDispatchEvent
            | BuiltinFunction::DomEventConstructor
            | BuiltinFunction::CanvasGetContext
            | BuiltinFunction::CanvasFillRect
            | BuiltinFunction::CanvasClearRect
            | BuiltinFunction::DomElementConstructor
            | BuiltinFunction::DomNodeConstructor
            | BuiltinFunction::DomTextConstructor
            | BuiltinFunction::DomCommentConstructor
            | BuiltinFunction::DomGetRootNode
            | BuiltinFunction::DomCharacterData(_)
            | BuiltinFunction::DomFragmentConstructor
            | BuiltinFunction::DomCreateFragment
            | BuiltinFunction::DomCreateHtmlDocument
            | BuiltinFunction::DomCustomEventConstructor
            | BuiltinFunction::DomMouseEventConstructor
            | BuiltinFunction::Generator(_)
            | BuiltinFunction::Proxy(_)
            | BuiltinFunction::Standard(_)
            | BuiltinFunction::Collection(_)
            | BuiltinFunction::Url(_)
            | BuiltinFunction::Buffer(_)
            | BuiltinFunction::Observer(_)
            | BuiltinFunction::Walker(_)
            | BuiltinFunction::DomCreateEvent
            | BuiltinFunction::DomInitEvent
            | BuiltinFunction::DomStyleSetProperty
            | BuiltinFunction::DomStyleGetPropertyValue
            | BuiltinFunction::DomStyleRemoveProperty
            | BuiltinFunction::DomSetAttribute
            | BuiltinFunction::DomGetAttribute
            | BuiltinFunction::DomRemoveAttribute
            | BuiltinFunction::DomAddEventListener
            | BuiltinFunction::DomRemoveEventListener
            | BuiltinFunction::EventStopPropagation
            | BuiltinFunction::EventStopImmediatePropagation
            | BuiltinFunction::EventPreventDefault
            | BuiltinFunction::EventComposedPath
            | BuiltinFunction::LifecycleAddEventListener
            | BuiltinFunction::LifecycleRemoveEventListener
            | BuiltinFunction::Eval
            | BuiltinFunction::BigInt
            | BuiltinFunction::FunctionConstructor
            | BuiltinFunction::Test262CreateRealm
            | BuiltinFunction::FunctionPrototype
            | BuiltinFunction::FunctionCall
            | BuiltinFunction::FunctionApply
            | BuiltinFunction::FunctionBind
            | BuiltinFunction::LifecycleDispatchEvent
            | BuiltinFunction::EventTargetConstructor
            | BuiltinFunction::AbortControllerConstructor
            | BuiltinFunction::AbortControllerAbort
            | BuiltinFunction::AbortSignalConstructor
            | BuiltinFunction::AbortSignalAbortStatic
            | BuiltinFunction::AbortSignalThrowIfAborted
            | BuiltinFunction::AbortSignalTimeoutStatic
            | BuiltinFunction::AbortSignalAnyStatic
            | BuiltinFunction::DomExceptionConstructor
            | BuiltinFunction::DomExceptionToString
            | BuiltinFunction::ImageConstructor
            | BuiltinFunction::SetTimeout
            | BuiltinFunction::RequestAnimationFrame
            | BuiltinFunction::CancelAnimationFrame
            | BuiltinFunction::ClearTimeout
            | BuiltinFunction::SetInterval
            | BuiltinFunction::ClearInterval
            | BuiltinFunction::QueueMicrotask
            | BuiltinFunction::OpFetchText
            | BuiltinFunction::HeadersConstructor
            | BuiltinFunction::HeadersGet
            | BuiltinFunction::HeadersHas
            | BuiltinFunction::HeadersSet
            | BuiltinFunction::HeadersAppend
            | BuiltinFunction::HeadersDelete
            | BuiltinFunction::JsonParse
            | BuiltinFunction::JsonStringify
            | BuiltinFunction::StringCharAt
            | BuiltinFunction::StringIndexOf
            | BuiltinFunction::StringIncludes
            | BuiltinFunction::StringConcat
            | BuiltinFunction::StringReplace
            | BuiltinFunction::StringMatch
            | BuiltinFunction::StringSplit
            | BuiltinFunction::RegExpConstructor
            | BuiltinFunction::SymbolConstructor
            | BuiltinFunction::SymbolFor
            | BuiltinFunction::SymbolKeyFor
            | BuiltinFunction::SymbolToString
            | BuiltinFunction::SymbolValueOf
            | BuiltinFunction::RegExpTest
            | BuiltinFunction::RegExpExec
            | BuiltinFunction::ArrayIncludes
            | BuiltinFunction::ArrayIndexOf
            | BuiltinFunction::ArraySlice
            | BuiltinFunction::ArraySplice
            | BuiltinFunction::ArrayConcat
            | BuiltinFunction::ArrayForEach
            | BuiltinFunction::ArrayMap
            | BuiltinFunction::ArrayFilter
            | BuiltinFunction::ArraySort
            | BuiltinFunction::ArrayPush
            | BuiltinFunction::ArrayPop
            | BuiltinFunction::ArrayShift
            | BuiltinFunction::ArrayUnshift
            | BuiltinFunction::ObjectCreate
            | BuiltinFunction::ObjectGetOwnPropertyDescriptor
            | BuiltinFunction::ObjectHasOwn
            | BuiltinFunction::ObjectHasOwnProperty
            | BuiltinFunction::ObjectDefineProperty
            | BuiltinFunction::ObjectConstructor
            | BuiltinFunction::ArrayConstructor
            | BuiltinFunction::BooleanConstructor
            | BuiltinFunction::NumberConstructor
            | BuiltinFunction::StringConstructor
            | BuiltinFunction::IsNaN
            | BuiltinFunction::IsFinite
            | BuiltinFunction::Math(_)
            | BuiltinFunction::DateConstructor
            | BuiltinFunction::DateNow
            | BuiltinFunction::DateParse
            | BuiltinFunction::DateUtc
            | BuiltinFunction::DateGetTime
            | BuiltinFunction::DateToISOString
            | BuiltinFunction::DateToUTCString
            | BuiltinFunction::DateUtcField(_)
            | BuiltinFunction::DateSetField(_)
            | BuiltinFunction::DateSetTime
            | BuiltinFunction::DateWeekday
            | BuiltinFunction::DateTimezoneOffset
            | BuiltinFunction::PerformanceNow
            | BuiltinFunction::Console(_)
            | BuiltinFunction::ArrayIsArray
            | BuiltinFunction::ArrayOf
            | BuiltinFunction::NumberIsNaN
            | BuiltinFunction::NumberIsFinite
            | BuiltinFunction::ObjectIs
            | BuiltinFunction::ObjectPrototypeValueOf
            | BuiltinFunction::ObjectPrototypeToString
            | BuiltinFunction::BoxedPrimitiveValueOf(_)
            | BuiltinFunction::BoxedPrimitiveToString(_) => {
                unreachable!("handled above")
            }
        };
        let error = self.allocate_error_object(name, &message, prototype)?;
        Ok(CallOutcome::Value(JsValue::Object(error)))
    }

    fn construct_value(
        &mut self,
        callee: JsValue,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if self.test_realms.is_some()
            && let Some(realm) = self.foreign_realm(&callee)
        {
            // This also selects the constructor realm's intrinsic fallback
            // when the public prototype property isn't an object.
            return self.in_realm(realm, |vm| {
                vm.construct_value(callee, arguments, steps, call_depth)
            });
        }
        let JsValue::Object(function_id) = callee.clone() else {
            return Err(JsError::type_error("value is not a constructor"));
        };
        let function = self
            .object(function_id)?
            .function
            .clone()
            .ok_or_else(|| JsError::type_error("value is not a constructor"))?;
        if let FunctionImplementation::Bound {
            target,
            arguments: pre_args,
            ..
        } = &function.implementation
        {
            if pre_args.len().saturating_add(arguments.len()) > 4096
                || call_depth >= self.call_depth_budget
            {
                return Err(JsError::execution_limit(
                    "bound constructor budget exceeded",
                ));
            }
            let mut merged = pre_args.clone();
            merged.extend(arguments);
            return self.construct_value(target.clone(), merged, steps, call_depth + 1);
        }

        if let FunctionImplementation::Class { template, closure } = &function.implementation {
            return self.construct_class(
                function_id,
                function_id,
                template,
                *closure,
                arguments,
                steps,
                call_depth,
            );
        }
        if let FunctionImplementation::User { template, .. } = &function.implementation
            && (template.is_arrow
                || template.is_async
                || template.is_method
                || template.is_generator)
        {
            return Err(JsError::type_error(
                "arrow and async functions are not constructors",
            ));
        }
        if let FunctionImplementation::Builtin(builtin) = function.implementation {
            if matches!(builtin, BuiltinFunction::Generator(_)) {
                return Err(JsError::type_error("generator method is not a constructor"));
            }
            if let BuiltinFunction::Proxy(op) = builtin {
                return match op {
                    proxy::Op::Construct => self.make_proxy(&arguments, false),
                    proxy::Op::Invoke => {
                        let list = self.js_array_from_values(arguments)?;
                        self.proxy_op(function_id, "construct", &[list, callee], steps, call_depth)
                    }
                    _ => Err(JsError::type_error("not a constructor")),
                };
            }
            if matches!(builtin, BuiltinFunction::Standard(_)) {
                return Err(JsError::type_error("not a constructor"));
            }
            if matches!(builtin, BuiltinFunction::Walker(_)) {
                return Err(JsError::type_error("illegal TreeWalker constructor"));
            }
            if let BuiltinFunction::Observer(method) = builtin {
                return self.new_observer(function_id, method, &arguments);
            }
            if let BuiltinFunction::Buffer(op) = builtin {
                return self.construct_buffer(op, &arguments);
            }
            if let BuiltinFunction::Url(op) = builtin {
                return self.construct_url(op, &arguments);
            }
            if let BuiltinFunction::Collection(op) = builtin {
                return self.construct_collection(function_id, op, arguments);
            }
            if matches!(
                builtin,
                BuiltinFunction::DomNodeConstructor | BuiltinFunction::DomElementConstructor
            ) {
                return Err(JsError::type_error("illegal DOM interface constructor"));
            }
            if matches!(
                builtin,
                BuiltinFunction::DomCharacterData(_)
                    | BuiltinFunction::DomCreateFragment
                    | BuiltinFunction::DomGetRootNode
            ) {
                return Err(JsError::type_error("DOM method is not a constructor"));
            }
            if builtin == BuiltinFunction::DomCreateHtmlDocument {
                return Err(JsError::type_error(
                    "createHTMLDocument is not a constructor",
                ));
            }
            if builtin == BuiltinFunction::DomFragmentConstructor {
                return self.create_fragment();
            }
            if builtin == BuiltinFunction::DomCreateComment {
                return Err(JsError::type_error("createComment is not a constructor"));
            }
            if matches!(
                builtin,
                BuiltinFunction::DomTextConstructor | BuiltinFunction::DomCommentConstructor
            ) {
                let document = self
                    .dom_document
                    .ok_or_else(|| JsError::type_error("character data requires a document"))?;
                let text = match arguments.into_iter().next() {
                    None | Some(JsValue::Undefined) => JsValue::String(String::new()),
                    Some(value) => value,
                };
                return self.call_builtin(
                    if builtin == BuiltinFunction::DomCommentConstructor {
                        BuiltinFunction::DomCreateComment
                    } else {
                        BuiltinFunction::DomCreateTextNode
                    },
                    JsValue::Object(document),
                    vec![text],
                );
            }
            if builtin == BuiltinFunction::DomMouseEventConstructor {
                return self.construct_mouse_event(function_id, arguments);
            }
            if builtin == BuiltinFunction::DomCustomEventConstructor {
                let detail = match arguments.get(1) {
                    Some(JsValue::Object(options)) => {
                        self.get_object_property(*options, "detail")?
                    }
                    _ => JsValue::Null,
                };
                let result = self.call_builtin(
                    BuiltinFunction::DomEventConstructor,
                    JsValue::Undefined,
                    arguments,
                )?;
                let CallOutcome::Value(JsValue::Object(event)) = result else {
                    unreachable!("Event constructor returns a DOM event object")
                };
                let prototype = match self.get_object_property(function_id, "prototype")? {
                    JsValue::Object(proto) => Some(proto),
                    _ => Some(self.object_prototype),
                };
                let instance = self.object_mut(event)?;
                instance.prototype = prototype;
                instance.properties.insert("detail".into(), detail);
                return Ok(CallOutcome::Value(JsValue::Object(event)));
            }
            if builtin == BuiltinFunction::DateConstructor {
                let milliseconds = self.date_constructor_milliseconds(&arguments);
                let prototype = match self.get_object_property(function_id, "prototype")? {
                    JsValue::Object(id) => Some(id),
                    _ => Some(self.object_prototype),
                };
                let date = self.allocate_object(ObjectKind::Date, prototype, HashMap::new())?;
                self.boxed_values
                    .insert(date, JsValue::Number(milliseconds));
                return Ok(CallOutcome::Value(JsValue::Object(date)));
            }
            if matches!(
                builtin,
                BuiltinFunction::ArrayIsArray
                    | BuiltinFunction::SymbolConstructor
                    | BuiltinFunction::SymbolFor
                    | BuiltinFunction::SymbolKeyFor
                    | BuiltinFunction::SymbolToString
                    | BuiltinFunction::SymbolValueOf
                    | BuiltinFunction::Math(_)
                    | BuiltinFunction::DateNow
                    | BuiltinFunction::DateParse
                    | BuiltinFunction::DateUtc
                    | BuiltinFunction::DateGetTime
                    | BuiltinFunction::DateToISOString
                    | BuiltinFunction::DateToUTCString
                    | BuiltinFunction::DateUtcField(_)
                    | BuiltinFunction::DateSetField(_)
                    | BuiltinFunction::DateSetTime
                    | BuiltinFunction::DateWeekday
                    | BuiltinFunction::DateTimezoneOffset
                    | BuiltinFunction::PerformanceNow
                    | BuiltinFunction::RequestAnimationFrame
                    | BuiltinFunction::CancelAnimationFrame
                    | BuiltinFunction::Console(_)
                    | BuiltinFunction::ArrayOf
                    | BuiltinFunction::StringCharAt
                    | BuiltinFunction::StringIndexOf
                    | BuiltinFunction::StringIncludes
                    | BuiltinFunction::StringConcat
                    | BuiltinFunction::Eval
                    | BuiltinFunction::BigInt
                    | BuiltinFunction::JsonParse
                    | BuiltinFunction::JsonStringify
                    | BuiltinFunction::FunctionPrototype
                    | BuiltinFunction::Test262CreateRealm
                    | BuiltinFunction::FunctionCall
                    | BuiltinFunction::FunctionApply
                    | BuiltinFunction::FunctionBind
                    | BuiltinFunction::ArrayIncludes
                    | BuiltinFunction::ArrayIndexOf
                    | BuiltinFunction::ArraySlice
                    | BuiltinFunction::ArraySplice
                    | BuiltinFunction::ArrayConcat
                    | BuiltinFunction::ArrayForEach
                    | BuiltinFunction::ArrayMap
                    | BuiltinFunction::ArrayFilter
                    | BuiltinFunction::ArraySort
                    | BuiltinFunction::ArrayPush
                    | BuiltinFunction::ArrayPop
                    | BuiltinFunction::ArrayShift
                    | BuiltinFunction::ArrayUnshift
                    | BuiltinFunction::ObjectCreate
                    | BuiltinFunction::ObjectGetOwnPropertyDescriptor
                    | BuiltinFunction::ObjectHasOwn
                    | BuiltinFunction::ObjectHasOwnProperty
                    | BuiltinFunction::ObjectDefineProperty
                    | BuiltinFunction::NumberIsNaN
                    | BuiltinFunction::NumberIsFinite
                    | BuiltinFunction::ObjectIs
            ) {
                return Err(JsError::type_error("built-in method is not a constructor"));
            }
            if matches!(
                builtin,
                BuiltinFunction::BooleanConstructor
                    | BuiltinFunction::NumberConstructor
                    | BuiltinFunction::StringConstructor
            ) {
                let class = match builtin {
                    BuiltinFunction::BooleanConstructor => "Boolean",
                    BuiltinFunction::NumberConstructor => "Number",
                    _ => "String",
                };
                let primitive = match self.call_value(
                    callee,
                    JsValue::Undefined,
                    arguments,
                    steps,
                    call_depth,
                )? {
                    CallOutcome::Value(value) => value,
                    CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                };
                return Ok(CallOutcome::Value(self.box_primitive(primitive, class)?));
            }
            return self.call_value(callee, JsValue::Undefined, arguments, steps, call_depth);
        }

        let prototype = match self.get_object_property(function_id, "prototype")? {
            JsValue::Object(id) => Some(id),
            _ => Some(self.object_prototype),
        };
        let receiver = self.allocate_object(ObjectKind::Ordinary, prototype, HashMap::new())?;
        match self.call_with_new_target(
            callee,
            JsValue::Object(receiver),
            arguments,
            steps,
            call_depth,
            Some(function_id),
        )? {
            CallOutcome::Value(JsValue::Object(id)) => Ok(CallOutcome::Value(JsValue::Object(id))),
            CallOutcome::Value(_) => Ok(CallOutcome::Value(JsValue::Object(receiver))),
            CallOutcome::Thrown(value) => Ok(CallOutcome::Thrown(value)),
        }
    }

    pub fn global(&self, name: &str) -> Option<&JsValue> {
        let binding = self.environments[self.global_env.slot()]
            .bindings
            .get(name)?;
        if binding.declaration_kind == VariableKind::Var
            && let Some(value) = self.heap[self.global_object.slot()].properties.get(name)
        {
            return Some(value);
        }
        Some(&binding.value)
    }

    fn read_binding(
        &mut self,
        start: EnvironmentId,
        name: &str,
        type_query: bool,
        steps: &mut usize,
        call_depth: usize,
        receiver: &mut Option<ObjectId>,
    ) -> Result<CallOutcome, JsError> {
        match self.with_receiver(start, name, steps, call_depth)? {
            thrown @ CallOutcome::Thrown(_) => return Ok(thrown),
            CallOutcome::Value(object @ JsValue::Object(id)) => {
                *receiver = Some(id);
                return self.with_property(
                    "get",
                    vec![object, JsValue::String(name.into())],
                    steps,
                    call_depth,
                );
            }
            _ => {}
        }
        let value = match self.load_binding(start, name) {
            Ok(value) => value.clone(),
            Err(error)
                if type_query
                    && error.kind == JsErrorKind::Reference
                    && self.find_binding_environment(start, name).is_none() =>
            {
                JsValue::Undefined
            }
            Err(error) => return Err(error),
        };
        // The global object record can hold an internal accessor descriptor.
        // Only an unresolved name is safe under typeof, never a throwing getter.
        if let JsValue::Object(id) = value
            && self.object(id)?.kind == ObjectKind::AccessorDescriptor
        {
            let Some(getter) = self.object(id)?.properties.get("get").cloned() else {
                return Ok(CallOutcome::Value(JsValue::Undefined));
            };
            return self.call_value(
                getter,
                JsValue::Object(self.global_object),
                Vec::new(),
                steps,
                call_depth + 1,
            );
        }
        Ok(CallOutcome::Value(value))
    }

    fn write_binding(
        &mut self,
        start: EnvironmentId,
        name: &str,
        value: JsValue,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        match self.with_receiver(start, name, steps, call_depth)? {
            thrown @ CallOutcome::Thrown(_) => return Ok(thrown),
            CallOutcome::Value(object @ JsValue::Object(_)) => {
                return self.with_property(
                    "set",
                    vec![object, JsValue::String(name.into()), value],
                    steps,
                    call_depth,
                );
            }
            _ => {}
        }
        if let Some(JsValue::Object(id)) = self.heap[self.global_object.slot()].properties.get(name)
            && self.object(*id)?.kind == ObjectKind::AccessorDescriptor
            && self
                .find_binding_environment(start, name)
                .is_none_or(|env| {
                    env == self.global_env
                        && self.environments[env.slot()].bindings[name].declaration_kind
                            == VariableKind::Var
                })
        {
            if let Some(setter) = self.object(*id)?.properties.get("set").cloned() {
                return self.call_value(
                    setter,
                    JsValue::Object(self.global_object),
                    vec![value],
                    steps,
                    call_depth + 1,
                );
            }
            if self.environments[start.slot()].strict {
                return Err(JsError::type_error("global property has no setter"));
            }
        } else {
            self.assign_binding(start, name, value)?;
        }
        Ok(CallOutcome::Value(JsValue::Undefined))
    }

    fn load_binding(&self, start: EnvironmentId, name: &str) -> Result<&JsValue, JsError> {
        if let Some(environment) = self.find_binding_environment(start, name) {
            if self.environments[environment.slot()].kind == EnvironmentKind::Module
                && let Some(import) = self
                    .modules
                    .get(&environment)
                    .and_then(|m| m.imports.get(name))
            {
                return self.environments[import.0.slot()]
                    .bindings
                    .get(&import.1)
                    .map(|binding| &binding.value)
                    .ok_or_else(|| JsError::reference("uninitialized module binding"));
            }
            let binding = &self.environments[environment.slot()].bindings[name];
            if matches!(&binding.value, JsValue::Symbol(s) if s.id == UNINITIALIZED_PARAMETER) {
                return Err(JsError::reference(format!(
                    "uninitialized parameter {name}"
                )));
            }
            if name == "this"
                && matches!(&binding.value, JsValue::Symbol(s) if s.id == classes::UNINITIALIZED_THIS)
            {
                return Err(JsError::reference(
                    "must call super() before accessing this",
                ));
            }
            // A classic var global is a window property: writes through window
            // must be visible to bare-name reads without creating a second value.
            if environment == self.global_env
                && binding.declaration_kind == VariableKind::Var
                && let Some(value) = self.heap[self.global_object.slot()].properties.get(name)
            {
                return Ok(value);
            }
            return Ok(&binding.value);
        }
        // HTML classic global environment record includes the Window object.
        // This fixes actual page code such as `window.s = node; s.type = ...`.
        self.heap[self.global_object.slot()]
            .properties
            .get(name)
            .ok_or_else(|| JsError::reference(format!("{name} is not defined")))
    }

    fn assign_binding(
        &mut self,
        start: EnvironmentId,
        name: &str,
        value: JsValue,
    ) -> Result<(), JsError> {
        // Classic scripts currently execute in sloppy mode. An assignment
        // to an unresolvable reference creates a mutable global binding.
        let environment = if let Some(env) = self.find_binding_environment(start, name) {
            env
        } else if self.environments[start.slot()].strict {
            if self.heap[self.global_object.slot()]
                .properties
                .contains_key(name)
            {
                return self.set_property(&JsValue::Object(self.global_object), name, value);
            }
            return Err(JsError::reference(format!("{name} is not defined")));
        } else {
            self.install_global_binding(name, value, true, VariableKind::Var);
            return Ok(());
        };
        let binding = self.environments[environment.slot()]
            .bindings
            .get_mut(name)
            .expect("resolved environment must contain binding");
        if matches!(&binding.value, JsValue::Symbol(s) if s.id == UNINITIALIZED_PARAMETER) {
            return Err(JsError::reference(format!(
                "uninitialized parameter {name}"
            )));
        }
        if !binding.mutable {
            return Err(JsError::type_error(format!(
                "assignment to constant variable {name}"
            )));
        }
        let mirror =
            environment == self.global_env && binding.declaration_kind == VariableKind::Var;
        binding.value = value.clone();
        if mirror {
            self.heap[self.global_object.slot()]
                .properties
                .insert(name.to_owned(), value);
        }
        Ok(())
    }

    fn declare_binding(
        &mut self,
        current: EnvironmentId,
        name: &str,
        kind: VariableKind,
        has_initializer: bool,
        value: JsValue,
    ) -> Result<(), JsError> {
        let target = if kind == VariableKind::Var {
            self.nearest_var_environment(current)?
        } else {
            current
        };

        if let Some(existing) = self.environments[target.slot()].bindings.get_mut(name) {
            if kind == VariableKind::Var && existing.declaration_kind == VariableKind::Var {
                if has_initializer {
                    existing.value = value.clone();
                    if target == self.global_env {
                        self.heap[self.global_object.slot()]
                            .properties
                            .insert(name.to_owned(), value);
                    }
                }
                return Ok(());
            }
            return Err(JsError::syntax(
                0,
                format!("identifier {name} has already been declared"),
            ));
        }

        self.environments[target.slot()].bindings.insert(
            name.to_owned(),
            Binding {
                value: value.clone(),
                mutable: kind != VariableKind::Const,
                declaration_kind: kind,
            },
        );
        if target == self.global_env && kind == VariableKind::Var {
            let properties = &mut self.heap[self.global_object.slot()].properties;
            if has_initializer {
                properties.insert(name.to_owned(), value);
            } else {
                properties.entry(name.to_owned()).or_insert(value);
            }
        }
        Ok(())
    }

    fn find_binding_environment(&self, start: EnvironmentId, name: &str) -> Option<EnvironmentId> {
        let mut current = Some(start);
        let mut remaining = self.environments.len().saturating_add(1);
        while let Some(id) = current {
            if remaining == 0 {
                return None;
            }
            remaining -= 1;
            let environment = self
                .environments
                .get(id.slot())
                .filter(|env| env.alive && env.generation == id.generation())?;
            if environment.bindings.contains_key(name) {
                return Some(id);
            }
            current = environment.parent;
        }
        None
    }

    fn nearest_var_environment(&self, start: EnvironmentId) -> Result<EnvironmentId, JsError> {
        let mut current = Some(start);
        let mut remaining = self.environments.len().saturating_add(1);
        while let Some(id) = current {
            if remaining == 0 {
                break;
            }
            remaining -= 1;
            let environment = self
                .environments
                .get(id.slot())
                .filter(|env| env.alive && env.generation == id.generation())
                .ok_or_else(|| JsError::type_error("invalid lexical environment"))?;
            if matches!(
                environment.kind,
                EnvironmentKind::Global | EnvironmentKind::Function | EnvironmentKind::Module
            ) {
                return Ok(id);
            }
            current = environment.parent;
        }
        Err(JsError::type_error("missing function/global environment"))
    }

    fn allocate_environment(
        &mut self,
        parent: Option<EnvironmentId>,
        kind: EnvironmentKind,
    ) -> Result<EnvironmentId, JsError> {
        if self.environments.len() >= self.environment_budget && self.free_environments.is_empty() {
            return Err(JsError::execution_limit(format!(
                "runtime exceeded lexical environment budget of {}",
                self.environment_budget
            )));
        }
        if let Some(parent) = parent
            && !self.environment_is_live(parent)
        {
            return Err(JsError::type_error("invalid parent lexical environment"));
        }
        let strict = kind == EnvironmentKind::Module
            || parent.is_some_and(|id| self.environments[id.slot()].strict);
        let has_with = matches!(kind, EnvironmentKind::With(_))
            || parent.is_some_and(|id| self.environments[id.slot()].has_with);
        if let Some(slot) = self.free_environments.pop() {
            let generation = self.environments[slot].generation;
            self.environments[slot] = Environment {
                parent,
                kind,
                strict,
                has_with,
                bindings: HashMap::new(),
                alive: true,
                generation,
            };
            Ok(EnvironmentId::new(slot, generation))
        } else {
            let slot = self.environments.len();
            self.environments.push(Environment {
                parent,
                kind,
                strict,
                has_with,
                bindings: HashMap::new(),
                alive: true,
                generation: 0,
            });
            Ok(EnvironmentId::new(slot, 0))
        }
    }

    fn environment_is_live(&self, id: EnvironmentId) -> bool {
        self.environments
            .get(id.slot())
            .is_some_and(|env| env.alive && env.generation == id.generation())
    }

    fn parent_environment(&self, id: EnvironmentId) -> Result<EnvironmentId, JsError> {
        self.environments
            .get(id.slot())
            .filter(|env| env.alive && env.generation == id.generation())
            .and_then(|environment| environment.parent)
            .ok_or_else(|| JsError::type_error("cannot exit root lexical environment"))
    }

    fn define_property_builtin(&mut self, arguments: &[JsValue]) -> Result<JsValue, JsError> {
        let Some(JsValue::Object(target)) = arguments.first() else {
            return Err(JsError::type_error(
                "Object.defineProperty target must be an object",
            ));
        };
        if !matches!(
            self.object(*target)?.kind,
            ObjectKind::Ordinary | ObjectKind::Array | ObjectKind::Function
        ) {
            return Err(JsError::type_error(
                "Object.defineProperty on host objects is not supported",
            ));
        }
        let property = arguments.get(1).cloned().unwrap_or(JsValue::Undefined);
        let key = match property {
            JsValue::Symbol(symbol) => PropertyKey::Symbol(symbol.id),
            other => PropertyKey::Name(to_property_key(other)),
        };
        let Some(JsValue::Object(descriptor)) = arguments.get(2) else {
            return Err(JsError::type_error(
                "Object.defineProperty needs a descriptor object",
            ));
        };
        let receiver = JsValue::Object(*descriptor);
        let mut fields = HashMap::new();
        for name in [
            "value",
            "writable",
            "enumerable",
            "configurable",
            "get",
            "set",
        ] {
            if self.has_property(*descriptor, name)? {
                fields.insert(name, self.get_property(&receiver, name)?);
            }
        }
        let is_accessor = fields.contains_key("get") || fields.contains_key("set");
        let is_data = fields.contains_key("value") || fields.contains_key("writable");
        if is_accessor && is_data {
            return Err(JsError::type_error(
                "invalid mixed data/accessor descriptor",
            ));
        }
        if is_accessor {
            for name in ["get", "set"] {
                if let Some(value) = fields.get(name) {
                    match value {
                        JsValue::Undefined => {}
                        JsValue::Object(id) if self.object(*id)?.function.is_some() => {}
                        _ => {
                            return Err(JsError::type_error(
                                "accessor must be callable or undefined",
                            ));
                        }
                    }
                }
            }
        }
        if self.object(*target)?.kind == ObjectKind::Array
            && matches!(&key, PropertyKey::Name(name) if name == "length")
        {
            return Err(JsError::type_error(
                "array length descriptors are not implemented",
            ));
        }
        let old = {
            let obj = self.object(*target)?;
            match &key {
                PropertyKey::Name(name) => obj.properties.get(name).cloned(),
                PropertyKey::Symbol(id) => obj
                    .symbol_properties
                    .as_ref()
                    .and_then(|map| map.get(id))
                    .cloned(),
            }
        };
        if old.is_none() && !self.object(*target)?.extensible {
            return Err(JsError::type_error("cannot extend object"));
        }
        let old_flags = if old.is_some() {
            self.own_property_attributes(*target, &key)?
        } else {
            PropertyAttributes {
                writable: false,
                enumerable: false,
                configurable: false,
            }
        };
        let mut flags = old_flags;
        if let Some(value) = fields.get("writable") {
            flags.writable = value.is_truthy();
        }
        if let Some(value) = fields.get("enumerable") {
            flags.enumerable = value.is_truthy();
        }
        if let Some(value) = fields.get("configurable") {
            flags.configurable = value.is_truthy();
        }
        let old_accessor = match &old {
            Some(JsValue::Object(id)) => self.object(*id)?.kind == ObjectKind::AccessorDescriptor,
            _ => false,
        };
        let conversion =
            old.is_some() && ((old_accessor && is_data) || (!old_accessor && is_accessor));
        if old.is_some() && !old_flags.configurable {
            if flags.configurable || flags.enumerable != old_flags.enumerable || conversion {
                return Err(JsError::type_error(
                    "cannot reconfigure a non-configurable property",
                ));
            }
            if !old_accessor && !old_flags.writable {
                if flags.writable {
                    return Err(JsError::type_error(
                        "cannot make non-writable property writable",
                    ));
                }
                if let Some(value) = fields.get("value") {
                    let old_value = old
                        .as_ref()
                        .ok_or_else(|| JsError::type_error("missing own property"))?;
                    let same = match (old_value, value) {
                        (JsValue::Number(a), JsValue::Number(b)) => {
                            a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
                        }
                        _ => old_value == value,
                    };
                    if !same {
                        return Err(JsError::type_error(
                            "cannot change non-writable property value",
                        ));
                    }
                }
            }
            if old_accessor && is_accessor {
                let old_id = match old {
                    Some(JsValue::Object(id)) => id,
                    _ => unreachable!(),
                };
                for name in ["get", "set"] {
                    if let Some(value) = fields.get(name) {
                        let old_value = self
                            .object(old_id)?
                            .properties
                            .get(name)
                            .cloned()
                            .unwrap_or(JsValue::Undefined);
                        if &old_value != value {
                            return Err(JsError::type_error(
                                "cannot replace non-configurable accessor",
                            ));
                        }
                    }
                }
            }
        }
        let next = if is_accessor || (old_accessor && !is_data) {
            let mut accessor_fields = HashMap::new();
            for name in ["get", "set"] {
                let value = fields
                    .get(name)
                    .cloned()
                    .or_else(|| {
                        if let Some(JsValue::Object(id)) = &old {
                            self.object(*id)
                                .ok()
                                .and_then(|obj| obj.properties.get(name).cloned())
                        } else {
                            None
                        }
                    })
                    .unwrap_or(JsValue::Undefined);
                accessor_fields.insert(name.into(), value);
            }
            let desc = self.allocate_object(
                ObjectKind::AccessorDescriptor,
                Some(self.object_prototype),
                accessor_fields,
            )?;
            JsValue::Object(desc)
        } else {
            fields.remove("value").or(old).unwrap_or(JsValue::Undefined)
        };
        // Always install values before metadata; a thrown capacity limit must
        // not leave an incorrectly writable property behind.
        self.set_property_attributes(*target, key.clone(), flags)?;
        match key {
            PropertyKey::Name(name) => {
                self.note_key(*target, &name);
                self.object_mut(*target)?.properties.insert(name, next);
            }
            PropertyKey::Symbol(id) => {
                self.note_symbol(*target, id);
                let obj = self.object_mut(*target)?;
                obj.symbol_properties
                    .get_or_insert_with(|| Box::new(HashMap::new()))
                    .insert(id, next);
            }
        }
        Ok(JsValue::Object(*target))
    }

    // Test descriptor presence without evaluating getters or walking prototypes.
    fn has_own_property(&self, receiver: &JsValue, key: JsValue) -> Result<bool, JsError> {
        let string = match receiver {
            JsValue::Null | JsValue::Undefined => {
                return Err(JsError::type_error("cannot inspect null or undefined"));
            }
            JsValue::Object(id) => {
                let object = self.object(*id)?;
                if let JsValue::Symbol(symbol) = &key {
                    return Ok(object
                        .symbol_properties
                        .as_ref()
                        .is_some_and(|map| map.contains_key(&symbol.id)));
                }
                if object.properties.contains_key(&key.to_js_string()) {
                    return Ok(true);
                }
                self.boxed_values.get(id)
            }
            primitive => Some(primitive),
        };
        let Some(JsValue::String(text)) = string else {
            return Ok(false);
        };
        let key = to_property_key(key);
        Ok(key == "length"
            || array_index(&key)
                .is_some_and(|index| (index as usize) < text.encode_utf16().count()))
    }

    fn own_property_attributes(
        &self,
        id: ObjectId,
        key: &PropertyKey,
    ) -> Result<PropertyAttributes, JsError> {
        let object = self.object(id)?;
        if let Some(found) = object
            .attributes
            .as_ref()
            .and_then(|attributes| attributes.get(key))
        {
            return Ok(*found);
        }
        if object.kind == ObjectKind::Function
            && matches!(key,PropertyKey::Name(name) if matches!(name.as_str(),"name"|"length"))
        {
            return Ok(PropertyAttributes {
                enumerable: false,
                writable: false,
                configurable: true,
            });
        }
        if object.kind == ObjectKind::RegExp
            && matches!(key, PropertyKey::Name(name) if matches!(name.as_str(),
                "source" | "flags" | "sticky" | "multiline" | "dotAll" | "unicode" |
                "global" | "ignoreCase" | "lastIndex" | "test" | "exec"))
        {
            return Ok(PropertyAttributes {
                enumerable: false,
                ..PropertyAttributes::default()
            });
        }
        if object.kind == ObjectKind::Array
            && matches!(key, PropertyKey::Name(name) if name == "length")
        {
            return Ok(PropertyAttributes {
                writable: true,
                enumerable: false,
                configurable: false,
            });
        }
        Ok(PropertyAttributes::default())
    }

    fn set_property_attributes(
        &mut self,
        id: ObjectId,
        key: PropertyKey,
        flags: PropertyAttributes,
    ) -> Result<(), JsError> {
        let is_special = self.object(id)?.kind == ObjectKind::Array
            && matches!(&key, PropertyKey::Name(name) if name == "length");
        let defaults = if is_special {
            PropertyAttributes {
                writable: true,
                enumerable: false,
                configurable: false,
            }
        } else {
            PropertyAttributes::default()
        };
        let object = self.object_mut(id)?;
        let function_meta = object.kind == ObjectKind::Function
            && matches!(&key,PropertyKey::Name(name) if matches!(name.as_str(),"name"|"length"));
        if flags == defaults && !function_meta {
            if let Some(attributes) = &mut object.attributes {
                attributes.remove(&key);
                if attributes.is_empty() {
                    object.attributes = None;
                }
            }
        } else {
            let attributes = object
                .attributes
                .get_or_insert_with(|| Box::new(HashMap::new()));
            if attributes.len() >= 4096 && !attributes.contains_key(&key) {
                return Err(JsError::execution_limit(
                    "property descriptor capacity exceeded",
                ));
            }
            attributes.insert(key, flags);
        }
        Ok(())
    }

    /// Literal definitions and spread create own properties directly. An
    /// inherited setter, including __proto__, must never run for these writes.
    fn define_literal_property(
        &mut self,
        target: ObjectId,
        key: PropertyKey,
        mut value: JsValue,
        kind: ObjectPropertyKind,
    ) -> Result<(), JsError> {
        let object = self.object(target)?;
        let previous = match &key {
            PropertyKey::Name(name) => object.properties.get(name),
            PropertyKey::Symbol(id) => object.symbol_properties.as_ref().and_then(|m| m.get(id)),
        };
        if previous.is_none()
            && object.properties.len() + object.symbol_properties.as_ref().map_or(0, |m| m.len())
                >= 4096
        {
            return Err(JsError::execution_limit(
                "object literal property budget exceeded",
            ));
        }
        if matches!(
            kind,
            ObjectPropertyKind::Getter | ObjectPropertyKind::Setter
        ) {
            let descriptor = match previous {
                Some(JsValue::Object(id))
                    if self.object(*id)?.kind == ObjectKind::AccessorDescriptor =>
                {
                    *id
                }
                _ => self.allocate_object(ObjectKind::AccessorDescriptor, None, HashMap::new())?,
            };
            let slot = if kind == ObjectPropertyKind::Getter {
                "get"
            } else {
                "set"
            };
            self.object_mut(descriptor)?
                .properties
                .insert(slot.into(), value);
            value = JsValue::Object(descriptor);
        }
        match &key {
            PropertyKey::Name(name) => self.note_key(target, name),
            PropertyKey::Symbol(id) => self.note_symbol(target, *id),
        }
        let object = self.object_mut(target)?;
        match key {
            PropertyKey::Name(name) => {
                object.properties.insert(name, value);
            }
            PropertyKey::Symbol(id) => {
                object
                    .symbol_properties
                    .get_or_insert_with(Default::default)
                    .insert(id, value);
            }
        }
        Ok(())
    }

    fn copy_data_properties(
        &mut self,
        target: ObjectId,
        source: JsValue,
        excluded: &[PropertyKey],
    ) -> Result<(), JsError> {
        match source {
            JsValue::Object(id) => {
                // Snapshot names before getters run, then recheck each current
                // own descriptor. A getter may remove a later property.
                let donor = self.object(id)?;
                let count = donor.properties.len()
                    + donor.symbol_properties.as_ref().map_or(0, |m| m.len());
                if count > 4096 {
                    return Err(JsError::execution_limit(
                        "object spread property budget exceeded",
                    ));
                }
                let mut keys = Vec::with_capacity(count);
                for name in self.own_names(&source, true)? {
                    if !(donor.kind == ObjectKind::Array && name == "length") {
                        keys.push(PropertyKey::Name(name));
                    }
                }
                if let Some(symbols) = &donor.symbol_properties {
                    keys.extend(symbols.keys().copied().map(PropertyKey::Symbol));
                }
                for key in keys {
                    if excluded.contains(&key)
                        || !self.own_property_attributes(id, &key)?.enumerable
                    {
                        continue;
                    }
                    let item = match &key {
                        PropertyKey::Name(name)
                            if self.object(id)?.properties.contains_key(name) =>
                        {
                            self.get_property(&source, name)?
                        }
                        PropertyKey::Symbol(symbol)
                            if self
                                .object(id)?
                                .symbol_properties
                                .as_ref()
                                .is_some_and(|m| m.contains_key(symbol)) =>
                        {
                            self.get_symbol_property(
                                &source,
                                &JsSymbol {
                                    id: *symbol,
                                    description: None,
                                },
                            )?
                        }
                        _ => continue,
                    };
                    self.define_literal_property(target, key, item, ObjectPropertyKind::Data)?;
                }
            }
            JsValue::String(_) | JsValue::Utf16(_) => {
                for (index, unit) in source.units().into_iter().enumerate() {
                    if index >= 4096 {
                        return Err(JsError::execution_limit(
                            "string spread property budget exceeded",
                        ));
                    }
                    let key = PropertyKey::Name(index.to_string());
                    if !excluded.contains(&key) {
                        self.define_literal_property(
                            target,
                            key,
                            JsValue::from_units(vec![unit]),
                            ObjectPropertyKind::Data,
                        )?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn get_symbol_property(
        &mut self,
        target: &JsValue,
        symbol: &JsSymbol,
    ) -> Result<JsValue, JsError> {
        self.read_symbol(target, symbol, None)
    }

    fn read_symbol(
        &mut self,
        target: &JsValue,
        symbol: &JsSymbol,
        accessor: Option<&mut Option<JsValue>>,
    ) -> Result<JsValue, JsError> {
        let value = self.lookup_symbol_property(target, symbol)?;
        if let JsValue::Object(id) = value
            && self.object(id)?.kind == ObjectKind::AccessorDescriptor
        {
            return match self.object(id)?.properties.get("get").cloned() {
                Some(getter) => self.resolve_getter(getter, target, accessor),
                None if classes::private_symbol(symbol) => {
                    Err(JsError::type_error("private getter is missing"))
                }
                None => Ok(JsValue::Undefined),
            };
        }
        Ok(value)
    }

    fn lookup_symbol_property(
        &self,
        target: &JsValue,
        symbol: &JsSymbol,
    ) -> Result<JsValue, JsError> {
        if classes::private_symbol(symbol) {
            if let JsValue::Object(id) = target
                && let Some(value) = self
                    .object(*id)?
                    .symbol_properties
                    .as_ref()
                    .and_then(|p| p.get(&symbol.id))
            {
                return Ok(value.clone());
            }
            return Err(JsError::type_error(
                "receiver does not declare this private member",
            ));
        }
        let JsValue::Object(id) = target else {
            return if matches!(target, JsValue::Null | JsValue::Undefined) {
                Err(JsError::type_error(
                    "cannot read symbol property of null or undefined",
                ))
            } else {
                Ok(JsValue::Undefined)
            };
        };
        let mut current = Some(*id);
        let mut remaining = self.heap.len().saturating_add(1);
        while let Some(id) = current {
            if remaining == 0 {
                return Err(JsError::type_error("cyclic prototype chain"));
            }
            remaining -= 1;
            let object = self.object(id)?;
            if let Some(value) = object
                .symbol_properties
                .as_ref()
                .and_then(|properties| properties.get(&symbol.id))
            {
                return Ok(value.clone());
            }
            current = object.prototype;
        }
        Ok(JsValue::Undefined)
    }

    fn has_symbol_property(&self, start: ObjectId, symbol: &JsSymbol) -> Result<bool, JsError> {
        if classes::private_symbol(symbol) {
            return Ok(self
                .object(start)?
                .symbol_properties
                .as_ref()
                .is_some_and(|p| p.contains_key(&symbol.id)));
        }
        let mut current = Some(start);
        let mut remaining = self.heap.len().saturating_add(1);
        while let Some(id) = current {
            if remaining == 0 {
                return Err(JsError::type_error("cyclic prototype chain"));
            }
            remaining -= 1;
            let object = self.object(id)?;
            if object
                .symbol_properties
                .as_ref()
                .is_some_and(|properties| properties.contains_key(&symbol.id))
            {
                return Ok(true);
            }
            current = object.prototype;
        }
        Ok(false)
    }

    fn note_symbol(&mut self, owner: ObjectId, symbol: u64) {
        if !self.symbol_order.contains_key(&(owner, symbol)) {
            self.key_serial = self.key_serial.saturating_add(1);
            self.symbol_order.insert((owner, symbol), self.key_serial);
        }
    }

    fn set_symbol_property(
        &mut self,
        target: &JsValue,
        symbol: &JsSymbol,
        value: JsValue,
    ) -> Result<(), JsError> {
        let JsValue::Object(id) = target else {
            return Err(JsError::type_error(
                "symbol property assignment requires an object",
            ));
        };
        if self.object(*id)?.kind == ObjectKind::Location {
            return Err(JsError::type_error("location navigation is not supported"));
        }
        if let JsValue::Object(descriptor) = self.lookup_symbol_property(target, symbol)?
            && self.object(descriptor)?.kind == ObjectKind::AccessorDescriptor
        {
            if let Some(setter) = self.object(descriptor)?.properties.get("set").cloned() {
                self.call_accessor(setter, target.clone(), vec![value])?;
            } else if classes::private_symbol(symbol) {
                return Err(JsError::type_error("private setter is missing"));
            }
            return Ok(());
        }
        let present = self
            .object(*id)?
            .symbol_properties
            .as_ref()
            .is_some_and(|map| map.contains_key(&symbol.id));
        if !present && !self.object(*id)?.extensible {
            return Ok(());
        }
        if present
            && !self
                .own_property_attributes(*id, &PropertyKey::Symbol(symbol.id))?
                .writable
        {
            if classes::private_symbol(symbol) {
                return Err(JsError::type_error("private method is not writable"));
            }
            return Ok(());
        }
        let object = self.object_mut(*id)?;
        let properties = object
            .symbol_properties
            .get_or_insert_with(|| Box::new(HashMap::new()));
        if properties.len() >= 4096 && !properties.contains_key(&symbol.id) {
            return Err(JsError::execution_limit(
                "symbol property capacity exceeded",
            ));
        }
        properties.insert(symbol.id, value);
        self.note_symbol(*id, symbol.id);
        Ok(())
    }

    fn resolve_getter(
        &mut self,
        getter: JsValue,
        target: &JsValue,
        accessor: Option<&mut Option<JsValue>>,
    ) -> Result<JsValue, JsError> {
        if let Some(out) = accessor {
            *out = Some(getter);
            Ok(JsValue::Undefined)
        } else {
            self.call_accessor(getter, target.clone(), Vec::new())
        }
    }

    pub fn get_property(&mut self, target: &JsValue, key: &str) -> Result<JsValue, JsError> {
        self.read_property(target, key, None)
    }

    fn read_property(
        &mut self,
        target: &JsValue,
        key: &str,
        accessor: Option<&mut Option<JsValue>>,
    ) -> Result<JsValue, JsError> {
        match target {
            JsValue::Object(id) => {
                let kind = self.object(*id)?.kind;
                if kind == ObjectKind::InertNode
                    && let Some(value) = self.inert_property(*id, key)?
                {
                    return Ok(value);
                }
                if kind == ObjectKind::TypedArray
                    && let Some(i) = buffers::element(key)
                {
                    return Ok(self.buffers.get(*id, i));
                }
                if matches!(key, "caller" | "arguments") && self.is_strict_function(target) {
                    return Err(JsError::type_error("restricted strict function property"));
                }
                if let ObjectKind::ModuleNamespace(owner) = kind {
                    return self.module_property(owner, key);
                }
                if let Some(getter) = self.accessor_at(*id, key, "get")? {
                    return match getter {
                        Some(function) => self.resolve_getter(function, target, accessor),
                        None => Ok(JsValue::Undefined),
                    };
                }
                let event_like = kind == ObjectKind::DomEvent
                    || self
                        .object(*id)?
                        .properties
                        .contains_key("__stopPropagation");
                if event_like && key == "srcElement" {
                    return Ok(self
                        .object(*id)?
                        .properties
                        .get("target")
                        .cloned()
                        .unwrap_or(JsValue::Null));
                }
                if event_like && key == "cancelBubble" {
                    return Ok(JsValue::Boolean(
                        self.object(*id)?
                            .properties
                            .get("__stopPropagation")
                            .is_some_and(JsValue::is_truthy),
                    ));
                }
                if event_like && key == "returnValue" {
                    let prevented = self
                        .object(*id)?
                        .properties
                        .get("defaultPrevented")
                        .is_some_and(JsValue::is_truthy);
                    return Ok(JsValue::Boolean(!prevented));
                }
                match kind {
                    ObjectKind::DomEvent if key == "returnValue" => {
                        let prevented = self
                            .object(*id)?
                            .properties
                            .get("defaultPrevented")
                            .is_some_and(JsValue::is_truthy);
                        return Ok(JsValue::Boolean(!prevented));
                    }
                    ObjectKind::DomElement(node)
                    | ObjectKind::DomCharacterData(node)
                    | ObjectKind::DomFragment(node) => {
                        if matches!(kind, ObjectKind::DomFragment(_)) {
                            match key {
                                "nodeType" => return Ok(JsValue::Number(11.0)),
                                "nodeName" => {
                                    return Ok(JsValue::String("#document-fragment".into()));
                                }
                                "nodeValue" => return Ok(JsValue::Null),
                                "tagName" => return Ok(JsValue::Undefined),
                                _ => {}
                            }
                        }
                        if matches!(key, "width" | "height")
                            && matches!(kind, ObjectKind::DomElement(_))
                            && self.dom_tags.get(&node).is_some_and(|tag| tag == "canvas")
                        {
                            let (width, height) = self.canvas_dimensions(node);
                            return Ok(JsValue::Number(
                                if key == "width" { width } else { height } as f64,
                            ));
                        }
                        if matches!(kind, ObjectKind::DomElement(_))
                            && matches!(
                                key,
                                "selectionStart" | "selectionEnd" | "selectionDirection"
                            )
                        {
                            if let Some((start, end, direction)) = self.dom_control_selection(node)
                            {
                                return Ok(match key {
                                    "selectionStart" => JsValue::Number(start as f64),
                                    "selectionEnd" => JsValue::Number(end as f64),
                                    _ => JsValue::String(
                                        match direction {
                                            1 => "forward",
                                            2 => "backward",
                                            _ => "none",
                                        }
                                        .into(),
                                    ),
                                });
                            }
                            if self
                                .dom_tags
                                .get(&node)
                                .is_some_and(|tag| tag == "input" || tag == "textarea")
                            {
                                return Ok(JsValue::Null);
                            }
                        }
                        if matches!(key, "value" | "selected" | "selectedIndex" | "length")
                            && let Some(value) = self.select_property(node, key)
                        {
                            return Ok(value);
                        }
                        if key == "checked"
                            && self.dom_tags.get(&node).is_some_and(|s| s == "input")
                        {
                            return Ok(JsValue::Boolean(self.input_checked(node)));
                        }
                        if let Some(attribute) = self.boolean_attribute(node, key) {
                            return Ok(JsValue::Boolean(
                                self.dom_attributes
                                    .get(&node)
                                    .is_some_and(|attrs| attrs.contains_key(attribute)),
                            ));
                        }
                        if key == "value"
                            && matches!(kind, ObjectKind::DomElement(_))
                            && self
                                .dom_tags
                                .get(&node)
                                .is_some_and(|tag| tag == "input" || tag == "textarea")
                        {
                            return Ok(JsValue::String(
                                self.dom_attributes
                                    .get(&node)
                                    .and_then(|attrs| attrs.get("value"))
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        if self
                                            .dom_tags
                                            .get(&node)
                                            .is_some_and(|tag| tag == "textarea")
                                        {
                                            self.dom_text.get(&node).cloned().unwrap_or_default()
                                        } else if self.checkable_input(node) {
                                            "on".to_owned()
                                        } else {
                                            String::new()
                                        }
                                    }),
                            ));
                        }
                        if key == "scrollTop" && matches!(kind, ObjectKind::DomElement(_)) {
                            return Ok(JsValue::Number(
                                self.dom_scroll_tops.get(&node).copied().unwrap_or(0) as f64,
                            ));
                        }
                        if key == "namespaceURI" {
                            return Ok(match kind {
                                ObjectKind::DomElement(_) => self
                                    .dom_namespaces
                                    .get(&node)
                                    .cloned()
                                    .flatten()
                                    .map_or(JsValue::Null, JsValue::String),
                                _ => JsValue::Null,
                            });
                        }
                        if key == "localName" && matches!(kind, ObjectKind::DomElement(_)) {
                            let local = self
                                .dom_tags
                                .get(&node)
                                .map_or("", |tag| tag.rsplit(':').next().unwrap_or(""));
                            return Ok(JsValue::String(local.to_owned()));
                        }
                        if key == "prefix" && matches!(kind, ObjectKind::DomElement(_)) {
                            return Ok(self
                                .dom_tags
                                .get(&node)
                                .and_then(|tag| tag.split_once(':'))
                                .map_or(JsValue::Null, |(prefix, _)| {
                                    JsValue::String(prefix.to_owned())
                                }));
                        }
                        if matches!(key, "nodeName" | "tagName") {
                            if matches!(kind, ObjectKind::DomCharacterData(_)) {
                                return if key == "nodeName" {
                                    Ok(JsValue::String(
                                        if self.dom_comment_nodes.contains(&node) {
                                            "#comment"
                                        } else {
                                            "#text"
                                        }
                                        .into(),
                                    ))
                                } else {
                                    Ok(JsValue::Undefined)
                                };
                            }
                            let name = self.dom_tags.get(&node).cloned().unwrap_or_default();
                            let name = if self.dom_namespaces.get(&node).and_then(Option::as_deref)
                                == Some("http://www.w3.org/1999/xhtml")
                            {
                                name.to_ascii_uppercase()
                            } else {
                                name
                            };
                            return Ok(JsValue::String(name));
                        }
                        if key == "isConnected" {
                            let mut cursor = Some(node);
                            for _ in 0..=20_000 {
                                let Some(current) = cursor else {
                                    return Ok(JsValue::Boolean(false));
                                };
                                if current == 0 {
                                    return Ok(JsValue::Boolean(true));
                                }
                                cursor = self.dom_pending_parents.get(&current).copied();
                            }
                            return Err(JsError::execution_limit("DOM ancestor depth exceeded"));
                        }
                        if key == "previousSibling" || key == "nextSibling" {
                            let parent = self.dom_pending_parents.get(&node).copied();
                            let siblings = parent.and_then(|parent| self.dom_children.get(&parent));
                            let idx = siblings
                                .and_then(|siblings| siblings.iter().position(|&n| n == node));
                            let other = match (siblings, idx) {
                                (Some(siblings), Some(idx))
                                    if key == "previousSibling" && idx > 0 =>
                                {
                                    siblings.get(idx - 1).copied()
                                }
                                (Some(siblings), Some(idx)) if key == "nextSibling" => {
                                    siblings.get(idx + 1).copied()
                                }
                                _ => None,
                            };
                            return match other {
                                Some(other) => self.dom_any_node_object(other).map(JsValue::Object),
                                None => Ok(JsValue::Null),
                            };
                        }
                        if key == "nodeValue" && matches!(kind, ObjectKind::DomElement(_)) {
                            return Ok(JsValue::Null);
                        }
                        if key == "ownerDocument" {
                            return Ok(self
                                .dom_document
                                .map(JsValue::Object)
                                .unwrap_or(JsValue::Null));
                        }
                        if key == "length" && matches!(kind, ObjectKind::DomCharacterData(_)) {
                            return Ok(JsValue::Number(
                                self.dom_text
                                    .get(&node)
                                    .map_or(0, |value| value.encode_utf16().count())
                                    as f64,
                            ));
                        }
                        if key == "parentNode" {
                            return match self.dom_pending_parents.get(&node).copied() {
                                Some(parent) if parent == 0 && self.dom_document.is_some() => {
                                    Ok(JsValue::Object(self.dom_document.expect("present")))
                                }
                                Some(parent) => {
                                    self.dom_any_node_object(parent).map(JsValue::Object)
                                }
                                None => Ok(JsValue::Null),
                            };
                        }
                        if key == "parentElement" {
                            return match self.dom_pending_parents.get(&node).copied() {
                                Some(parent) if self.dom_tags.contains_key(&parent) => {
                                    self.dom_element_object(parent).map(JsValue::Object)
                                }
                                _ => Ok(JsValue::Null),
                            };
                        }
                        if key == "childNodes" {
                            return self.dom_node_list_object(node).map(JsValue::Object);
                        }
                        if matches!(kind, ObjectKind::DomElement(_) | ObjectKind::DomFragment(_)) {
                            if key == "children" {
                                return self.dom_html_collection_object(node).map(JsValue::Object);
                            }
                            if key == "childElementCount" {
                                let children = self.dom_children.get(&node);
                                let count = children.map_or(0, |children| {
                                    children
                                        .iter()
                                        .filter(|id| self.dom_tags.contains_key(id))
                                        .count()
                                });
                                return Ok(JsValue::Number(count as f64));
                            }
                            if key == "firstElementChild" || key == "lastElementChild" {
                                let children = self.dom_children.get(&node);
                                let child = if key == "firstElementChild" {
                                    children.and_then(|children| {
                                        children
                                            .iter()
                                            .copied()
                                            .find(|id| self.dom_tags.contains_key(id))
                                    })
                                } else {
                                    children.and_then(|children| {
                                        children
                                            .iter()
                                            .rev()
                                            .copied()
                                            .find(|id| self.dom_tags.contains_key(id))
                                    })
                                };
                                return match child {
                                    Some(child) => {
                                        self.dom_any_node_object(child).map(JsValue::Object)
                                    }
                                    None => Ok(JsValue::Null),
                                };
                            }
                            if key == "previousElementSibling" || key == "nextElementSibling" {
                                let parent = self.dom_pending_parents.get(&node).copied();
                                let siblings =
                                    parent.and_then(|parent| self.dom_children.get(&parent));
                                let other = siblings.and_then(|siblings| {
                                    let index = siblings.iter().position(|&other| other == node)?;
                                    if key == "previousElementSibling" {
                                        siblings[..index]
                                            .iter()
                                            .rev()
                                            .copied()
                                            .find(|other| self.dom_tags.contains_key(other))
                                    } else {
                                        siblings[index + 1..]
                                            .iter()
                                            .copied()
                                            .find(|other| self.dom_tags.contains_key(other))
                                    }
                                });
                                return match other {
                                    Some(other) => {
                                        self.dom_any_node_object(other).map(JsValue::Object)
                                    }
                                    None => Ok(JsValue::Null),
                                };
                            }
                        }
                        if key == "firstChild" || key == "lastChild" {
                            let children = self.dom_children.get(&node);
                            let child = if key == "firstChild" {
                                children.and_then(|c| c.first()).copied()
                            } else {
                                children.and_then(|c| c.last()).copied()
                            };
                            return match child {
                                Some(child) => self.dom_any_node_object(child).map(JsValue::Object),
                                None => Ok(JsValue::Null),
                            };
                        }
                        if key == "nodeType" {
                            return Ok(JsValue::Number(
                                if self.dom_comment_nodes.contains(&node) {
                                    8.0
                                } else if matches!(kind, ObjectKind::DomCharacterData(_)) {
                                    3.0
                                } else {
                                    1.0
                                },
                            ));
                        }
                        if key == "className" && matches!(kind, ObjectKind::DomElement(_)) {
                            return Ok(JsValue::String(
                                self.dom_attributes
                                    .get(&node)
                                    .and_then(|attrs| attrs.get("class"))
                                    .cloned()
                                    .unwrap_or_default(),
                            ));
                        }
                        if key == "classList" && matches!(kind, ObjectKind::DomElement(_)) {
                            return self.dom_class_list_object(node).map(JsValue::Object);
                        }
                        if key == "style" && matches!(kind, ObjectKind::DomElement(_)) {
                            return self.dom_style_object(node).map(JsValue::Object);
                        }
                        if matches!(kind, ObjectKind::DomElement(_))
                            && self.dom_tags.get(&node).is_some_and(|tag| tag == "img")
                            && matches!(key, "src" | "alt" | "width" | "height")
                        {
                            let attribute = self
                                .dom_attributes
                                .get(&node)
                                .and_then(|attrs| attrs.get(key))
                                .map(String::as_str)
                                .unwrap_or("");
                            return if key == "width" || key == "height" {
                                Ok(JsValue::Number(attribute.parse::<f64>().unwrap_or(0.0)))
                            } else {
                                Ok(JsValue::String(attribute.to_owned()))
                            };
                        }
                    }
                    ObjectKind::DomClassList(node) => {
                        let tokens = self.class_tokens(node);
                        if key == "length" {
                            return Ok(JsValue::Number(tokens.len() as f64));
                        }
                        if key == "value" {
                            return Ok(JsValue::String(
                                self.dom_attributes
                                    .get(&node)
                                    .and_then(|attrs| attrs.get("class"))
                                    .cloned()
                                    .unwrap_or_default(),
                            ));
                        }
                        if let Ok(index) = key.parse::<usize>() {
                            return Ok(tokens
                                .get(index)
                                .cloned()
                                .map(JsValue::String)
                                .unwrap_or(JsValue::Undefined));
                        }
                    }
                    ObjectKind::DomStyle(node) => {
                        if key == "cssText" {
                            return Ok(JsValue::String(
                                self.dom_attributes
                                    .get(&node)
                                    .and_then(|attrs| attrs.get("style"))
                                    .cloned()
                                    .unwrap_or_default(),
                            ));
                        }
                        if !matches!(key, "setProperty" | "getPropertyValue" | "removeProperty") {
                            let name = Self::style_property_name(key);
                            let value = self
                                .dom_style_declarations(node)
                                .into_iter()
                                .find(|(name_key, _)| name_key == &name)
                                .map_or_else(String::new, |(_, value)| value);
                            return Ok(JsValue::String(value));
                        }
                    }
                    ObjectKind::DomHtmlCollection(node) => {
                        if key == "length" {
                            return Ok(JsValue::Number(
                                self.html_collection_nodes(node).len() as f64
                            ));
                        }
                        if let Ok(index) = key.parse::<usize>() {
                            return match self.html_collection_nodes(node).get(index).copied() {
                                Some(child) => self.dom_any_node_object(child).map(JsValue::Object),
                                None => Ok(JsValue::Undefined),
                            };
                        }
                        if !matches!(key, "item" | "namedItem")
                            && let Some(child) = self.html_collection_named(node, key)
                        {
                            return self.dom_any_node_object(child).map(JsValue::Object);
                        }
                    }
                    ObjectKind::DomQueryNodeList => {
                        let nodes = self.dom_query_lists.get(id);
                        if key == "length" {
                            return Ok(JsValue::Number(nodes.map_or(0, Vec::len) as f64));
                        }
                        if let Ok(index) = key.parse::<usize>() {
                            return match nodes.and_then(|nodes| nodes.get(index)).copied() {
                                Some(node) => self.dom_any_node_object(node).map(JsValue::Object),
                                None => Ok(JsValue::Undefined),
                            };
                        }
                    }
                    ObjectKind::DomTagCollection => {
                        let (root, tag) = self
                            .dom_tag_collections
                            .get(id)
                            .ok_or_else(|| JsError::type_error("missing tag collection"))?;
                        let matching = self.elements_by_tag(*root, tag);
                        if key == "length" {
                            return Ok(JsValue::Number(matching.len() as f64));
                        }
                        if let Ok(index) = key.parse::<usize>() {
                            return match matching.get(index).copied() {
                                Some(node) => self.dom_any_node_object(node).map(JsValue::Object),
                                None => Ok(JsValue::Undefined),
                            };
                        }
                    }
                    ObjectKind::DomNodeList(node) => {
                        let children = self.dom_children.get(&node);
                        if key == "length" {
                            return Ok(JsValue::Number(children.map_or(0, Vec::len) as f64));
                        }
                        if let Ok(index) = key.parse::<usize>() {
                            let child = children.and_then(|c| c.get(index)).copied();
                            return match child {
                                Some(child) => self.dom_any_node_object(child).map(JsValue::Object),
                                None => Ok(JsValue::Undefined),
                            };
                        }
                    }
                    _ => {}
                }
                if key == "length"
                    && let Some(JsValue::String(value)) = self.boxed_values.get(id)
                {
                    return Ok(JsValue::Number(value.encode_utf16().count() as f64));
                }
                if matches!(key, "textContent" | "nodeValue" | "data")
                    && let ObjectKind::DomCharacterData(node) = self.object(*id)?.kind
                {
                    return Ok(JsValue::String(
                        self.dom_text.get(&node).cloned().unwrap_or_default(),
                    ));
                }
                if key == "textContent"
                    && let ObjectKind::DomElement(node) = self.object(*id)?.kind
                {
                    return Ok(JsValue::String(
                        self.dom_text.get(&node).cloned().unwrap_or_default(),
                    ));
                }
                if key == "__proto__" {
                    let object = self.object(*id)?;
                    if let Some(value) = object.properties.get(key) {
                        return Ok(value.clone());
                    }
                    return Ok(object
                        .prototype
                        .map(JsValue::Object)
                        .unwrap_or(JsValue::Null));
                }
                self.get_object_property(*id, key)
            }
            JsValue::Utf16(units) => {
                if key == "length" {
                    return Ok(JsValue::Number(units.len() as f64));
                }
                if let Some(index) = array_index(key)
                    && let Some(&v) = units.get(index as usize)
                {
                    return Ok(JsValue::from_units(vec![v]));
                }
                self.get_property(&JsValue::String(String::new()), key)
            }
            JsValue::String(value) if key == "length" => {
                Ok(JsValue::Number(value.encode_utf16().count() as f64))
            }
            JsValue::String(value) => {
                if let Some(index) = array_index(key)
                    && let Some(unit) = value.encode_utf16().nth(index as usize)
                {
                    return Ok(JsValue::from_units(vec![unit]));
                }
                let Some(JsValue::Object(string_ctor)) = self.global("String") else {
                    return Ok(JsValue::Undefined);
                };
                let JsValue::Object(prototype) =
                    self.get_object_property(*string_ctor, "prototype")?
                else {
                    return Ok(JsValue::Undefined);
                };
                self.get_object_property(prototype, key)
            }
            JsValue::Symbol(symbol) => {
                if key == "description" {
                    return Ok(symbol
                        .description
                        .clone()
                        .map_or(JsValue::Undefined, JsValue::String));
                }
                let Some(JsValue::Object(constructor)) = self.global("Symbol").cloned() else {
                    return Ok(JsValue::Undefined);
                };
                let JsValue::Object(prototype) =
                    self.get_object_property(constructor, "prototype")?
                else {
                    return Ok(JsValue::Undefined);
                };
                self.get_object_property(prototype, key)
            }
            JsValue::Null | JsValue::Undefined => {
                let diagnostic = if std::env::var_os("OPBROWSER_JS_ERROR_CONTEXT").as_deref()
                    == Some(std::ffi::OsStr::new("1"))
                {
                    let name = key
                        .chars()
                        .filter(|character| character.is_ascii_alphanumeric() || *character == '_')
                        .take(48)
                        .collect::<String>();
                    format!("cannot read properties of null or undefined (property {name})")
                } else {
                    "cannot read properties of null or undefined".to_owned()
                };
                Err(JsError::type_error(diagnostic))
            }
            JsValue::Number(_) | JsValue::Boolean(_) | JsValue::BigInt(_) => {
                let class = if matches!(target, JsValue::Number(_)) {
                    "Number"
                } else if matches!(target, JsValue::BigInt(_)) {
                    "BigInt"
                } else {
                    "Boolean"
                };
                if let Some(JsValue::Object(constructor)) = self.global(class)
                    && let JsValue::Object(proto) =
                        self.get_object_property(*constructor, "prototype")?
                {
                    self.get_object_property(proto, key)
                } else {
                    Ok(JsValue::Undefined)
                }
            }
        }
    }

    fn set_property(&mut self, target: &JsValue, key: &str, value: JsValue) -> Result<(), JsError> {
        let JsValue::Object(id) = target else {
            return match target {
                JsValue::Null | JsValue::Undefined => Err(JsError::type_error(
                    "cannot set properties of null or undefined",
                )),
                _ => Err(JsError::type_error(
                    "property assignment on primitive values is not implemented",
                )),
            };
        };

        if matches!(self.object(*id)?.kind, ObjectKind::ModuleNamespace(_)) {
            return Err(JsError::type_error("module namespace is read-only"));
        }
        if self.object(*id)?.kind == ObjectKind::InertNode
            && self.set_inert_property(*id, key, &value)?
        {
            return Ok(());
        }
        if key == "currentNode" && matches!(self.object(*id)?.kind, ObjectKind::DomTreeWalker(_)) {
            self.walker_node(&value)?;
        }
        if self.object(*id)?.kind == ObjectKind::TypedArray
            && let Some(i) = buffers::element(key)
        {
            return self.buffers.set(*id, i, &value);
        }
        if self.object(*id)?.kind == ObjectKind::Url && self.set_url_property(*id, key, &value)? {
            return Ok(());
        }
        if self.object(*id)?.kind == ObjectKind::Location
            || (key == "location" && (*id == self.global_object || self.dom_document == Some(*id)))
        {
            return Err(JsError::type_error("location navigation is not supported"));
        }
        if self.dom_document == Some(*id) && key == "cookie" {
            // Original in-memory document cookie subset. HTTP intentionally strips
            // Set-Cookie and never transmits Cookie; these values remain page-local.
            let assignment = value.to_js_string();
            if assignment.len() > 4096 {
                return Err(JsError::execution_limit(
                    "document.cookie setter budget exceeded",
                ));
            }
            let Some((name, raw_value)) =
                assignment.split(';').next().unwrap_or("").split_once('=')
            else {
                return Ok(());
            };
            let name = name.trim();
            if name.is_empty()
                || name.len() > 256
                || name
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, ';' | '=' | ','))
            {
                return Ok(());
            }
            let pair = format!("{}={}", name, raw_value.trim());
            let existing = self
                .object(*id)?
                .properties
                .get("cookie")
                .and_then(|value| match value {
                    JsValue::String(text) => Some(text.as_str()),
                    _ => None,
                })
                .unwrap_or("");
            let mut pairs = existing
                .split("; ")
                .filter(|part| !part.is_empty())
                .filter(|part| part.split_once('=').is_none_or(|(old, _)| old != name))
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if pairs.len() >= 64 {
                return Err(JsError::execution_limit("document.cookie count exceeded"));
            }
            pairs.push(pair);
            let joined = pairs.join("; ");
            if joined.len() > 8192 {
                return Err(JsError::execution_limit("document.cookie storage exceeded"));
            }
            self.object_mut(*id)?
                .properties
                .insert("cookie".into(), JsValue::String(joined));
            return Ok(());
        }
        if self.dom_document == Some(*id)
            && matches!(
                key,
                "URL"
                    | "documentURI"
                    | "baseURI"
                    | "activeElement"
                    | "nodeType"
                    | "nodeName"
                    | "ownerDocument"
                    | "parentNode"
                    | "isConnected"
            )
        {
            return Ok(());
        }
        if let Some(setter) = self.accessor_at(*id, key, "set")? {
            if let Some(function) = setter {
                self.call_accessor(function, target.clone(), vec![value])?;
            }
            return Ok(());
        }
        if !self.object(*id)?.extensible && !self.object(*id)?.properties.contains_key(key) {
            return Ok(());
        }
        if self.object(*id)?.properties.contains_key(key)
            && !self
                .own_property_attributes(*id, &PropertyKey::Name(key.to_owned()))?
                .writable
        {
            // Non-strict assignment does not mutate a read-only data property.
            return Ok(());
        }

        let event_like = self.object(*id)?.kind == ObjectKind::DomEvent
            || self
                .object(*id)?
                .properties
                .contains_key("__stopPropagation");
        if event_like
            && matches!(
                key,
                "type"
                    | "target"
                    | "srcElement"
                    | "currentTarget"
                    | "eventPhase"
                    | "bubbles"
                    | "cancelable"
                    | "composed"
                    | "defaultPrevented"
                    | "isTrusted"
            )
        {
            return Ok(());
        }
        if key == "cancelBubble" && event_like {
            if value.is_truthy() {
                self.object_mut(*id)?
                    .properties
                    .insert("__stopPropagation".into(), JsValue::Boolean(true));
            }
            return Ok(());
        }
        if key == "returnValue" && event_like {
            if !value.is_truthy()
                && self
                    .object(*id)?
                    .properties
                    .get("cancelable")
                    .is_some_and(JsValue::is_truthy)
                && !self
                    .object(*id)?
                    .properties
                    .get("__passiveListener")
                    .is_some_and(JsValue::is_truthy)
            {
                self.object_mut(*id)?
                    .properties
                    .insert("defaultPrevented".into(), JsValue::Boolean(true));
            }
            return Ok(());
        }
        if key == "scrollTop"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
        {
            let value = value.to_number();
            let top = if value.is_finite() {
                value.round().clamp(0.0, i32::MAX as f64) as i32
            } else {
                0
            };
            self.set_dom_scroll_top(node, top);
            return Ok(());
        }
        if key == "readyState" && self.dom_document == Some(*id) {
            return Ok(());
        }
        let lifecycle_property = (Some(*id) == self.dom_document && key == "onreadystatechange")
            || (*id == self.global_object && key == "onload")
            || (self.object(*id)?.kind == ObjectKind::AbortSignal && key == "onabort");
        if lifecycle_property {
            let entry = (*id, key.to_owned());
            let callable = matches!(
                value,
                JsValue::Object(function)
                    if self.object(function)?.function.is_some()
            );
            if callable {
                if !self.lifecycle_property_registration.contains_key(&entry) {
                    let registration = self
                        .version_listener_options(DomListenerOptions::default())
                        .registration_id;
                    self.lifecycle_property_registration
                        .insert(entry, registration);
                }
            } else {
                self.lifecycle_property_registration.remove(&entry);
            }
        }
        if self.object(*id)?.kind == ObjectKind::DomException
            && matches!(key, "message" | "name" | "code")
        {
            return Ok(());
        }
        if self.object(*id)?.kind == ObjectKind::AbortSignal && matches!(key, "aborted" | "reason")
        {
            return Ok(());
        }
        if self.object(*id)?.kind == ObjectKind::AbortController && key == "signal" {
            return Ok(());
        }
        if let ObjectKind::DomStyle(node) = self.object(*id)?.kind {
            if key == "cssText" {
                self.stage_dom_attribute(node, "style", value.to_js_string())?;
                return Ok(());
            }
            let name = Self::style_property_name(key);
            self.set_dom_style_property(node, &name, Some(value.to_js_string()))?;
            return Ok(());
        }
        if matches!(key, "width" | "height")
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
            && self.dom_tags.get(&node).is_some_and(|tag| tag == "canvas")
        {
            let numeric = value.to_number();
            if !numeric.is_finite() || numeric < 0.0 || numeric > u32::MAX as f64 {
                return Err(JsError::type_error(
                    "canvas dimension must be an unsigned integer",
                ));
            }
            let next = numeric.trunc() as u32;
            let (old_width, old_height) = self.canvas_dimensions(node);
            let (width, height) = if key == "width" {
                (next, old_height)
            } else {
                (old_width, next)
            };
            let new_surface = if self.canvas_surfaces.contains_key(&node) {
                Some(CanvasSurface::create(width, height)?)
            } else {
                None
            };
            self.stage_dom_attribute(node, key, next.to_string())?;
            if let Some(surface) = new_surface {
                self.canvas_surfaces.insert(node, surface);
                self.canvas_dirty = true;
            }
            return Ok(());
        }
        if key == "checked"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
            && self.dom_tags.get(&node).is_some_and(|s| s == "input")
        {
            self.write_checked(node, value.is_truthy());
            return Ok(());
        }
        if let ObjectKind::DomElement(node) = self.object(*id)?.kind
            && let Some(attribute) = self.boolean_attribute(node, key)
        {
            if value.is_truthy() {
                self.stage_dom_attribute(node, attribute, String::new())?;
                if attribute == "checked" {
                    self.uncheck_radio_peers(node);
                }
            } else if self
                .dom_attributes
                .get(&node)
                .is_some_and(|attrs| attrs.contains_key(attribute))
            {
                if self.dom_operations.len() >= 256 {
                    return Err(JsError::execution_limit(
                        "DOM attribute mutation budget exceeded",
                    ));
                }
                self.observe_attribute(node, attribute)?;
                self.dom_attributes
                    .entry(node)
                    .or_default()
                    .remove(attribute);
                self.dom_operations.push(DomOperation::RemoveAttribute {
                    node,
                    name: attribute.into(),
                });
            }
            return Ok(());
        }
        if key == "value"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
            && self
                .dom_tags
                .get(&node)
                .is_some_and(|tag| tag == "input" || tag == "textarea")
        {
            let text = value.to_js_string().chars().take(4096).collect::<String>();
            let end = text.encode_utf16().count();
            self.stage_dom_attribute(node, "value", text)?;
            self.dom_text_selections.insert(node, (end, end, 0));
            return Ok(());
        }
        if matches!(
            key,
            "selectionStart" | "selectionEnd" | "selectionDirection"
        ) && let ObjectKind::DomElement(node) = self.object(*id)?.kind
            && let Some((mut start, mut end, mut direction)) = self.dom_control_selection(node)
        {
            if key == "selectionDirection" {
                direction = match value.to_js_string().as_str() {
                    "forward" => 1,
                    "backward" => 2,
                    _ => 0,
                };
            } else {
                let len = self.control_text_length(node).unwrap_or(0);
                let number = value.to_number();
                let position = if number.is_nan() {
                    0
                } else {
                    (number.max(0.0) as usize).min(len)
                };
                if key == "selectionStart" {
                    start = position;
                    end = end.max(start);
                } else {
                    end = position;
                    start = start.min(end);
                }
            }
            self.dom_text_selections
                .insert(node, (start, end, direction));
            return Ok(());
        }
        if let ObjectKind::DomElement(node) = self.object(*id)?.kind
            && self.dom_tags.get(&node).is_some_and(|tag| tag == "img")
            && matches!(key, "src" | "alt" | "width" | "height")
        {
            let attribute_value = if key == "width" || key == "height" {
                let n = value.to_number();
                if !n.is_finite() || n < 0.0 || n > 8192.0 {
                    return Err(JsError::type_error("invalid image dimension"));
                }
                (n as u32).to_string()
            } else {
                value.to_js_string()
            };
            self.stage_dom_attribute(node, key, attribute_value)?;
            return Ok(());
        }
        if key == "className"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
        {
            self.stage_dom_attribute(node, "class", value.to_js_string())?;
            return Ok(());
        }

        if key == "id"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
        {
            let id_string = value.to_js_string();
            if id_string.len() > 512 || self.dom_operations.len() >= 256 {
                return Err(JsError::execution_limit(
                    "DOM id or mutation budget exceeded",
                ));
            }
            self.observe_attribute(node, "id")?;
            self.dom_ids.retain(|_, old| *old != node);
            self.dom_pending_ids.insert(node, id_string.clone());
            self.dom_attributes
                .entry(node)
                .or_default()
                .insert("id".into(), id_string.clone());
            if self.dom_attached.contains(&node) && !id_string.is_empty() {
                self.dom_ids.insert(id_string.clone(), node);
            }
            self.dom_operations.push(DomOperation::SetId {
                node,
                id: id_string,
            });
        }
        if key == "onclick"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
        {
            match &value {
                JsValue::Null | JsValue::Undefined => {
                    self.dom_onclick.remove(&node);
                    self.dom_onclick_registration.remove(&node);
                }
                JsValue::Object(function) if self.object(*function)?.function.is_some() => {
                    if self.dom_onclick.get(&node) != Some(&value) {
                        let registration = self
                            .version_listener_options(DomListenerOptions::default())
                            .registration_id;
                        self.dom_onclick_registration.insert(node, registration);
                    }
                    self.dom_onclick.insert(node, value.clone());
                }
                _ => return Err(JsError::type_error("onclick must be callable")),
            }
        }
        if (key == "textContent" || key == "nodeValue" || key == "data")
            && let ObjectKind::DomCharacterData(node) = self.object(*id)?.kind
        {
            if self.dom_operations.len() >= 256 {
                return Err(JsError::execution_limit(
                    "DOM text mutation budget exceeded",
                ));
            }
            let text = value.to_js_string();
            if text.len() > 64 * 1024 {
                return Err(JsError::execution_limit("DOM text length budget exceeded"));
            }
            self.observe_text(node)?;
            self.dom_text.insert(node, text.clone());
            let mutation = DomTextMutation {
                node,
                text_content: text.clone(),
            };
            self.dom_mutations.push(mutation.clone());
            self.dom_operations.push(DomOperation::SetText(mutation));
            self.object_mut(*id)?
                .properties
                .insert("textContent".into(), JsValue::String(text.clone()));
            self.object_mut(*id)?
                .properties
                .insert("nodeValue".into(), JsValue::String(text.clone()));
            self.object_mut(*id)?
                .properties
                .insert("data".into(), JsValue::String(text));
            return Ok(());
        }
        if key == "textContent"
            && let ObjectKind::DomElement(node) = self.object(*id)?.kind
        {
            if self.dom_mutations.len() >= 256 {
                return Err(JsError::execution_limit("DOM mutation budget exceeded"));
            }
            let text = value.to_js_string();
            if text.len() > 64 * 1024 {
                return Err(JsError::execution_limit("DOM text length budget exceeded"));
            }
            self.dom_text.insert(node, text.clone());
            let mutation = DomTextMutation {
                node,
                text_content: text,
            };
            self.dom_mutations.push(mutation.clone());
            self.dom_operations.push(DomOperation::SetText(mutation));
        }
        if key == "__proto__" {
            if self.object(*id)?.properties.contains_key(key) {
                self.object_mut(*id)?
                    .properties
                    .insert(key.to_owned(), value);
                return Ok(());
            }
            let new_prototype = match value {
                JsValue::Object(prototype) => Some(prototype),
                JsValue::Null => None,
                _ => return Ok(()),
            };
            if let Some(prototype) = new_prototype
                && self.prototype_chain_contains(prototype, *id)?
            {
                return Err(JsError::type_error("cyclic object prototype value"));
            }
            self.object_mut(*id)?.prototype = new_prototype;
            return Ok(());
        }

        let is_array = self.object(*id)?.kind == ObjectKind::Array;
        self.note_key(*id, key);
        let array_index = is_array.then(|| array_index(key)).flatten();
        self.object_mut(*id)?
            .properties
            .insert(key.to_owned(), value);

        if let Some(index) = array_index {
            let length = self
                .object(*id)?
                .properties
                .get("length")
                .and_then(|value| match value {
                    JsValue::Number(length) => Some(*length),
                    _ => None,
                })
                .unwrap_or(0.0);
            let required = index as f64 + 1.0;
            if required > length {
                self.object_mut(*id)?
                    .properties
                    .insert("length".into(), JsValue::Number(required));
            }
        }

        Ok(())
    }

    // Descriptor objects are internal GC-traced cells, never exposed to page JS.
    // Lookups respect an ordinary data property's shadowing of inherited accessors.
    fn accessor_at(
        &self,
        start: ObjectId,
        key: &str,
        slot: &str,
    ) -> Result<Option<Option<JsValue>>, JsError> {
        let value = self.get_object_property(start, key)?;
        if let JsValue::Object(id) = value
            && self.object(id)?.kind == ObjectKind::AccessorDescriptor
        {
            return Ok(Some(self.object(id)?.properties.get(slot).cloned()));
        }
        Ok(None)
    }

    fn call_accessor(
        &mut self,
        function: JsValue,
        receiver: JsValue,
        args: Vec<JsValue>,
    ) -> Result<JsValue, JsError> {
        // Nested getters and setters must not reset the recursion safety gate.
        let depth = self.active_execution_depth.load(Ordering::Relaxed);
        if depth >= self.call_depth_budget {
            return Err(JsError::execution_limit("accessor call depth exceeded"));
        }
        let mut steps = 0;
        match self.call_value(function, receiver, args, &mut steps, depth + 1)? {
            CallOutcome::Value(value) => Ok(value),
            CallOutcome::Thrown(_) => Err(JsError::type_error(
                "accessor threw a script value (exception propagation is incomplete)",
            )),
        }
    }

    fn get_object_property(&self, start: ObjectId, key: &str) -> Result<JsValue, JsError> {
        let mut current = Some(start);
        let mut remaining = self.heap.len().saturating_add(1);
        while let Some(id) = current {
            if remaining == 0 {
                return Err(JsError::type_error("cyclic prototype chain"));
            }
            remaining -= 1;
            let object = self.object(id)?;
            if let Some(value) = object.properties.get(key) {
                return Ok(value.clone());
            }
            current = object.prototype;
        }
        Ok(JsValue::Undefined)
    }

    fn prototype_chain_contains(&self, start: ObjectId, needle: ObjectId) -> Result<bool, JsError> {
        let mut current = Some(start);
        let mut remaining = self.heap.len().saturating_add(1);
        while let Some(id) = current {
            if id == needle {
                return Ok(true);
            }
            if remaining == 0 {
                return Ok(true);
            }
            remaining -= 1;
            current = self.object(id)?.prototype;
        }
        Ok(false)
    }

    fn allocate_function(
        &mut self,
        template: Arc<FunctionTemplate>,
        closure: EnvironmentId,
    ) -> Result<ObjectId, JsError> {
        if self.environments.get(closure.slot()).is_none() {
            return Err(JsError::type_error("invalid function closure environment"));
        }
        let mut properties = HashMap::new();
        properties.insert(
            "length".into(),
            JsValue::Number(template.params.len() as f64),
        );
        properties.insert(
            "name".into(),
            JsValue::String(template.name.clone().unwrap_or_default()),
        );
        let has_no_prototype = !template.is_generator
            && (template.is_arrow || template.is_async || template.is_method);
        let function_id = self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.object_prototype),
            properties,
            Some(FunctionObject {
                implementation: FunctionImplementation::User { template, closure },
            }),
        )?;
        self.note_key(function_id, "length");
        self.note_key(function_id, "name");
        if has_no_prototype {
            return Ok(function_id);
        }

        let mut prototype_properties = HashMap::new();
        prototype_properties.insert("constructor".into(), JsValue::Object(function_id));
        let prototype = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            prototype_properties,
        )?;
        self.object_mut(function_id)?
            .properties
            .insert("prototype".into(), JsValue::Object(prototype));
        Ok(function_id)
    }

    fn allocate_arguments_object(&mut self, arguments: &[JsValue]) -> Result<ObjectId, JsError> {
        let mut properties = HashMap::new();
        for (index, value) in arguments.iter().enumerate() {
            properties.insert(index.to_string(), value.clone());
        }
        properties.insert("length".into(), JsValue::Number(arguments.len() as f64));
        self.allocate_object(
            ObjectKind::Arguments,
            Some(self.object_prototype),
            properties,
        )
    }

    fn install_global_binding(
        &mut self,
        name: &str,
        value: JsValue,
        mutable: bool,
        declaration_kind: VariableKind,
    ) {
        self.environments[self.global_env.slot()].bindings.insert(
            name.to_owned(),
            Binding {
                value: value.clone(),
                mutable,
                declaration_kind,
            },
        );
        self.heap[self.global_object.slot()]
            .properties
            .insert(name.to_owned(), value);
    }

    fn install_error_constructor(
        &mut self,
        name: &str,
        builtin: BuiltinFunction,
        prototype: ObjectId,
    ) -> Result<ObjectId, JsError> {
        let mut properties = HashMap::new();
        properties.insert("name".into(), JsValue::String(name.into()));
        properties.insert("length".into(), JsValue::Number(1.0));
        properties.insert("prototype".into(), JsValue::Object(prototype));
        let function = self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.object_prototype),
            properties,
            Some(FunctionObject {
                implementation: FunctionImplementation::Builtin(builtin),
            }),
        )?;
        self.object_mut(prototype)?
            .properties
            .insert("constructor".into(), JsValue::Object(function));
        self.install_global_binding(name, JsValue::Object(function), true, VariableKind::Var);
        Ok(function)
    }

    fn allocate_error_object(
        &mut self,
        name: &str,
        message: &str,
        prototype: ObjectId,
    ) -> Result<ObjectId, JsError> {
        let mut properties = HashMap::new();
        properties.insert("name".into(), JsValue::String(name.into()));
        properties.insert("message".into(), JsValue::String(message.into()));
        self.allocate_object(ObjectKind::Ordinary, Some(prototype), properties)
    }

    fn error_object_from_runtime_error(
        &mut self,
        error: &JsError,
    ) -> Result<Option<JsValue>, JsError> {
        let (name, prototype) = match error.kind {
            JsErrorKind::Type => ("TypeError", self.type_error_prototype),
            JsErrorKind::Reference => ("ReferenceError", self.reference_error_prototype),
            JsErrorKind::Exception => ("Error", self.error_prototype),
            JsErrorKind::Syntax | JsErrorKind::ExecutionLimit => return Ok(None),
        };
        let id = self.allocate_error_object(name, &error.message, prototype)?;
        Ok(Some(JsValue::Object(id)))
    }

    fn describe_thrown_value(&self, value: &JsValue) -> String {
        let JsValue::Object(id) = value else {
            return value.to_js_string();
        };
        let Ok(object) = self.object(*id) else {
            return value.to_js_string();
        };
        let name = object.properties.get("name").and_then(|value| match value {
            JsValue::String(value) => Some(value.as_str()),
            _ => None,
        });
        let message = object
            .properties
            .get("message")
            .and_then(|value| match value {
                JsValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        match (name, message) {
            (Some(name), Some("")) => name.to_owned(),
            (Some(name), Some(message)) => format!("{name}: {message}"),
            (None, Some(message)) => format!("Error: {message}"),
            _ => value.to_js_string(),
        }
    }

    fn js_array_from_values(&mut self, values: Vec<JsValue>) -> Result<JsValue, JsError> {
        if values.len() > 256 {
            return Err(JsError::execution_limit(
                "RegExp match result budget exceeded",
            ));
        }
        let mut properties = HashMap::new();
        let length = values.len();
        for (index, value) in values.into_iter().enumerate() {
            properties.insert(index.to_string(), value);
        }
        properties.insert("length".into(), JsValue::Number(length as f64));
        let array =
            self.allocate_object(ObjectKind::Array, Some(self.array_prototype), properties)?;
        Ok(JsValue::Object(array))
    }

    fn allocate_object(
        &mut self,
        kind: ObjectKind,
        prototype: Option<ObjectId>,
        properties: HashMap<String, JsValue>,
    ) -> Result<ObjectId, JsError> {
        self.allocate_object_with_function(kind, prototype, properties, None)
    }

    fn allocate_object_with_function(
        &mut self,
        kind: ObjectKind,
        prototype: Option<ObjectId>,
        properties: HashMap<String, JsValue>,
        function: Option<FunctionObject>,
    ) -> Result<ObjectId, JsError> {
        if self.heap.len() >= self.object_budget && self.free_objects.is_empty() {
            return Err(JsError::execution_limit(format!(
                "runtime exceeded object budget of {}",
                self.object_budget
            )));
        }
        if let Some(prototype) = prototype {
            self.object(prototype)?;
        }
        let prototype = if kind == ObjectKind::Function {
            Some(self.function_prototype)
        } else {
            prototype
        };
        let new_object = |generation| JsObject {
            extensible: !matches!(kind, ObjectKind::ModuleNamespace(_)),
            properties,
            attributes: None,
            symbol_properties: None,
            prototype,
            kind,
            function,
            alive: true,
            generation,
        };
        let id = if let Some(slot) = self.free_objects.pop() {
            let generation = self.heap[slot].generation;
            self.heap[slot] = new_object(generation);
            ObjectId::new(slot, generation)
        } else {
            let slot = self.heap.len();
            self.heap.push(new_object(0));
            ObjectId::new(slot, 0)
        };
        if kind == ObjectKind::Function
            && let Some(registry) = &mut self.test_realms
        {
            registry.note_function(id);
        }
        Ok(id)
    }

    fn object(&self, id: ObjectId) -> Result<&JsObject, JsError> {
        self.heap
            .get(id.slot())
            .filter(|obj| obj.alive && obj.generation == id.generation())
            .ok_or_else(|| JsError::type_error("invalid object reference"))
    }

    fn object_mut(&mut self, id: ObjectId) -> Result<&mut JsObject, JsError> {
        self.heap
            .get_mut(id.slot())
            .filter(|obj| obj.alive && obj.generation == id.generation())
            .ok_or_else(|| JsError::type_error("invalid object reference"))
    }
}

fn to_property_key(value: JsValue) -> String {
    value.to_js_string()
}

fn array_index(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) {
        return None;
    }
    let value = key.parse::<u32>().ok()?;
    if value == u32::MAX || value.to_string() != key {
        return None;
    }
    Some(value)
}

fn apply_update(op: UpdateOp, value: &JsValue) -> Result<JsValue, JsError> {
    if let JsValue::BigInt(n) = value {
        let updated = match op {
            UpdateOp::Increment => n.checked_add(1),
            UpdateOp::Decrement => n.checked_sub(1),
        };
        return Ok(JsValue::BigInt(updated.ok_or_else(bigint::overflow)?));
    }
    let number = value.to_number();
    Ok(JsValue::Number(match op {
        UpdateOp::Increment => number + 1.0,
        UpdateOp::Decrement => number - 1.0,
    }))
}

fn apply_unary(op: UnaryOp, value: JsValue) -> JsValue {
    match op {
        UnaryOp::Plus => JsValue::Number(value.to_number()),
        UnaryOp::Minus => JsValue::Number(-value.to_number()),
        UnaryOp::Not => JsValue::Boolean(!value.is_truthy()),
        UnaryOp::BitwiseNot => JsValue::Number(f64::from(!to_int32(&value))),
        UnaryOp::Void => JsValue::Undefined,
        UnaryOp::Delete => JsValue::Boolean(true),
        UnaryOp::Typeof => unreachable!("typeof needs runtime heap or missing name inspection"),
    }
}

/// ECMAScript ToInt32, including NaN/Infinity/negative zero and 2^32 wrap.
fn to_int32(value: &JsValue) -> i32 {
    let number = value.to_number();
    if !number.is_finite() || number == 0.0 {
        return 0;
    }
    number.trunc().rem_euclid(4_294_967_296.0) as u32 as i32
}

fn apply_math_builtin(method: MathBuiltin, arguments: &[JsValue]) -> JsValue {
    let first = arguments.first().map_or(f64::NAN, JsValue::to_number);
    let second = arguments.get(1).map_or(f64::NAN, JsValue::to_number);
    let number = match method {
        MathBuiltin::Abs => first.abs(),
        MathBuiltin::Floor => first.floor(),
        MathBuiltin::Ceil => first.ceil(),
        MathBuiltin::Round => {
            if (-0.5..0.0).contains(&first) {
                -0.0
            } else if first.is_finite() && first.abs() < 4_503_599_627_370_496.0 {
                (first + 0.5).floor()
            } else {
                first
            }
        }
        MathBuiltin::Trunc => first.trunc(),
        MathBuiltin::Sqrt => first.sqrt(),
        MathBuiltin::Pow => first.powf(second),
        MathBuiltin::Sign => {
            if first.is_nan() || first == 0.0 {
                first
            } else {
                first.signum()
            }
        }
        MathBuiltin::Log => first.ln(),
        MathBuiltin::Exp => first.exp(),
        MathBuiltin::Sin => first.sin(),
        MathBuiltin::Cos => first.cos(),
        MathBuiltin::Tan => first.tan(),
        MathBuiltin::Atan2 => first.atan2(second),
        MathBuiltin::Max | MathBuiltin::Min => {
            let mut value = if method == MathBuiltin::Max {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
            for arg in arguments {
                let current = arg.to_number();
                if current.is_nan() {
                    return JsValue::Number(f64::NAN);
                }
                value = if method == MathBuiltin::Max {
                    value.max(current)
                } else {
                    value.min(current)
                };
            }
            value
        }
        MathBuiltin::Random => {
            // RandomState obtains an OS-seeded, per-instance keyed hash.
            // Math.random is not a cryptographic randomness interface.
            let random = std::collections::hash_map::RandomState::new();
            (random.build_hasher().finish() >> 11) as f64 / 9_007_199_254_740_992.0
        }
    };
    JsValue::Number(number)
}

fn apply_binary(op: BinaryOp, left: JsValue, right: JsValue) -> JsValue {
    match op {
        BinaryOp::Add => {
            if matches!(left, JsValue::Utf16(_)) || matches!(right, JsValue::Utf16(_)) {
                let mut units = left.units();
                units.extend(right.units());
                JsValue::from_units(units)
            } else if matches!(left, JsValue::String(_)) || matches!(right, JsValue::String(_)) {
                JsValue::String(left.to_js_string() + &right.to_js_string())
            } else {
                JsValue::Number(left.to_number() + right.to_number())
            }
        }
        BinaryOp::Subtract => JsValue::Number(left.to_number() - right.to_number()),
        BinaryOp::Multiply => JsValue::Number(left.to_number() * right.to_number()),
        BinaryOp::Power => {
            let (base, exponent) = (left.to_number(), right.to_number());
            JsValue::Number(
                if exponent.is_nan() || base.abs() == 1.0 && exponent.is_infinite() {
                    f64::NAN
                } else {
                    base.powf(exponent)
                },
            )
        }
        BinaryOp::Divide => JsValue::Number(left.to_number() / right.to_number()),
        BinaryOp::Remainder => JsValue::Number(left.to_number() % right.to_number()),
        BinaryOp::ShiftLeft => {
            let shift = (to_int32(&right) as u32) & 31;
            JsValue::Number(f64::from(to_int32(&left).wrapping_shl(shift)))
        }
        BinaryOp::ShiftRight => {
            let shift = (to_int32(&right) as u32) & 31;
            JsValue::Number(f64::from(to_int32(&left) >> shift))
        }
        BinaryOp::UnsignedShiftRight => {
            let shift = (to_int32(&right) as u32) & 31;
            JsValue::Number(f64::from((to_int32(&left) as u32) >> shift))
        }
        BinaryOp::BitwiseAnd => JsValue::Number(f64::from(to_int32(&left) & to_int32(&right))),
        BinaryOp::BitwiseXor => JsValue::Number(f64::from(to_int32(&left) ^ to_int32(&right))),
        BinaryOp::BitwiseOr => JsValue::Number(f64::from(to_int32(&left) | to_int32(&right))),
        BinaryOp::StrictEqual => JsValue::Boolean(strict_equal(&left, &right)),
        BinaryOp::StrictNotEqual => JsValue::Boolean(!strict_equal(&left, &right)),
        BinaryOp::Equal => JsValue::Boolean(abstract_equal(&left, &right)),
        BinaryOp::NotEqual => JsValue::Boolean(!abstract_equal(&left, &right)),
        BinaryOp::Less => JsValue::Boolean(compare(&left, &right, |a, b| a < b)),
        BinaryOp::LessEqual => JsValue::Boolean(compare(&left, &right, |a, b| a <= b)),
        BinaryOp::Greater => JsValue::Boolean(compare(&left, &right, |a, b| a > b)),
        BinaryOp::GreaterEqual => JsValue::Boolean(compare(&left, &right, |a, b| a >= b)),
        BinaryOp::InstanceOf => unreachable!("instanceof requires VM heap access"),
        BinaryOp::In => unreachable!("in requires VM has_property semantics"),
    }
}

fn strict_equal(left: &JsValue, right: &JsValue) -> bool {
    match (left, right) {
        (JsValue::Undefined, JsValue::Undefined) | (JsValue::Null, JsValue::Null) => true,
        (JsValue::Boolean(a), JsValue::Boolean(b)) => a == b,
        (JsValue::Number(a), JsValue::Number(b)) => !a.is_nan() && !b.is_nan() && a == b,
        (JsValue::BigInt(a), JsValue::BigInt(b)) => a == b,
        (JsValue::String(a), JsValue::String(b)) => a == b,
        (JsValue::Utf16(a), JsValue::Utf16(b)) => a == b,
        (JsValue::Symbol(a), JsValue::Symbol(b)) => a.id == b.id,
        (JsValue::Object(a), JsValue::Object(b)) => a == b,
        _ => false,
    }
}

fn abstract_equal(left: &JsValue, right: &JsValue) -> bool {
    if strict_equal(left, right) {
        return true;
    }
    match (left, right) {
        (JsValue::Null, JsValue::Undefined) | (JsValue::Undefined, JsValue::Null) => true,
        (JsValue::Number(a), JsValue::String(_)) => {
            let b = right.to_number();
            !a.is_nan() && !b.is_nan() && *a == b
        }
        (JsValue::String(_), JsValue::Number(b)) => {
            let a = left.to_number();
            !a.is_nan() && !b.is_nan() && a == *b
        }
        (JsValue::Boolean(_), _) => abstract_equal(&JsValue::Number(left.to_number()), right),
        (_, JsValue::Boolean(_)) => abstract_equal(left, &JsValue::Number(right.to_number())),
        _ => false,
    }
}

fn compare(left: &JsValue, right: &JsValue, op: impl FnOnce(f64, f64) -> bool) -> bool {
    if matches!(left, JsValue::String(_) | JsValue::Utf16(_))
        && matches!(right, JsValue::String(_) | JsValue::Utf16(_))
    {
        let ordering = match (left, right) {
            (JsValue::String(a), JsValue::String(b)) => a.encode_utf16().cmp(b.encode_utf16()),
            _ => left.units().cmp(&right.units()),
        };
        return match ordering {
            std::cmp::Ordering::Less => op(0.0, 1.0),
            std::cmp::Ordering::Equal => op(0.0, 0.0),
            std::cmp::Ordering::Greater => op(1.0, 0.0),
        };
    }
    op(left.to_number(), right.to_number())
}

/// A bounded regex backend, not a replacement ECMAScript engine.
/// Unsupported JS-only assertions/backreferences fail explicitly at compilation.
fn js_utf16_to_byte(text: &str, units: usize) -> Option<usize> {
    let mut seen = 0;
    for (byte, ch) in text.char_indices() {
        if seen == units {
            return Some(byte);
        }
        seen += ch.len_utf16();
        if seen > units {
            return None;
        }
    }
    (seen == units).then_some(text.len())
}

fn js_byte_to_utf16(text: &str, byte: usize) -> usize {
    text[..byte].encode_utf16().count()
}

// Legacy JS patterns allow literal braces when they cannot form a quantifier.
// Only consume a complete decimal quantifier. Let the matcher validate ranges.
fn repetition_length(body: &str) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut i = 0;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    if bytes.get(i) == Some(&b',') {
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    (bytes.get(i) == Some(&b'}')).then_some(i + 1)
}

fn build_js_regex(pattern: &str, flags: &str) -> Result<pattern::Pattern, JsError> {
    if pattern.len() > 8192 {
        return Err(JsError::execution_limit(
            "regular expression source budget exceeded",
        ));
    }
    let mut converted = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    let mut class = false;
    let mut trailing_class = false;
    let mut groups = Vec::new();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('/') => {
                    converted.push('/');
                }
                Some('u') => {
                    let mut hex = String::new();
                    for _ in 0..4 {
                        if let Some(digit) = chars.next() {
                            hex.push(digit);
                        }
                    }
                    if hex.len() != 4 || !hex.chars().all(|digit| digit.is_ascii_hexdigit()) {
                        return Err(JsError::syntax(
                            0,
                            "invalid regular expression Unicode escape",
                        ));
                    }
                    converted.push_str("\\x{");
                    converted.push_str(&hex);
                    converted.push('}');
                }
                Some(c) => {
                    converted.push('\\');
                    converted.push(c);
                }
                None => return Err(JsError::syntax(0, "unfinished regular expression escape")),
            }
        } else if !class && character == '(' {
            let rest = chars.as_str();
            if !groups.contains(&true)
                && let Some(n) = pattern::trailing_class(rest)
            {
                trailing_class = true;
                converted.push('(');
                converted.push_str(&rest[2..n]);
                chars = rest[n..].chars();
            } else {
                groups.push(!rest.starts_with("?:"));
                converted.push('(');
            }
        } else if !class && character == ')' {
            groups.pop();
            converted.push(')');
        } else if !class && matches!(character, '{' | '}') {
            let rest = chars.as_str();
            if character == '{'
                && let Some(n) = repetition_length(rest)
            {
                converted.push('{');
                converted.push_str(&rest[..n]);
                chars = rest[n..].chars();
            } else if flags.contains('u') {
                return Err(JsError::syntax(
                    0,
                    "invalid Unicode regular expression brace",
                ));
            } else {
                converted.push('\\');
                converted.push(character);
            }
        } else {
            if character == '[' {
                if class {
                    // JS without the v flag has no nested character classes.
                    converted.push('\\');
                }
                class = true;
            }
            if character == ']' {
                class = false;
            }
            converted.push(character);
        }
    }
    let regex = regex::RegexBuilder::new(&converted)
        .case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dot_matches_new_line(flags.contains('s'))
        .size_limit(2 * 1024 * 1024)
        .dfa_size_limit(2 * 1024 * 1024)
        .build()
        .map_err(|error| JsError::syntax(0, format!("unsupported regular expression: {error}")))?;
    Ok(pattern::Pattern {
        regex,
        trailing_class,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_global_var_binding_mirrors_window_without_exposing_let() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        assert_eq!(
            vm.eval_script(
                r#"
            var scriptVar=1;
            var first=window.scriptVar===1;
            window.scriptVar=2;
            var second=scriptVar===2;
            scriptVar=3;
            var third=window.scriptVar===3;
            let lexicalName=91;
            first && second && third && !('lexicalName' in window);
        "#
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(vm.global("scriptVar"), Some(&JsValue::Number(3.0)));
    }

    #[test]
    fn same_window_postmessage_delivers_async_cloned_origin_checked_events() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        vm.set_page_location(Some("https://example.test/root"))
            .unwrap();
        vm.eval_script(
            r#"
            var seen='';
            window.addEventListener('message',function(event){
                seen += event.data.note+':'+event.origin+':'+(event.source===window);
            });
            var original={note:'before'};
            window.postMessage(original,'https://example.test');
            original.note='after';
            window.postMessage({note:'ignored'},'https://unrelated.test');
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("seen"), Some(&JsValue::String(String::new())));
        assert_eq!(vm.run_due_timers(8).failed, 0);
        assert_eq!(
            vm.global("seen"),
            Some(&JsValue::String("before:https://example.test:true".into()))
        );
        assert_eq!(
            vm.eval_script("parent===window && top===window").unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            vm.eval_script("window.postMessage({note:'default'})")
                .unwrap(),
            JsValue::Undefined
        );
        assert_eq!(vm.run_due_timers(8).failed, 0);
        assert_eq!(
            vm.global("seen"),
            Some(&JsValue::String(
                "before:https://example.test:truedefault:https://example.test:true".into()
            ))
        );
    }

    #[test]
    fn window_new_properties_are_readable_as_classic_script_global_names() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        vm.eval_script(
            r#"
            window.s = document.createElement('script');
            s.type = 'lazy-js';
            var readBack = s === window.s && s.type === 'lazy-js';
            var local = function(){var s=17;return s;};
            var shadows = local() === 17 && s !== 17;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("readBack"), Some(&JsValue::Boolean(true)));
        assert_eq!(vm.global("shadows"), Some(&JsValue::Boolean(true)));
        assert_eq!(
            vm.eval_script("typeof s").unwrap(),
            JsValue::String("object".into())
        );
        assert_eq!(
            vm.eval_script("typeof absentNeverDeclared").unwrap(),
            JsValue::String("undefined".into())
        );
        assert!(vm.eval_script("absentNeverDeclared").is_err());
    }

    #[test]
    fn xhr_get_uses_original_network_queue_and_delivers_real_metadata() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        vm.eval_script(r#"
            var phases = ''; var observed = ''; var removed = 0;
            var xhr = new XMLHttpRequest();
            function onRead() { phases += xhr.readyState; }
            xhr.addEventListener('readystatechange', onRead);
            xhr.addEventListener('load', function(e) { observed = xhr.status + ':' + xhr.responseText + ':' + xhr.getResponseHeader('content-type'); });
            xhr.open('GET','/original-resource');
            xhr.setRequestHeader('accept','text/plain');
            xhr.send();
        "#).unwrap();
        assert_eq!(vm.global("phases"), Some(&JsValue::String("1".into())));
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "/original-resource");
        assert!(requests[0].include_http_errors);
        assert_eq!(
            requests[0].request_headers,
            vec![("accept".into(), "text/plain".into())]
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.complete_text_response_request(
            requests[0].id,
            Ok(TextResponse {
                text: "ACTUAL_BODY".into(),
                address: "https://example.test/original-resource".into(),
                status: 200,
                status_text: "OK".into(),
                headers: vec![("content-type".into(), "text/plain".into())],
                redirected: false,
            })
        ));
        assert_eq!(vm.global("phases"), Some(&JsValue::String("1234".into())));
        assert_eq!(
            vm.global("observed"),
            Some(&JsValue::String("200:ACTUAL_BODY:text/plain".into()))
        );
        assert_eq!(
            vm.eval_script("xhr.responseURL").unwrap(),
            JsValue::String("https://example.test/original-resource".into())
        );
    }

    #[test]
    fn xhr_rejects_unsupported_methods_and_suppresses_aborted_stale_responses() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        vm.eval_script(
            r#"
            var xhr = new XMLHttpRequest(); var events = '';
            xhr.onabort = function(){ events += 'a'; };
            xhr.onload = function(){ events += 'l'; };
            xhr.onerror = function(){ events += 'e'; };
            xhr.open('GET', '/delayed'); xhr.send(); xhr.abort();
        "#,
        )
        .unwrap();
        let pending = vm.take_text_requests();
        assert_eq!(pending.len(), 1);
        assert!(!vm.complete_text_request(pending[0].id, Ok("LATE_DATA".into())));
        assert_eq!(vm.global("events"), Some(&JsValue::String("a".into())));
        assert_eq!(
            vm.eval_script("xhr.readyState").unwrap(),
            JsValue::Number(0.0)
        );
        for script in [
            "xhr.open('POST','/resource')",
            "xhr.open('GET','/resource',false)",
            "xhr.send()",
            "xhr.open('GET','/resource');xhr.send('body')",
        ] {
            let mut vm = JsRuntime::new();
            vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
                .unwrap();
            vm.eval_script("var xhr=new XMLHttpRequest()").unwrap();
            assert!(vm.eval_script(script).is_err(), "{script}");
            assert!(vm.take_text_requests().is_empty(), "{script}");
        }
    }

    #[test]
    fn site_driven_concat_handles_string_and_sparse_arrays() {
        for (source, expected) in [
            ("'a'.concat('b',2)", JsValue::String("ab2".into())),
            ("'a'.concat()", JsValue::String("a".into())),
            ("[1,2].concat([3,4],5).length", JsValue::Number(5.0)),
            (
                "var a=[1].concat([2],[3]);a[0]+a[1]+a[2]",
                JsValue::Number(6.0),
            ),
            (
                "var a=[,1].concat([,2]);a.length===4 && !(0 in a) && !(2 in a) && a[1]===1 && a[3]===2",
                JsValue::Boolean(true),
            ),
            (
                "var a=[3];var b=a.concat([4]);a.length===1&&b.length===2",
                JsValue::Boolean(true),
            ),
            (
                "typeof [].concat==='function'&&typeof ''.concat==='function'",
                JsValue::Boolean(true),
            ),
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for source in [
            "[1].concat.call({},3)",
            "[1].concat.apply(null)",
            "'a'.concat.call(null,'b')",
        ] {
            let mut vm = JsRuntime::new();
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn date_global_constructs_utc_instances_and_uses_real_epoch_time() {
        let samples = [
            ("new Date(0).getTime()", JsValue::Number(0.0)),
            (
                "new Date(-1).toISOString()",
                JsValue::String("1969-12-31T23:59:59.999Z".into()),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCFullYear()",
                JsValue::Number(2024.0),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCMonth()",
                JsValue::Number(1.0),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCDate()",
                JsValue::Number(29.0),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCHours()",
                JsValue::Number(12.0),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCMinutes()",
                JsValue::Number(13.0),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCSeconds()",
                JsValue::Number(14.0),
            ),
            (
                "new Date('2024-02-29T12:13:14.125Z').getUTCMilliseconds()",
                JsValue::Number(125.0),
            ),
            ("Date.UTC(70,0,1)", JsValue::Number(0.0)),
            ("Date.parse('1970-01-01T01:00+01:00')", JsValue::Number(0.0)),
            (
                "new Date(0).toUTCString()",
                JsValue::String("Thu, 01 Jan 1970 00:00:00 GMT".into()),
            ),
            ("new Date(0).valueOf()", JsValue::Number(0.0)),
            (
                "new Date(new Date(12000)).getTime()",
                JsValue::Number(12000.0),
            ),
            ("new Date(2000,1,29).getUTCDate()", JsValue::Number(29.0)),
            (
                "var d=new Date(1515);d.setMilliseconds(0)",
                JsValue::Number(1000.0),
            ),
            (
                "var d=new Date(1515);d.setUTCMilliseconds(2500)",
                JsValue::Number(3500.0),
            ),
            (
                "var d=new Date(-1);d.setMilliseconds(0)",
                JsValue::Number(-1000.0),
            ),
            (
                "var d=new Date(0);d.setMilliseconds(-1);d.toISOString()",
                JsValue::String("1969-12-31T23:59:59.999Z".into()),
            ),
            ("new Date(1200).getMilliseconds()", JsValue::Number(200.0)),
        ];
        for (source, expected) in samples {
            let mut vm = JsRuntime::new();
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for source in [
            "typeof Date==='function'&&typeof Date.now==='function'&&typeof Date.parse==='function'",
            "new Date(0) instanceof Date",
            "isNaN(new Date('2023-02-29').getTime())",
            "isNaN(Date.parse('2023-02-29'))",
            "isNaN(new Date(undefined).getTime())",
            "typeof Date()==='string'&&Date().includes('GMT')",
            "Date.now()>1600000000000&&Date.now()<3000000000000",
            "new Date().getTime()>1600000000000",
            "Date.UTC.length===7&&Date.now.length===0&&Date.length===7",
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        for source in [
            "new Date('not-a-date').toISOString()",
            "new Date(0).getTime.call({})",
            "new Date(0).toISOString.call(null)",
            "new Date(0).getTime.call(33)",
        ] {
            let mut vm = JsRuntime::new();
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn array_for_each_uses_callbacks_sparse_slots_and_fixed_initial_length() {
        for (source, expected) in [
            (
                "var sum=0;[2,3,4].forEach(function(x){sum+=x;});sum",
                JsValue::Number(9.0),
            ),
            (
                "var s='';[,2,,4].forEach(function(x,i){s+=i+':'+x+';';});s",
                JsValue::String("1:2;3:4;".into()),
            ),
            (
                "var o={total:0};[2,3].forEach(function(x){this.total+=x},o);o.total",
                JsValue::Number(5.0),
            ),
            (
                "var a=[4];var ok=false;a.forEach(function(x,i,from){ok=x===4&&i===0&&from===a});ok",
                JsValue::Boolean(true),
            ),
            (
                "var a=[1];var sum=0;a.forEach(function(x){sum+=x;a.push(2)});sum",
                JsValue::Number(1.0),
            ),
            (
                "var a=[1,2];var sum=0;a.forEach(function(x,i){sum+=x;if(i===0){delete a[1]}});sum",
                JsValue::Number(1.0),
            ),
            ("[].forEach(function(){return 12;})", JsValue::Undefined),
            ("[2].forEach(function(){return 12;})", JsValue::Undefined),
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        let mut vm = JsRuntime::new();
        assert!(vm.eval_script("[1].forEach(12)").is_err());
        assert!(
            vm.eval_script("[1].forEach.call(null,function(){})")
                .is_err()
        );
        assert!(
            vm.eval_script("[1].forEach(function(){throw 'stop'})")
                .is_err()
        );
    }

    #[test]
    fn array_map_returns_new_array_preserves_holes_and_callback_semantics() {
        for source in [
            "var a=[2,3,4];var b=a.map(function(x){return x*2});b!==a&&b.length===3&&b[0]===4&&b[1]===6&&b[2]===8&&a[0]===2",
            "var a=[,2,,4];var b=a.map(function(x,i){return x+i});b.length===4&&!(0 in b)&&b[1]===3&&!(2 in b)&&b[3]===7",
            "var o={n:7};var a=[3];var b=a.map(function(x){return x+this.n},o);b[0]===10",
            "var a=[4];var b=a.map(function(x,i,from){return x===4&&i===0&&from===a});b[0]===true",
            "var a=[1];var b=a.map(function(x){a.push(3);return x+1});b.length===1&&b[0]===2",
            "var a=[1,2];var b=a.map(function(x,i){if(i===0)delete a[1];return x});b.length===2&&b[0]===1&&!(1 in b)",
            "var a=[1,,3];var b=a.map(function(x){return x*3});b.length===3&&b[0]===3&&!(1 in b)&&b[2]===9",
            "Array.prototype.map.length===1&&[].map(function(){return 1}).length===0",
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        for source in [
            "[1].map(12)",
            "[1].map.call(null,function(x){return x})",
            "[1].map(function(){throw 'stop'})",
            "new Array.prototype.map()",
        ] {
            let mut vm = JsRuntime::new();
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn array_filter_compacts_selected_slots_and_honors_callback_state() {
        for source in [
            "var a=[1,2,3,4];var b=a.filter(function(x){return x%2===0});b!==a&&b.length===2&&b[0]===2&&b[1]===4",
            "var a=[,2,,4];var visits=0;var b=a.filter(function(x){visits++;return true});visits===2&&b.length===2&&b[0]===2&&b[1]===4",
            "var o={min:3};var b=[1,3,5].filter(function(x){return x>=this.min},o);b.length===2&&b[0]===3&&b[1]===5",
            "var a=[9];var b=a.filter(function(x,i,from){return i===0&&from===a&&x===9});b[0]===9",
            "var a=[1];var b=a.filter(function(x){a.push(2);return true});b.length===1&&b[0]===1",
            "var a=[1,2];var b=a.filter(function(x,i){if(i===0)delete a[1];return true});b.length===1&&b[0]===1",
            "var a=[1,2];var b=a.filter(function(x){return x===1?'yes':''});b.length===1&&b[0]===1",
            "Array.prototype.filter.length===1&&[].filter(function(){return true}).length===0",
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        for source in [
            "[1].filter(12)",
            "[1].filter.call(null,function(x){return x})",
            "[1].filter(function(){throw 'stop'})",
            "new Array.prototype.filter()",
        ] {
            let mut vm = JsRuntime::new();
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn array_sort_is_stable_in_place_and_moves_holes_last() {
        for source in [
            "var a=[10,2,1];a.sort()===a&&a[0]===1&&a[1]===10&&a[2]===2",
            "var a=[3,1,2];a.sort(function(a,b){return a-b});a[0]===1&&a[1]===2&&a[2]===3",
            "var a=[{k:1,n:'a'},{k:0,n:'b'},{k:1,n:'c'}];a.sort(function(a,b){return a.k-b.k});a[0].n==='b'&&a[1].n==='a'&&a[2].n==='c'",
            "var a=[,undefined,3,,1];var calls=0;a.sort(function(a,b){calls++;return a-b});a.length===5&&a[0]===1&&a[1]===3&&(2 in a)&&a[2]===undefined&&!(3 in a)&&!(4 in a)&&calls>0",
            "var a=[3,2,1];a.sort(function(){return NaN});a[0]===3&&a[1]===2&&a[2]===1",
            "Array.prototype.sort.length===1&&[].sort().length===0",
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        for source in [
            "[1].sort(1)",
            "[1].sort.call(null)",
            "[2,1].sort(function(){throw 'stop'})",
            "new Array.prototype.sort()",
        ] {
            let mut vm = JsRuntime::new();
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn function_bind_reuses_original_calls_constructors_and_gc_roots() {
        for source in [
            "function f(a,b){return this.n+a+b;}var b=f.bind({n:3},4);b(5)===12",
            "function f(a,b){return a+b;}var b=f.bind(null,4);b.length===1&&b.name==='bound f'&&b(5)===9",
            "function f(a,b,c){return a+b+c;}var b=f.bind(null,2);var c=b.bind({n:5},3);c(4)===9",
            "function F(x){this.x=x;}var B=F.bind({x:100},7);var value=new B();value.x===7",
            "function f(){}typeof f.bind==='function'&&f.bind.length===1",
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        let mut vm = JsRuntime::new();
        assert!(
            vm.eval_script("function f(){}f.bind.call({},null)")
                .is_err()
        );
        vm.eval_script("var kept=(function(){var object={n:14};function f(x){return this.n+x;}return f.bind(object,6);})()")
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script("kept()===20").unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn pikabu_spread_and_identifier_array_destructuring() {
        for (source, expected) in [
            (
                "var a={x:1};var b={before:5,...a,x:3};b.x===3 && b.before===5",
                true,
            ),
            ("var b={...null,...undefined,...{a:4}};b.a===4", true),
            ("var b={...'hi'};b[0]==='h' && b[1]==='i'", true),
            (
                "var b={...[9,8]};b[0]===9 && b[1]===8 && b.length===undefined",
                true,
            ),
            ("var b={...{a:1},...{a:2,b:3}};b.a===2&&b.b===3", true),
            (
                "var s=Symbol('s');var o={};o[s]=4;var b={...o};b[s]===4",
                true,
            ),
            (
                "var o={visible:1};Object.defineProperty(o,'secret',{value:2});var b={...o};b.visible===1&&b.secret===undefined",
                true,
            ),
            ("var o={get n(){return 8;}};var b={...o};b.n===8", true),
            ("var [a,b,c]=[3,4,5];a+b+c===12", true),
            ("let [,x,,y]=[1,2,3,4];x===2&&y===4", true),
            ("const [x]=[];x===undefined", true),
            (
                "var calls=0;function f(){calls++;return [4,5];}var [a,b]=f();calls===1&&a===4&&b===5",
                true,
            ),
            (
                "var sum=0;for(var[t,o,n]=[2,3,4],i=0;i<1;i++){sum=t+o+n;}sum===9",
                true,
            ),
        ] {
            let mut vm = JsRuntime::new();
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(expected),
                "{source}"
            );
        }
        let mut vm = JsRuntime::new();
        for source in [
            "var [x] = null",
            "var [x] = 2",
            "let [a]",
            "var [a, {...b,c}] = [[1,2]]",
        ] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        assert_eq!(
            vm.eval_script("window===self&&self.document===document")
                .unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn function_default_parameters_only_run_for_undefined_arguments() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("function f(a=2,b=a+3){return b;}f()", JsValue::Number(5.0)),
            (
                "function f(a=2,b=a+3){return b;}f(10)",
                JsValue::Number(13.0),
            ),
            ("function f(a=2){return a;}f(null)", JsValue::Null),
            (
                "var f=function(a={value:7}){return a.value;};f(undefined)",
                JsValue::Number(7.0),
            ),
            (
                "function loadAsyncScript(key,url,attrs={}){return attrs.kind || key;}loadAsyncScript('script','/a')",
                JsValue::String("script".into()),
            ),
            (
                "var count=0;function f(x=(count=count+1)){return x;}f(4);f(undefined);count",
                JsValue::Number(1.0),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        assert!(vm.eval_script("function bad(a=){}").is_err());
    }

    #[test]
    fn string_search_uses_utf16_positions_and_receiver_rules() {
        let mut vm = JsRuntime::new();
        for (script, expected) in [
            ("'abcd'.indexOf('bc')", JsValue::Number(1.0)),
            ("'abcd'.indexOf('z')", JsValue::Number(-1.0)),
            ("'banana'.indexOf('an',2)", JsValue::Number(3.0)),
            ("'banana'.indexOf('an',4)", JsValue::Number(-1.0)),
            ("'abc'.indexOf('', 12)", JsValue::Number(3.0)),
            ("'abc'.indexOf('', -2)", JsValue::Number(0.0)),
            ("'🐈xy'.indexOf('x')", JsValue::Number(2.0)),
            ("'x🐈x'.indexOf('x',2)", JsValue::Number(3.0)),
            ("'🍋🍋'.indexOf('🍋',1)", JsValue::Number(2.0)),
            ("'banana'.includes('ana',2)", JsValue::Boolean(true)),
            ("'banana'.includes('ana',4)", JsValue::Boolean(false)),
            ("'abc'.includes('',100)", JsValue::Boolean(true)),
            (
                "String.prototype.indexOf.call('abc', 'b')",
                JsValue::Number(1.0),
            ),
            ("String.prototype.indexOf.length", JsValue::Number(1.0)),
            ("String.prototype.includes.length", JsValue::Number(1.0)),
        ] {
            assert_eq!(vm.eval_script(script).unwrap(), expected, "{script}");
        }
        assert!(
            vm.eval_script("String.prototype.indexOf.call(null, 'a')")
                .is_err()
        );
        for source in [
            "function sloppy(){return typeof this;}sloppy()",
            "function sloppy(){return typeof this;}sloppy.call(null)",
            "function sloppy(){return typeof this;}sloppy.call(undefined)",
        ] {
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::String("object".into()),
                "{source}"
            );
        }
    }

    #[test]
    fn object_define_property_respects_descriptor_flags_and_gc() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            (
                "typeof Object.defineProperty",
                JsValue::String("function".into()),
            ),
            ("Object.defineProperty.length", JsValue::Number(3.0)),
            (
                "var o={};Object.defineProperty(o,'x',{value:7});o.x",
                JsValue::Number(7.0),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7});o.x=99;o.x",
                JsValue::Number(7.0),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7});delete o.x",
                JsValue::Boolean(false),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7});JSON.stringify(o)",
                JsValue::String("{}".into()),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7});var s='';for(var k in o){s+=k;}s",
                JsValue::String(String::new()),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7});var d=Object.getOwnPropertyDescriptor(o,'x');!d.configurable&&!d.enumerable&&!d.writable&&d.value===7",
                JsValue::Boolean(true),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7,writable:true,enumerable:true,configurable:true});o.x=8;JSON.stringify(o)",
                JsValue::String("{\"x\":8}".into()),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:1,writable:true});Object.defineProperty(o,'x',{value:2,writable:false});o.x",
                JsValue::Number(2.0),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:1});Object.defineProperty(o,'x',{value:1});o.x",
                JsValue::Number(1.0),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:1,configurable:true});delete o.x",
                JsValue::Boolean(true),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:1,enumerable:true});var s='';for(var k in o){s+=k;}s",
                JsValue::String("x".into()),
            ),
            (
                "var s=Symbol('s');var o={};Object.defineProperty(o,s,{value:3});o[s]===3 && !delete o[s]",
                JsValue::Boolean(true),
            ),
            (
                "var s=Symbol('s');var o={};Object.defineProperty(o,s,{value:3,configurable:true,writable:true});o[s]=4;delete o[s]",
                JsValue::Boolean(true),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{get:function(){return 13;},configurable:true});o.x",
                JsValue::Number(13.0),
            ),
            (
                "var o={y:0};Object.defineProperty(o,'x',{set:function(value){this.y=value;}});o.x=9;o.y",
                JsValue::Number(9.0),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{get:function(){return 3;}});typeof Object.getOwnPropertyDescriptor(o,'x').get",
                JsValue::String("function".into()),
            ),
            (
                "var o={};Object.defineProperty(o,'x',{value:7,enumerable:true});Object.getOwnPropertyDescriptor(o,'x').enumerable",
                JsValue::Boolean(true),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for source in [
            "Object.defineProperty(null,'x',{value:1})",
            "Object.defineProperty({},'x',null)",
            "Object.defineProperty({},'x',{value:1,get:function(){return 1;}})",
            "Object.defineProperty({},'x',{get:7})",
            "var o={};Object.defineProperty(o,'x',{value:1});Object.defineProperty(o,'x',{value:2})",
            "var o={};Object.defineProperty(o,'x',{value:1});Object.defineProperty(o,'x',{configurable:true})",
            "var o={};Object.defineProperty(o,'x',{value:1});Object.defineProperty(o,'x',{writable:true})",
            "var o=[];Object.defineProperty(o,'length',{value:1})",
            "var s=Symbol('x');Object.defineProperty({},s,{get:2})",
        ] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
        vm.eval_script("var key=Symbol('x'),container={};Object.defineProperty(container,key,{get:function(){return 1;}});").unwrap();
        vm.eval_script("var owned={};Object.defineProperty(owned,'ref',{value:{value:137}});")
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script("container[key]").unwrap(),
            JsValue::Number(1.0)
        );
        assert_eq!(
            vm.eval_script("owned.ref.value").unwrap(),
            JsValue::Number(137.0)
        );
    }

    #[test]
    fn create_element_ns_tracks_namespace_qualified_names_and_rejects_invalid_prefixes() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        for (script, expected) in [
            (
                "typeof document.createElementNS",
                JsValue::String("function".into()),
            ),
            ("document.createElementNS.length", JsValue::Number(2.0)),
            (
                "var svg=document.createElementNS('http://www.w3.org/2000/svg','linearGradient'); svg.namespaceURI",
                JsValue::String("http://www.w3.org/2000/svg".into()),
            ),
            ("svg.tagName", JsValue::String("linearGradient".into())),
            ("svg.localName", JsValue::String("linearGradient".into())),
            ("svg.nodeName", JsValue::String("linearGradient".into())),
            ("svg.prefix", JsValue::Null),
            (
                "var use=document.createElementNS('http://www.w3.org/2000/svg','svg:use');use.prefix==='svg' && use.localName==='use' && use.tagName==='svg:use'",
                JsValue::Boolean(true),
            ),
            (
                "var plain=document.createElementNS(null,'someTag');plain.namespaceURI===null&&plain.tagName==='someTag'&&plain.localName==='someTag'",
                JsValue::Boolean(true),
            ),
            (
                "var html=document.createElement('div');html.namespaceURI==='http://www.w3.org/1999/xhtml'&&html.tagName==='DIV'",
                JsValue::Boolean(true),
            ),
            (
                "var custom=document.createElementNS('http://www.w3.org/1999/xhtml','aBc');custom.localName==='aBc'&&custom.tagName==='ABC'",
                JsValue::Boolean(true),
            ),
            (
                "var xml=document.createElementNS('http://www.w3.org/XML/1998/namespace','xml:lang');xml.prefix==='xml'",
                JsValue::Boolean(true),
            ),
        ] {
            assert_eq!(vm.eval_script(script).unwrap(), expected, "{script}");
        }
        for script in [
            "document.createElementNS(null,'x:y')",
            "document.createElementNS('http://www.w3.org/2000/svg','x:')",
            "document.createElementNS('http://www.w3.org/2000/svg',':x')",
            "document.createElementNS('http://www.w3.org/2000/svg','x:y:z')",
            "document.createElementNS('http://www.w3.org/2000/svg','two names')",
            "document.createElementNS('http://www.w3.org/2000/svg','xml:foo')",
            "document.createElementNS('http://www.w3.org/2000/xmlns/','svg')",
            "document.createElementNS('http://www.w3.org/2000/svg','xmlns')",
            "document.createElementNS('http://www.w3.org/2000/svg','1no')",
            "document.createElementNS('http://www.w3.org/2000/svg')",
            "var other={};other.createElementNS=document.createElementNS;other.createElementNS('http://www.w3.org/2000/svg','svg')",
        ] {
            assert!(vm.eval_script(script).is_err(), "{script}");
        }
        vm.eval_script(
            "var detached=document.createElementNS('http://www.w3.org/2000/svg','svg');",
        )
        .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script("detached.namespaceURI").unwrap(),
            JsValue::String("http://www.w3.org/2000/svg".into())
        );
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        assert!(
            vm.dom_namespaces.is_empty(),
            "stale document namespace state"
        );
    }

    #[test]
    fn array_includes_uses_same_value_zero_and_respects_from_index() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("[1,2,3].includes(2)", true),
            ("[1,2,3].includes(4)", false),
            ("[1,2,3].includes(2,2)", false),
            ("[1,2,3].includes(2,-2)", true),
            ("[1,2,3].includes(1,-1)", false),
            ("[1,2,3].includes(3,Infinity)", false),
            ("[NaN].includes(NaN)", true),
            ("[,].includes(undefined)", true),
            ("[null].includes(undefined)", false),
            ("var item={};[item].includes(item)", true),
            ("Array.prototype.includes.length===1", true),
        ] {
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(expected),
                "{source}"
            );
        }
        assert!(
            vm.eval_script("Array.prototype.includes.call(null, 2)")
                .is_err()
        );
        assert!(vm.eval_script("new Array.prototype.includes(2)").is_err());
    }

    #[test]
    fn live_youtube_array_queue_and_object_reflection_slice() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("var a=[1,2,3];a.shift()", JsValue::Number(1.0)),
            ("var a=[1,2,3];a.shift();a.length", JsValue::Number(2.0)),
            (
                "var a=[1,2,3];a.shift();a[0]===2&&a[1]===3",
                JsValue::Boolean(true),
            ),
            ("var a=[];a.shift()", JsValue::Undefined),
            (
                "var a=[1];a.shift();a.length===0&&!(0 in a)",
                JsValue::Boolean(true),
            ),
            (
                "var a=[,2,,4];a.shift();(0 in a)&&!(1 in a)&&(2 in a)&&a[0]===2&&a[2]===4",
                JsValue::Boolean(true),
            ),
            (
                "var a=[2,3];a.unshift(0,1);a.length===4&&a[0]===0&&a[1]===1&&a[3]===3",
                JsValue::Boolean(true),
            ),
            ("var a=[];a.unshift()", JsValue::Number(0.0)),
            (
                "var a=[,3];a.unshift(1);!(1 in a)&&a[0]===1&&a[2]===3",
                JsValue::Boolean(true),
            ),
            (
                "var a=[1,2];a.shift();a.unshift(8);a[0]===8&&a[1]===2",
                JsValue::Boolean(true),
            ),
            ("Array.prototype.shift.length", JsValue::Number(0.0)),
            ("Array.prototype.unshift.length", JsValue::Number(1.0)),
            (
                "var p={x:4};var o=Object.create(p);o.x===4&&o.__proto__===p",
                JsValue::Boolean(true),
            ),
            (
                "var o=Object.create(null);o.__proto__===null&&typeof o.toString==='undefined'",
                JsValue::Boolean(true),
            ),
            ("typeof Object.create", JsValue::String("function".into())),
            ("Object.create.length", JsValue::Number(2.0)),
            (
                "typeof Object.getOwnPropertyDescriptor",
                JsValue::String("function".into()),
            ),
            (
                "Object.getOwnPropertyDescriptor.length",
                JsValue::Number(2.0),
            ),
            (
                "var d=Object.getOwnPropertyDescriptor({x:4},'x');d.value===4&&d.enumerable&&d.configurable&&d.writable",
                JsValue::Boolean(true),
            ),
            (
                "Object.getOwnPropertyDescriptor({x:4},'other')",
                JsValue::Undefined,
            ),
            (
                "var p={x:4};var o=Object.create(p);Object.getOwnPropertyDescriptor(o,'x')",
                JsValue::Undefined,
            ),
            (
                "var d=Object.getOwnPropertyDescriptor([7,8],'length');d.value===2&&d.writable&&!d.enumerable&&!d.configurable",
                JsValue::Boolean(true),
            ),
            (
                "var s=Symbol('v');var o={};o[s]=10;Object.getOwnPropertyDescriptor(o,s).value===10",
                JsValue::Boolean(true),
            ),
            (
                "var d=Object.getOwnPropertyDescriptor({get x(){return 3}},'x');typeof d.get==='function'&&typeof d.value==='undefined'",
                JsValue::Boolean(true),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for source in [
            "Object.create()",
            "Object.create(1)",
            "Object.create({}, {x:{value:1}})",
            "Object.getOwnPropertyDescriptor(null, 'x')",
            "Array.prototype.shift.call({length:1,0:'x'})",
            "new Object.create({})",
            "new Array.prototype.shift()",
        ] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn original_symbol_primitives_registry_and_distinct_property_keys() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("typeof Symbol", JsValue::String("function".into())),
            ("typeof Symbol('x')", JsValue::String("symbol".into())),
            ("Symbol('x')===Symbol('x')", JsValue::Boolean(false)),
            ("var a=Symbol('x');a===a", JsValue::Boolean(true)),
            (
                "Symbol.for('shared')===Symbol.for('shared')",
                JsValue::Boolean(true),
            ),
            (
                "Symbol.for('shared')===Symbol('shared')",
                JsValue::Boolean(false),
            ),
            (
                "Symbol.keyFor(Symbol.for('shared'))",
                JsValue::String("shared".into()),
            ),
            ("Symbol.keyFor(Symbol('x'))", JsValue::Undefined),
            ("Symbol('test').description", JsValue::String("test".into())),
            ("Symbol().description", JsValue::Undefined),
            (
                "String(Symbol.iterator)",
                JsValue::String("Symbol(Symbol.iterator)".into()),
            ),
            (
                "Symbol('ok').toString()",
                JsValue::String("Symbol(ok)".into()),
            ),
            (
                "Symbol('ok').valueOf()===Symbol('ok')",
                JsValue::Boolean(false),
            ),
            ("Symbol.iterator===Symbol.iterator", JsValue::Boolean(true)),
            (
                "Symbol.iterator===Symbol('Symbol.iterator')",
                JsValue::Boolean(false),
            ),
            ("typeof Symbol.dispose", JsValue::String("symbol".into())),
            (
                "var s=Symbol('x');var o={};o[s]=4;o['Symbol(x)']=99;o[s]===4&&o['Symbol(x)']===99",
                JsValue::Boolean(true),
            ),
            (
                "var a=Symbol.for('a');var b=Symbol.for('b');var o={};o[a]=11;o[b]=12;o[a]===11&&o[b]===12",
                JsValue::Boolean(true),
            ),
            (
                "var s=Symbol('k');var p={};p[s]=5;var c={__proto__:p};c[s]===5",
                JsValue::Boolean(true),
            ),
            (
                "var s=Symbol('k');var o={};o[s]=7;(s in o)&&!('Symbol(k)' in o)",
                JsValue::Boolean(true),
            ),
            (
                "var s=Symbol('k');var o={};o[s]=7;delete o[s];!(s in o)",
                JsValue::Boolean(true),
            ),
            (
                "var s=Symbol('n');var o={};o[s]=1;o[s]++;o[s]",
                JsValue::Number(2.0),
            ),
            (
                "var s=Symbol('hidden');var o={a:1};o[s]=4;var out='';for(var k in o){out+=k;}out",
                JsValue::String("a".into()),
            ),
            (
                "var o={v:Symbol('secret')};JSON.stringify(o)",
                JsValue::String("{}".into()),
            ),
            (
                "var s=Symbol('key');var o={};o[s]=2;JSON.stringify(o)",
                JsValue::String("{}".into()),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for source in [
            "new Symbol('x')",
            "Symbol.keyFor('bad')",
            "Symbol(Symbol('x'))",
            "Symbol('x') + 1",
            "+Symbol('x')",
            "-Symbol('x')",
            "Math.abs(Symbol('x'))",
            "Number(Symbol('x'))",
            "var s=Symbol('x');s++",
            "var o={value:Symbol('x')};o.value++",
        ] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
        vm.eval_script("var keep=Symbol('keep');var root={};root[keep]={value:137};")
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script("root[keep].value").unwrap(),
            JsValue::Number(137.0),
        );
    }

    #[test]
    fn navigator_truthfully_exposes_original_browser_capabilities() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        for (script, expected) in [
            ("navigator === window.navigator", JsValue::Boolean(true)),
            (
                "navigator.userAgent",
                JsValue::String("OPBrowser/0.1 (Windows)".into()),
            ),
            ("navigator.appName", JsValue::String("OPBrowser".into())),
            ("navigator.platform", JsValue::String("Win32".into())),
            ("navigator.language", JsValue::String("en-US".into())),
            ("navigator.languages[0]", JsValue::String("en-US".into())),
            ("navigator.languages.length", JsValue::Number(1.0)),
            ("navigator.cookieEnabled", JsValue::Boolean(false)),
            ("navigator.vendor", JsValue::String(String::new())),
            (
                "typeof navigator.geolocation",
                JsValue::String("undefined".into()),
            ),
            (
                "typeof navigator.serviceWorker",
                JsValue::String("undefined".into()),
            ),
            (
                "typeof navigator.userAgentData",
                JsValue::String("undefined".into()),
            ),
            (
                "typeof navigator.sendBeacon",
                JsValue::String("undefined".into()),
            ),
            (
                "navigator.hardwareConcurrency >= 1 && navigator.hardwareConcurrency <= 64",
                JsValue::Boolean(true),
            ),
        ] {
            assert_eq!(vm.eval_script(script).unwrap(), expected, "{script}");
        }
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        assert_eq!(
            vm.eval_script("navigator === window.navigator && !navigator.cookieEnabled")
                .unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn live_location_exposes_loaded_url_and_rejects_fake_navigation() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        vm.set_page_location(Some("https://pikabu.ru:8443/feed?sort=hot#top"))
            .unwrap();
        for (expression, expected) in [
            ("location.href", "https://pikabu.ru:8443/feed?sort=hot#top"),
            ("location.hostname", "pikabu.ru"),
            ("location.host", "pikabu.ru:8443"),
            ("location.port", "8443"),
            ("location.protocol", "https:"),
            ("location.origin", "https://pikabu.ru:8443"),
            ("location.pathname", "/feed"),
            ("location.search", "?sort=hot"),
            ("location.hash", "#top"),
            ("document.URL", "https://pikabu.ru:8443/feed?sort=hot#top"),
        ] {
            assert_eq!(
                vm.eval_script(expression).unwrap(),
                JsValue::String(expected.into())
            );
        }
        assert_eq!(
            vm.eval_script("window.location === document.location && location === window.location")
                .unwrap(),
            JsValue::Boolean(true)
        );
        assert!(
            vm.eval_script("location.href = 'https://example.com/'")
                .is_err()
        );
        assert!(
            vm.eval_script("window.location = 'https://example.com/'")
                .is_err()
        );
        vm.set_page_location(Some("http://[::1]:8080?x=1")).unwrap();
        assert_eq!(
            vm.eval_script("location.hostname").unwrap(),
            JsValue::String("[::1]".into())
        );
        assert_eq!(
            vm.eval_script("location.pathname").unwrap(),
            JsValue::String("/".into())
        );
    }

    #[test]
    fn comma_operator_preserves_order_without_merging_call_arguments() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("var x=0,y=0; (x=2,y=3); x+y", JsValue::Number(5.0)),
            ("var x=0; false || (x=2,x=4); x", JsValue::Number(4.0)),
            (
                "var x=0; for(var i=0;i<3;i++,x+=2) {} x",
                JsValue::Number(6.0),
            ),
            (
                "var x=0; function pair(a,b){return a*10+b;} pair((x=1,x+2),4)",
                JsValue::Number(34.0),
            ),
            (
                "var x=0; var a=[(x=1,5),8]; a[0]+a[1]+x",
                JsValue::Number(14.0),
            ),
            (
                "function f(){var a=0;return (a=5,a+2);} f()",
                JsValue::Number(7.0),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn compound_assignment_preserves_receiver_evaluation_order() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("var n=1; n+=2; n", JsValue::Number(3.0)),
            ("var n=5; n-=3; n", JsValue::Number(2.0)),
            ("var n=1; n+=2; n+=4; n", JsValue::Number(7.0)),
            (
                "var o={name:'A'};o.name+='B';o.name",
                JsValue::String("AB".into()),
            ),
            (
                "var o={num:3};var calls=0; function get(){calls+=1;return o;} get().num+=4;calls",
                JsValue::Number(1.0),
            ),
            (
                "var o={num:3};var calls=0; function get(){calls+=1;return o;} get().num+=4;o.num",
                JsValue::Number(7.0),
            ),
            (
                "var o={a:1};var keyCalls=0;function key(){keyCalls+=1;return 'a';}o[key()]+=3;keyCalls",
                JsValue::Number(1.0),
            ),
            ("var x=2; var y=(x+=3); y+x", JsValue::Number(10.0)),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn object_literal_accessors_invoke_real_functions_on_original_receiver() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            (
                "var o={_x:3,get x(){return this._x;},set x(v){this._x=v;}};o.x=9;o.x",
                JsValue::Number(9.0),
            ),
            (
                "var o={get x(){return 6;},get x(){return 7;}};o.x",
                JsValue::Number(7.0),
            ),
            (
                "var o={get x(){return 2;}};o.x=17;o.x",
                JsValue::Number(2.0),
            ),
            ("var o={set x(v){this.y=v;}};o.x", JsValue::Undefined),
            (
                "var p={get x(){return this.y;}};var o={__proto__:p,y:6};o.x",
                JsValue::Number(6.0),
            ),
            (
                "var p={set x(v){this.y=v;}};var o={__proto__:p};o.x=8;o.y",
                JsValue::Number(8.0),
            ),
            (
                "var p={get x(){return 2;}};var o={__proto__:p,x:5};o.x",
                JsValue::Number(5.0),
            ),
            (
                "var o={double(v){return v*2;}};o.double(4)",
                JsValue::Number(8.0),
            ),
            ("var o={get(){return 3;}};o.get()", JsValue::Number(3.0)),
            ("var get=4;var o={get};o.get", JsValue::Number(4.0)),
            ("var o={get:5};o.get", JsValue::Number(5.0)),
            ("var o={get 'x'(){return 9;}};o.x", JsValue::Number(9.0)),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for invalid in [
            "var o={get x(v){return v;}};",
            "var o={set x(){}};",
            "var o={set x(a,b){}};",
        ] {
            assert!(vm.eval_script(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn accessor_closures_survive_the_original_js_gc() {
        let mut vm = JsRuntime::new();
        vm.eval_script("var retained=(function(){let secret=12;return {get value(){return secret;},set value(v){secret=v;}};})();")
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script("retained.value=19;retained.value").unwrap(),
            JsValue::Number(19.0)
        );
    }

    #[test]
    fn regex_utf16_offsets_and_plain_string_split_are_consistent() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("var r=/猫/g; r.exec('🐈猫').index", JsValue::Number(2.0)),
            (
                "var r=/猫/g; r.test('🐈猫猫'); r.lastIndex",
                JsValue::Number(3.0),
            ),
            (
                "var r=/猫/g; r.test('🐈猫猫'); r.test('🐈猫猫'); r.lastIndex",
                JsValue::Number(4.0),
            ),
            ("'a.b'.split('.')[1]", JsValue::String("b".into())),
            ("'abc'.split().length", JsValue::Number(1.0)),
            ("'abc'.split('')[2]", JsValue::String("c".into())),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn real_web_regex_literal_methods_and_division_work() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("6 / 2", JsValue::Number(3.0)),
            ("10 / 2 / 5", JsValue::Number(1.0)),
            (" /foo/i.test('FOO')", JsValue::Boolean(true)),
            (" /foo/.test('bar')", JsValue::Boolean(false)),
            (" /[&\\u00A0]/g.test('a&b')", JsValue::Boolean(true)),
            (" /\\d+/.exec('a12b')[0]", JsValue::String("12".into())),
            ("'a b  c'.split(/\\s+/)[2]", JsValue::String("c".into())),
            ("'A-b-C'.replace(/-/g,'_')", JsValue::String("A_b_C".into())),
            ("'A-b-C'.replace(/-/,'_')", JsValue::String("A_b-C".into())),
            ("'abc'.match(/[a-z]/g).length", JsValue::Number(3.0)),
            (
                r#"'https://www.youtube.com/foo'.replace(/https:\/\/www\.youtube\.com\//g,'')"#,
                JsValue::String("foo".into()),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn legacy_regexp_braces_preserve_quantifiers_classes_and_escapes() {
        let mut vm = JsRuntime::new();
        for src in [
            r"/{[^}]*?}/.test('p{color:red}')",
            r"/a{2,3}b{1,}c{2}/.test('aaabbcc')",
            r"/\{[{}]\}/u.test('{{}')",
            r"/a{1x}/.test('a{1x}')",
            r"/[^\s=[]+/.exec('button[disabled]')[0]==='button'",
        ] {
            assert_eq!(
                vm.eval_script(src).unwrap(),
                JsValue::Boolean(true),
                "{src}"
            );
        }
        assert!(vm.eval_script("/{x}/u").is_err());
        assert!(vm.eval_script("/a{3,2}/").is_err());
    }

    #[test]
    fn regex_literal_rejects_unsupported_features_and_bounded_input() {
        let mut vm = JsRuntime::new();
        for source in [
            "/abc/gg",
            "/[abc/",
            "/unterminated",
            "/(?=a)/.test('a')",
            "/(a)\\1/.test('aa')",
        ] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
        let long = format!("/a/.test('{}')", "a".repeat(65537));
        assert!(vm.eval_script(&long).is_err());
    }

    #[test]
    fn real_web_labeled_statements_control_correct_outer_targets() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("var x=0; end:{x=1;break end;x=99;}x", JsValue::Number(1.0)),
            (
                "var x=0; outer:inner:{x=4;break outer;x=99;}x",
                JsValue::Number(4.0),
            ),
            (
                "var i=0; escape:for(i=0;i<5;i++){if(i===3)break escape;}i",
                JsValue::Number(3.0),
            ),
            (
                "var n=0; outer:while(true){while(true){n=7;break outer;}}n",
                JsValue::Number(7.0),
            ),
            (
                "var n=0; outer:for(var i=0;i<5;i++){if(i<3)continue outer;n=i;break outer;}n",
                JsValue::Number(3.0),
            ),
            (
                "var n=0; alpha:beta:for(var i=0;i<3;i++){n+=1;continue alpha;}n",
                JsValue::Number(3.0),
            ),
            (
                "var n=0; outer:for(const v of [1,2,3]){if(v===2)continue outer;n+=v;}n",
                JsValue::Number(4.0),
            ),
            (
                "var n=0; outer:for(let k in {a:1,b:2}){n+=1;break outer;}n",
                JsValue::Number(1.0),
            ),
            (
                "var n=0; tag:switch(5){case 5:n=5;break tag;default:n=8;}n",
                JsValue::Number(5.0),
            ),
            (
                "var n=0; while(true){tag:{n=1;break;}n=99;}n",
                JsValue::Number(1.0),
            ),
            (
                "var n=0;try{tag:{n=1;break tag;n=9;}}finally{n+=2;}n",
                JsValue::Number(3.0),
            ),
            (
                "var n=0; tag:{for(var i=0;i<4;i++){if(i===2)break tag;n+=1;}}n",
                JsValue::Number(2.0),
            ),
            (
                "var n=0; outer:do{n+=1;if(n===2)break outer;}while(true);n",
                JsValue::Number(2.0),
            ),
            (
                "var n=0; outer:try{n=1;break outer;n=100;}finally{n+=2;}n",
                JsValue::Number(3.0),
            ),
            (
                "var n=0; outer:for(var i=0;i<3;i++){try{if(i<2)continue outer;break outer;}finally{n+=1;}}n",
                JsValue::Number(3.0),
            ),
            (
                "var n=0; outer:while(true){try{try{break outer;}finally{n+=2;}}finally{n+=3;}}n",
                JsValue::Number(5.0),
            ),
            (
                "var n=0; outer:for(var i=0;i<4;i++){try{try{continue outer;}finally{n+=1;}}finally{n+=2;}}n",
                JsValue::Number(12.0),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn real_web_labeled_control_rejects_invalid_targets() {
        let mut vm = JsRuntime::new();
        for source in [
            "a: a: {break a;}",
            "break absent;",
            "continue absent;",
            "a: {continue a;}",
            "outer: for(;;){function nested(){break outer;}break;}",
            "outer: while(true){function nested(){continue outer;}break;}",
            "a: {b: {continue a;}}",
        ] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn modern_for_in_enumerates_own_properties_and_handles_youtube_form() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            (
                "var obj={b:2,a:1}; var key; var total=0; for(key in obj) {total=total+obj[key];} total",
                JsValue::Number(3.0),
            ),
            (
                "var keys=''; for(const k in {b:2,a:1}) {keys=keys+k;} keys",
                JsValue::String("ab".into()),
            ),
            (
                "var keys=''; for(let k in [4,,6]) {keys=keys+k;} keys",
                JsValue::String("02".into()),
            ),
            (
                "var keys=''; for(const k in 'abc') {keys=keys+k;} keys",
                JsValue::String("012".into()),
            ),
            (
                "var seen=false; for(var k in null) {seen=true;} seen",
                JsValue::Boolean(false),
            ),
            (
                "var seen=false; for(var k in undefined) {seen=true;} seen",
                JsValue::Boolean(false),
            ),
            (
                "var total=0; for(let k in {x:1,y:2,z:3}) {if(k==='y') continue; if(k==='z') break; total=total+1;} total",
                JsValue::Number(1.0),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn real_web_regexp_constructor_reuses_native_regex_subset() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("typeof RegExp", JsValue::String("function".into())),
            ("RegExp().source", JsValue::String("(?:)".into())),
            ("RegExp('ab','g').flags", JsValue::String("g".into())),
            ("RegExp('ab','g').global", JsValue::Boolean(true)),
            ("new RegExp('a','i').test('Aha')", JsValue::Boolean(true)),
            ("RegExp('(ab)+').test('xabab')", JsValue::Boolean(true)),
            (
                "new RegExp('a','g').exec('cat')[0]",
                JsValue::String("a".into()),
            ),
            ("RegExp(/abc/i).flags", JsValue::String("i".into())),
            ("RegExp(/ab/g).source", JsValue::String("ab".into())),
            ("new RegExp(/ab/g,'i').flags", JsValue::String("i".into())),
            ("new RegExp('a') instanceof RegExp", JsValue::Boolean(true)),
            ("/ab/ instanceof RegExp", JsValue::Boolean(true)),
            (
                "'ababa'.match(new RegExp('ab','g')).length",
                JsValue::Number(2.0),
            ),
            ("RegExp.length", JsValue::Number(2.0)),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        assert!(vm.eval_script("RegExp('a','gg')").is_err());
        assert!(vm.eval_script("new RegExp('a','z')").is_err());
        assert!(vm.eval_script("RegExp('(?<=a)b')").is_err());
    }

    #[test]
    fn real_web_math_intrinsic_values_and_functions() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("typeof Math", JsValue::String("object".into())),
            ("typeof Math.floor", JsValue::String("function".into())),
            ("Math.floor(3.9)", JsValue::Number(3.0)),
            ("Math.ceil(-3.9)", JsValue::Number(-3.0)),
            ("Math.abs(-7)", JsValue::Number(7.0)),
            ("Math.trunc(-3.9)", JsValue::Number(-3.0)),
            ("Math.sqrt(81)", JsValue::Number(9.0)),
            ("Math.pow(2,5)", JsValue::Number(32.0)),
            ("Math.max(1,8,2)", JsValue::Number(8.0)),
            ("Math.min(1,8,2)", JsValue::Number(1.0)),
            ("Math.sign(-3)", JsValue::Number(-1.0)),
            ("Math.round(-1.5)", JsValue::Number(-1.0)),
            ("Math.round(2.5)", JsValue::Number(3.0)),
            ("Math.sin(0)", JsValue::Number(0.0)),
            ("Math.cos(0)", JsValue::Number(1.0)),
            ("Math.atan2(0,1)", JsValue::Number(0.0)),
            ("Math.abs(-Math.PI)===Math.PI", JsValue::Boolean(true)),
            ("Math.E>2&&Math.LN2>0&&Math.SQRT2>1", JsValue::Boolean(true)),
            ("Math.floor.length", JsValue::Number(1.0)),
            ("Math.random.length", JsValue::Number(0.0)),
            ("Math.max()", JsValue::Number(f64::NEG_INFINITY)),
            ("Math.min()", JsValue::Number(f64::INFINITY)),
            ("1/Math.round(-0.1)", JsValue::Number(f64::NEG_INFINITY)),
            ("1/Math.sign(-0)", JsValue::Number(f64::NEG_INFINITY)),
            ("Math.random()*1E9>>>0 < 1000000000", JsValue::Boolean(true)),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        for _ in 0..64 {
            let JsValue::Number(value) = vm.eval_script("Math.random()").unwrap() else {
                panic!("Math.random must produce a number");
            };
            assert!((0.0..1.0).contains(&value), "out of range: {value}");
        }
        assert!(vm.eval_script("new Math.random()").is_err());
        assert!(vm.eval_script("Math.floor()").unwrap().to_number().is_nan());
        assert!(
            vm.eval_script("Math.max(1,NaN)")
                .unwrap()
                .to_number()
                .is_nan()
        );
    }

    #[test]
    fn real_web_shifts_and_compound_assignments_use_js_32_bit_rules() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("1<<3", JsValue::Number(8.0)),
            ("1<<31", JsValue::Number(-2147483648.0)),
            ("-1>>>0", JsValue::Number(4294967295.0)),
            ("-8>>2", JsValue::Number(-2.0)),
            ("1<<33", JsValue::Number(2.0)),
            ("3+1<<2", JsValue::Number(16.0)),
            ("8>>1+1", JsValue::Number(2.0)),
            ("1<<4>>>2", JsValue::Number(4.0)),
            ("(1<<31)>>>0", JsValue::Number(2147483648.0)),
            ("var x=1;x<<=4;x", JsValue::Number(16.0)),
            ("var x=16;x>>=2;x", JsValue::Number(4.0)),
            ("var x=-1;x>>>=0;x", JsValue::Number(4294967295.0)),
            ("var x=9;x*= -1;x", JsValue::Number(-9.0)),
            ("var x=15;x/=3;x", JsValue::Number(5.0)),
            ("var x=13;x%=5;x", JsValue::Number(3.0)),
            (
                "var o={rate:2};var calls=0;function get(){calls+=1;return o;}get().rate*=-1;calls===1&&o.rate===-2",
                JsValue::Boolean(true),
            ),
            (
                "var o={x:-1};var calls=0;function get(){calls+=1;return o;}get().x>>>=0;calls===1&&o.x===4294967295",
                JsValue::Boolean(true),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn live_youtube_for_in_rhs_comma_expression_runs_side_effects_once() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            (
                "var obj={};var target={a:1,b:2};var x;var count=0;for(x in obj.key=7,target){count+=1;}count===2&&obj.key===7",
                JsValue::Boolean(true),
            ),
            (
                "var seen='';var passes=0;function side(){passes+=1;return {wrong:1};}for(const k in side(),{a:1,b:2}){seen+=k;}seen==='ab'&&passes===1",
                JsValue::Boolean(true),
            ),
            (
                "var y='';var key='';for(key in ({a:1},{z:9})){y+=key;}y",
                JsValue::String("z".into()),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        assert!(vm.eval_script("for(const x of [1,2],[3,4]){}").is_err());
    }

    #[test]
    fn modern_for_of_iterates_arrays_strings_and_nested_loops() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            (
                "var total=0; for(const value of [1,2,3]) {total=total+value;} total",
                JsValue::Number(6.0),
            ),
            (
                "var total=0; for(let value of [1,,3]) {total=total+(value===undefined?10:value);} total",
                JsValue::Number(14.0),
            ),
            (
                "var result=''; for(const letter of 'A🐈B') {result=result+letter;} result",
                JsValue::String("A🐈B".into()),
            ),
            (
                "var total=0; for(let x of [1,2]) {for(const y of [3,4]) {total=total+x*y;}} total",
                JsValue::Number(21.0),
            ),
            (
                "var out=0; for(const n of [1,2,3,4]) {if(n===2) continue; if(n===4) break; out=out+n;} out",
                JsValue::Number(4.0),
            ),
            (
                "var funcs=[]; for(let n of [1,2,3]) {funcs.push(()=>n);} funcs[0]()+funcs[1]()+funcs[2]()",
                JsValue::Number(6.0),
            ),
            ("for (var last of [5,6]) {} last", JsValue::Number(6.0)),
            (
                "var current=0; for(current of [9,8]) {} current",
                JsValue::Number(8.0),
            ),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn modern_for_of_fails_closed_on_noniterables_and_excessive_work() {
        let mut vm = JsRuntime::new();
        assert!(vm.eval_script("for(const x of null) {}").is_err());
        assert!(vm.eval_script("for(const x of {a:1}) {}").is_err());
        let long = format!("for(const x of '{}') {{}}", "a".repeat(4097));
        assert!(vm.eval_script(&long).is_err());
    }

    #[test]
    fn modern_nullish_coalescing_preserves_values_and_short_circuits() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("null ?? 17", JsValue::Number(17.0)),
            ("undefined ?? 19", JsValue::Number(19.0)),
            ("false ?? true", JsValue::Boolean(false)),
            ("0 ?? 25", JsValue::Number(0.0)),
            ("'' ?? 'fallback'", JsValue::String(String::new())),
            ("null ?? undefined ?? 31", JsValue::Number(31.0)),
            ("null ?? 7 ? 4 : 5", JsValue::Number(4.0)),
            ("null ?? (false || true)", JsValue::Boolean(true)),
            ("(null ?? false) || 6", JsValue::Number(6.0)),
        ] {
            assert_eq!(vm.eval_script(source).unwrap(), expected, "{source}");
        }
        vm.eval_script("var calls = 0; function side() { calls = calls + 1; return 42; }")
            .unwrap();
        assert_eq!(vm.eval_script("0 ?? side()").unwrap(), JsValue::Number(0.0));
        assert_eq!(vm.eval_script("calls").unwrap(), JsValue::Number(0.0));
        assert_eq!(
            vm.eval_script("undefined ?? side()").unwrap(),
            JsValue::Number(42.0)
        );
        assert_eq!(vm.eval_script("calls").unwrap(), JsValue::Number(1.0));
        assert_eq!(
            vm.eval_script("null ?? `x${true && false}`").unwrap(),
            JsValue::String("xfalse".into())
        );
    }

    #[test]
    fn nullish_rejects_unparenthesized_boolean_mixing() {
        for source in [
            "null ?? true || false",
            "false || null ?? 3",
            "true && null ?? 9",
            "null ?? false && true",
        ] {
            assert!(crate::parse_script(source).is_err(), "{source}");
        }
        for source in [
            "null ?? (true || false)",
            "(false || null) ?? 3",
            "true && (null ?? 9)",
            "null ?? (false && true)",
        ] {
            assert!(crate::parse_script(source).is_ok(), "{source}");
        }
    }

    #[test]
    fn navigation_timing_uses_the_page_clock_and_read_only_integer_milliseconds() {
        let origin = Instant::now();
        let mut vm = JsRuntime::with_instruction_budget_and_time_origin(
            DEFAULT_INSTRUCTION_BUDGET,
            origin,
            UNIX_EPOCH + Duration::from_micros(1_000_750),
        );
        vm.set_document_response_timing(
            origin + Duration::from_micros(1_500),
            origin + Duration::from_micros(5_750),
        );
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        assert_eq!(
            vm.eval_script(
                "var timing = performance.timing; performance.timing = null;\
                 timing.navigationStart = 0; timing.responseStart = 0; timing.responseEnd = 0;\
                 timing === window.performance.timing && timing.navigationStart === 1000 &&\
                 timing.responseStart === 1002 && timing.responseEnd === 1006"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn real_web_performance_now_is_monotonic_and_has_a_stable_time_origin() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        assert_eq!(
            vm.eval_script(
                "typeof performance === 'object' && window.performance === performance && \
                 typeof performance.now === 'function' && performance.now.length === 0 && \
                 performance.timeOrigin > 1600000000000 && \
                 performance.timing.navigationStart === Math.floor(performance.timeOrigin) && \
                 performance.timing.responseStart === 0 && performance.timing.responseEnd === 0 && \
                 performance.now() >= 0 && performance.now() < 60000"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        let first = vm.eval_script("performance.now()").unwrap();
        std::thread::sleep(Duration::from_millis(2));
        let second = vm.eval_script("performance.now()").unwrap();
        let (JsValue::Number(first), JsValue::Number(second)) = (first, second) else {
            panic!("performance.now must return numbers");
        };
        assert!(second >= first + 1.0, "monotonic performance clock stalled");
        assert!(vm.eval_script("performance.now.call({})").is_err());
        assert!(vm.eval_script("new performance.now()").is_err());
    }

    #[test]
    fn real_web_image_constructor_creates_native_img_and_reflects_attributes() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        for source in [
            "typeof Image === 'function' && Image.length === 2 && window.Image === Image",
            "var img = new Image(30, 12); img.tagName === 'IMG' && img.nodeType === 1 && img.width === 30 && img.height === 12 && img.getAttribute('width') === '30'",
            "img.src='data:image/png,abc'; img.alt='sample'; img.getAttribute('src') === img.src && img.getAttribute('alt') === 'sample'",
            "img.setAttribute('src','test.png'); img.src === 'test.png'",
            "img.width = 64; img.height = 24; img.getAttribute('width') === '64' && img.height === 24",
            "var plain = Image(); plain.tagName === 'IMG' && plain.src === '' && plain.width === 0",
            "var normal = document.createElement('img'); normal.src='x.png'; normal.getAttribute('src') === 'x.png'",
            "var parent = document.createElement('div'); parent.appendChild(img) === img && img.parentNode === parent",
        ] {
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        let operations = vm.take_dom_operations();
        assert!(operations.iter().any(|op| matches!(
            op, DomOperation::SetAttribute { name, value, .. } if name == "src" && value == "test.png"
        )));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script("img.src").unwrap(),
            JsValue::String("test.png".into())
        );
        for source in ["new Image(-1)", "new Image(9000)", "new Image(4, -3)"] {
            assert!(vm.eval_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn real_web_arrow_functions_capture_this_arguments_and_closure() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        for source in [
            "var twice = x => x * 2; twice(9) === 18 && twice.length === 1",
            "var f = (a = 2) => a; f() === 2 && f(3) === 3",
            "var f = ({a}) => a; f({a:5}) === 5",
            "var add = (a, b) => a + b; add(5, 7) === 12 && add.length === 2",
            "var make = x => y => x + y; make(4)(8) === 12",
            "var block = (x) => { var y = x + 1; return y * 2; }; block(6) === 14",
            "var object = () => ({a: 9}); object().a === 9",
            "var zero = () => 5; zero() === 5 && zero.prototype === undefined",
            "var scope = { value: 11, make: function() { return () => this.value; } }; scope.make()() === 11",
            "function outer(a) { return () => arguments[0]; } outer(23)(77) === 23",
            "var holder = { value: 4, get: () => this }; holder.get() === window",
            "var ordinary = function(x){ return x + 1; }; ordinary(3) === 4",
            "(() => 'inline')() === 'inline'",
            "((3 + 4) * 2) === 14",
        ] {
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        vm.eval_script("var stable = ((secret) => () => secret)(91)")
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(vm.eval_script("stable()").unwrap(), JsValue::Number(91.0));
        for source in [
            "new (() => 3)()",
            "var fn = x => x; new fn(1)",
            "var f = (...r, a) => a",
            "var f = ({a:}) => a",
        ] {
            assert!(
                vm.eval_script(source).is_err(),
                "unsupported/invalid arrow should fail: {source}"
            );
        }
    }

    #[test]
    fn real_web_template_strings_interpolate_in_order_and_preserve_unicode() {
        let mut vm = JsRuntime::new();
        for (source, expected) in [
            ("`Hello`", "Hello"),
            ("`line\r\nnext`", "line\nnext"),
            (
                "`number ${42}, bool ${true}, missing ${undefined}, null ${null}`",
                "number 42, bool true, missing undefined, null null",
            ),
            ("`${({a: [7, 8]}).a[0]} `", "7 "),
            ("`nested ${`value ${3}`} end`", "nested value 3 end"),
            (
                r"`escaped \${nope}, backtick \`, euro €`",
                "escaped ${nope}, backtick `, euro €",
            ),
            (r"`emoji \u{1f680} / hex \x41`", "emoji 🚀 / hex A"),
            ("`a${1}b${2}c`", "a1b2c"),
        ] {
            assert_eq!(
                vm.eval_script(source).unwrap(),
                JsValue::String(expected.into()),
                "{source}"
            );
        }
        assert_eq!(
            vm.eval_script(
                "var sequence=''; function step(n) { sequence = sequence + n; return n; } \
                 var label = `${step('A')}${step('B')}`; sequence === 'AB' && label === 'AB'"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            vm.eval_script("function tag(x) { return x; } tag`text`[0]")
                .unwrap(),
            JsValue::String("text".into())
        );
        assert_eq!(
            vm.eval_script("function tag(x,n) { return x.length+n; } tag`a${1}`")
                .unwrap(),
            JsValue::Number(3.0)
        );
        for source in [
            r"`never closed",
            r"`bad ${ 2",
            r"`bad ${}`",
            r"`bad \xZ0`",
            r"`bad \uD800`",
        ] {
            assert!(
                vm.eval_script(source).is_err(),
                "expected template syntax error: {source}"
            );
        }
    }

    #[test]
    fn real_web_delete_operator_evaluates_references_and_preserves_array_length() {
        let mut runtime = JsRuntime::new();
        runtime
            .install_dom_snapshot(Vec::<DomElementSnapshot>::new())
            .unwrap();
        for source in [
            "var obj={x:4}; delete obj.x && obj.x === undefined",
            "var obj={x:4}; delete obj['x'] && !('x' in obj)",
            "var obj={x:4}; delete obj.absent",
            "var obj={x:4}; var trace=''; delete obj[(trace=trace+'a')] && trace === 'a'",
            "var array=[10,20,30]; delete array[1] && array.length === 3 && !(1 in array)",
            "var array=[10]; !delete array.length && array.length === 1",
            "var n=2; !delete n && n === 2",
            "delete neverDeclared",
            "delete (4 + 5)",
            "var c=0; delete (c=c+1) && c===1",
            "!delete window.Array && typeof Array === 'function'",
        ] {
            assert_eq!(
                runtime.eval_script(source).unwrap(),
                JsValue::Boolean(true),
                "{source}"
            );
        }
        assert!(runtime.eval_script("delete null.x").is_err());
        assert!(runtime.eval_script("delete undefined['x']").is_err());
    }

    #[test]
    fn real_web_bitwise_and_or_xor_obey_js_precedence_and_to_int32() {
        let mut runtime = JsRuntime::new();
        for (source, expected) in [
            ("5 & 3", 1.0),
            ("5 | 2", 7.0),
            ("5 ^ 3", 6.0),
            ("1 | 2 & 4 ^ 3", 3.0),
            ("1 ^ 3 & 1", 0.0),
            ("1 & 1 == 1", 1.0),
            ("-1 & 5", 5.0),
            ("4294967295 | 0", -1.0),
            ("4294967296 ^ 7", 7.0),
            ("2147483648 | 0", -2147483648.0),
            ("void 0 | 4", 4.0),
            ("0 / 0 | 6", 6.0),
            ("true ^ 3", 2.0),
            ("~0", -1.0),
            ("~-1", 0.0),
            ("~4294967295", 0.0),
            ("~~3", 3.0),
            ("~4 & 3", 3.0),
        ] {
            assert_eq!(
                runtime.eval_script(source).unwrap(),
                JsValue::Number(expected),
                "{source}"
            );
        }
    }

    #[test]
    fn evaluates_precedence_and_persistent_globals() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime.eval_script("let x = 1 + 2 * 3; x").unwrap(),
            JsValue::Number(7.0)
        );
        assert_eq!(
            runtime.eval_script("x = x - 2; x / 5").unwrap(),
            JsValue::Number(1.0)
        );
        assert_eq!(runtime.global("x"), Some(&JsValue::Number(5.0)));
    }

    #[test]
    fn m419_string_char_at_handles_positions_and_boxed_receivers() {
        let mut vm = JsRuntime::new();
        let source = r#"
            var plain="Hello";
            var boxed=new String("Hi");
            plain.charAt(0)==="H" && plain.charAt(4)==="o" &&
            plain.charAt(5)==="" && plain.charAt(-1)==="" &&
            plain.charAt(1.99)==="e" && plain.charAt(NaN)==="H" &&
            boxed.charAt(1)==="i" && boxed.length===2 &&
            String.prototype.charAt.length===1 &&
            String.prototype.charAt(0)==="" &&
            typeof "hello".charAt==="function" &&
            (new Number(42)).toString()==="42"
        "#;
        assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
        assert!(
            vm.eval_script(
                "var error=false; try{String.prototype.charAt(0)}catch(e){error=true}; error"
            )
            .is_ok()
        ); // prototype itself is a normal object, converted to text
    }

    #[test]
    fn m419_array_push_pop_preserves_length_holes_and_receiver_checks() {
        let mut vm = JsRuntime::new();
        let src = r#"
            var a=[1,2];
            var x=a.push(3,4);
            var y=a.pop();
            var z=a.pop();
            var n=a.pop();
            var m=a.pop();
            var missing=a.pop();
            var gap=new Array(2);
            var blank=gap.pop();
            var end=gap.push("X");
            x===4 && y===4 && z===3 && n===2 && m===1 &&
            missing===undefined && a.length===0 &&
            blank===undefined && gap.length===2 &&
            end===2 && gap[1]==="X" &&
            Array.prototype.push.length===1 &&
            Array.prototype.pop.length===0
        "#;
        assert_eq!(vm.eval_script(src).unwrap(), JsValue::Boolean(true));
        assert_eq!(
            vm.eval_script("var a=[]; a.pop()").unwrap(),
            JsValue::Undefined
        );
        assert!(vm.eval_script("Array.prototype.push(3)").is_err());
    }

    #[test]
    fn m419_syntax_error_is_constructor_and_json_parse_throws_it() {
        let mut vm = JsRuntime::new();
        assert_eq!(vm.eval_script(
            "var a=new SyntaxError('bad');\
             var caught=false;\
             try{JSON.parse('{bad')}catch(e){caught=e instanceof SyntaxError && e.name==='SyntaxError'}\
             caught && a instanceof SyntaxError && a instanceof Error && a.message==='bad'"
        ).unwrap(),JsValue::Boolean(true));
    }

    #[test]
    fn array_and_number_static_methods_preserve_types_and_edge_values() {
        let mut vm = JsRuntime::new();
        assert_eq!(
            vm.eval_script(
                "Array.isArray([]) && !Array.isArray({length:3}) && !Array.isArray() && \
             Array.of().length===0 && Array.of(5).length===1 && \
             Array.of(5)[0]===5 && Array.of(1,2,3)[2]===3 && \
             Number.isNaN(NaN) && !Number.isNaN('NaN') && \
             !Number.isNaN(undefined) && !Number.isNaN(0) && \
             Number.isFinite(1) && Number.isFinite(0) && \
             !Number.isFinite('1') && !Number.isFinite(Infinity) && \
             !Number.isFinite(NaN)"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn object_is_implements_same_value_negative_zero_nan_identity() {
        let mut vm = JsRuntime::new();
        assert_eq!(
            vm.eval_script(
                "var object={}; \
             Object.is(NaN,NaN) && !Object.is(0,-0) && Object.is(-0,-0) && \
             Object.is(0,0) && Object.is(object,object) && \
             !Object.is({}, {}) && !Object.is(1,'1') && \
             Object.is(undefined,undefined) && Object.is(null,null)"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            vm.eval_script("Object.is.length === 2 && Array.isArray.length === 1")
                .unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn typeof_handles_unbound_names_functions_and_property_errors() {
        let mut vm = JsRuntime::new();
        assert_eq!(
            vm.eval_script(
                "typeof unknownName === 'undefined' && typeof undefined === 'undefined' && \
             typeof null === 'object' && typeof true === 'boolean' && \
             typeof 42 === 'number' && typeof 'hello' === 'string' && \
             typeof MathMissing === 'undefined' && \
             typeof (function(){}) === 'function' && \
             typeof JSON.parse === 'function' && \
             typeof ({x:1}) === 'object' && \
             typeof [1] === 'object'"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        assert!(vm.eval_script("typeof (null).missing").is_err());
        assert_eq!(
            vm.eval_script("var counter=0; typeof (counter=9); counter")
                .unwrap(),
            JsValue::Number(9.0)
        );
    }

    #[test]
    fn conditional_operator_is_lazy_and_right_associative() {
        let mut vm = JsRuntime::new();
        assert_eq!(
            vm.eval_script(
                "var count=0; \
             var a=true ? 5 : (count=1); \
             var b=false ? (count=2) : 3; \
             var c=false ? 1 : true ? 7 : 8; \
             var d=true ? false ? 1 : 6 : 4; \
             count===0 && a===5 && b===3 && c===7 && d===6 && \
             (false || true ? 'yes':'no')==='yes'"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        assert!(vm.eval_script("true ? 1;").is_err());
        assert_eq!(
            vm.eval_script("true ? 11 : missingName").unwrap(),
            JsValue::Number(11.0)
        );
    }

    #[test]
    fn boxed_primitives_have_identity_and_prototype_value_of() {
        let mut vm = JsRuntime::new();
        let script = r#"
            var a = new Number(3);
            var b = new Number(3);
            var c = new String("hey");
            var d = new Boolean(false);
            a !== b && a !== 3 && a == 3 &&
            a instanceof Number && !(a instanceof String) &&
            b instanceof Number && c instanceof String &&
            d instanceof Boolean && d.valueOf() === false &&
            d.toString() === "false" &&
            c.valueOf() === "hey" && c.toString() === "hey" &&
            a.valueOf() === 3 && a.toString() === "3" &&
            new Number(4) == 4 && (Object("foo") instanceof String) &&
            (Object(1) instanceof Number) &&
            Object(a) === a && Object(false) == false;
        "#;
        assert_eq!(vm.eval_script(script).unwrap(), JsValue::Boolean(true));
    }

    #[test]
    fn primitive_conversion_order_and_user_exception_semantics() {
        let mut vm = JsRuntime::new();
        let script = r#"
            var calls = "";
            var v = {
                valueOf: function(){ calls = calls + "v"; return {}; },
                toString: function(){ calls = calls + "s"; return "8"; }
            };
            var x = v + 1;
            var y = v == 8;
            var z = v >= "7";
            var thrown = "";
            try {
                ({ valueOf: function(){ throw "boom"; },
                   toString: function(){ return 1; }}) + 2;
            } catch (e) { thrown = e; }
            var bothThrow = false;
            try {
                ({ valueOf: function(){ return {}; },
                   toString: function(){ return {}; }}) + 2;
            } catch (e) { bothThrow = e instanceof TypeError; }
            x === "81" && y && z && calls === "vsvsvs" &&
                thrown === "boom" && bothThrow;
        "#;
        assert_eq!(vm.eval_script(script).unwrap(), JsValue::Boolean(true));
    }

    #[test]
    fn instanceof_void_and_sloppy_global_assignment() {
        let mut vm = JsRuntime::new();
        let source = r#"
            function Example(){ this.ready = true; }
            var entry = new Example();
            var side = 0;
            function createGlobal(){ missingGlobal = 13; }
            createGlobal();
            var empty = void (side = side + 2);
            var caught = false;
            try { entry instanceof 5; }
            catch(e) { caught = e instanceof TypeError; }
            var invalidProto = false;
            function Broken(){}
            Broken.prototype = 1;
            try { entry instanceof Broken; }
            catch(e) { invalidProto = e instanceof TypeError; }
            entry instanceof Example && !(entry instanceof Number) &&
            !("hey" instanceof String) && empty === undefined &&
            side === 2 && missingGlobal === 13 && caught && invalidProto;
        "#;
        assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
    }

    #[test]
    fn invalid_boxed_primitive_receiver_throws() {
        let mut vm = JsRuntime::new();
        let source = r#"
            var method = Number.prototype.valueOf;
            var invalid = false;
            try { method.call(); } catch(e){invalid=e instanceof TypeError;}
            var invalid2=false;
            try { ({}).valueOf() === undefined; } catch(e) { invalid2=true; }
            // call/apply are still missing; the direct borrowed method
            // receives the non-Number global this.
            var invalid3=false;
            try { method(); } catch(e) {invalid3=e instanceof TypeError;}
            invalid3 && !invalid2;
        "#;
        // The test avoids requiring Function.prototype.call, which is
        // outside our implemented subset.
        assert_eq!(vm.eval_script(source).unwrap(), JsValue::Boolean(true));
    }

    #[test]
    fn standard_number_boolean_string_object_and_array_initial_slice() {
        let mut vm = JsRuntime::new();
        let result = vm
            .eval_script(
                "Boolean(0) === false && Boolean('x') === true && \
             Number() === 0 && Number('0xff') === 255 && \
             Number('0b101') === 5 && Number('0o11') === 9 && \
             String() === '' && String(42) === '42' && \
             isNaN('bad') && !isNaN('12') && \
             isFinite('0xf') && !isFinite(Infinity) && \
             Number.POSITIVE_INFINITY === Infinity && \
             Number.NEGATIVE_INFINITY === -Infinity && \
             Number.MAX_VALUE > 1 && Number.MIN_VALUE > 0 && \
             Array(3).length === 3 && Array('a')[0] === 'a' && \
             Object().x === undefined && Object({x:5}).x === 5",
            )
            .unwrap();
        assert_eq!(result, JsValue::Boolean(true));
        let error = vm.eval_script("Array(-1);").unwrap_err();
        assert_eq!(error.kind, JsErrorKind::Type);
        let error = vm.eval_script("Array(10000);").unwrap_err();
        assert_eq!(error.kind, JsErrorKind::ExecutionLimit);
    }

    #[test]
    fn supports_string_concat_truthiness_and_comparison() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime.eval_script("'op' + 'browser'").unwrap(),
            JsValue::String("opbrowser".into())
        );
        assert_eq!(runtime.eval_script("!0").unwrap(), JsValue::Boolean(true));
        assert_eq!(
            runtime.eval_script("2 * 4 >= 8").unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            runtime.eval_script("'2' == 2").unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            runtime.eval_script("'2' === 2").unwrap(),
            JsValue::Boolean(false)
        );
    }

    #[test]
    fn dom_click_handlers_survive_scripts_and_mutate_text() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "control".into(),
                text_content: "Click".into(),
            },
            DomElementSnapshot {
                node: 2,
                id: "result".into(),
                text_content: "Before".into(),
            },
        ])
        .unwrap();
        vm.eval_script("var button = document.getElementById('control'); var count=0;          button.addEventListener('click', function(event) {            count=count+1;            document.getElementById('result').textContent='count: '+count;          });").unwrap();
        assert!(vm.has_dom_click_listener(1));
        assert!(!vm.has_dom_click_listener(2));
        assert!(vm.dispatch_dom_click(1).unwrap());
        assert_eq!(vm.take_dom_mutations()[0].text_content, "count: 1");
        assert!(vm.dispatch_dom_click(1).unwrap());
        assert_eq!(vm.take_dom_mutations()[0].text_content, "count: 2");
        assert!(!vm.dispatch_dom_click(2).unwrap());
    }

    #[test]
    fn onclick_property_is_replaced_and_removed() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 3,
                id: "press".into(),
                text_content: "Press".into(),
            },
            DomElementSnapshot {
                node: 4,
                id: "status".into(),
                text_content: "Before".into(),
            },
        ])
        .unwrap();
        vm.eval_script("var item=document.getElementById('press');             item.onclick=function(){document.getElementById('status').textContent='one'};             item.onclick=function(){document.getElementById('status').textContent='two'};").unwrap();
        assert!(vm.dispatch_dom_click(3).unwrap());
        let updates = vm.take_dom_mutations();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].text_content, "two");
        vm.eval_script("item.onclick=null;").unwrap();
        assert!(!vm.has_dom_click_listener(3));
    }

    #[test]
    fn click_capture_target_and_bubble_run_in_dom_order() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "root".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "parent".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 3,
                id: "target".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.eval_script(
            "var log='';             var root=document.getElementById('root');             var parent=document.getElementById('parent');             var target=document.getElementById('target');             root.addEventListener('click',function(e){log=log+'RC'+e.eventPhase+';';},true);             parent.addEventListener('click',function(e){log=log+'PC'+e.eventPhase+';';},true);             target.addEventListener('click',function(e){log=log+'T'+e.eventPhase+';';});             parent.addEventListener('click',function(e){log=log+'PB'+e.eventPhase+';';});             root.addEventListener('click',function(e){log=log+'RB'+e.eventPhase+';';});"
        ).unwrap();
        assert!(vm.dispatch_dom_click_path(&[3, 2, 1]).unwrap());
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("RC1;PC1;T2;PB3;RB3;".into()))
        );
    }

    #[test]
    fn stop_propagation_in_capture_blocks_target_and_prevent_default_sets_flag() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "root".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "target".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.eval_script(
            "var log=''; var prevented=false;             var root=document.getElementById('root');             var target=document.getElementById('target');             root.addEventListener('click',function(e){               e.preventDefault(); prevented=e.defaultPrevented;               e.stopPropagation(); log=log+'capture';             },true);             target.addEventListener('click',function(){log=log+'target';});"
        ).unwrap();
        assert!(vm.dispatch_dom_click_path(&[2, 1]).unwrap());
        assert_eq!(vm.global("log"), Some(&JsValue::String("capture".into())));
        assert_eq!(vm.global("prevented"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn event_bubbles_with_original_target_and_removed_listener_stays_removed() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 10,
                id: "parent".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 11,
                id: "child".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.eval_script(
            "var parent=document.getElementById('parent');             var child=document.getElementById('child');             var seen='';             function obsolete(){seen='wrong';}             parent.addEventListener('click',obsolete);             parent.removeEventListener('click',obsolete);             child.addEventListener('click',function(e){               seen=e.target.id+':'+e.currentTarget.id+':'+e.eventPhase;             });             parent.addEventListener('click',function(e){               seen=seen+'|'+e.target.id+':'+e.currentTarget.id+':'+e.eventPhase;             });"
        ).unwrap();
        assert!(vm.dispatch_dom_click_path(&[11, 10]).unwrap());
        assert_eq!(
            vm.global("seen"),
            Some(&JsValue::String("child:child:2|child:parent:3".into()))
        );
        vm.eval_script("parent.removeEventListener('click',obsolete);")
            .unwrap();
        assert!(vm.has_dom_click_listener(10));
    }

    #[test]
    fn native_click_stop_immediate_blocks_same_target_and_ancestors() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "root".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "child".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.eval_script(
            "var trace=''; var root=document.getElementById('root');\
             var child=document.getElementById('child');\
             child.addEventListener('click',function(e){\
               trace=trace+'first;';e.stopImmediatePropagation();},true);\
             child.addEventListener('click',function(){trace=trace+'second;';});\
             root.addEventListener('click',function(){trace=trace+'parent;';});",
        )
        .unwrap();
        assert!(vm.dispatch_dom_click_path(&[2, 1]).unwrap());
        assert_eq!(vm.global("trace"), Some(&JsValue::String("first;".into())));
    }

    #[test]
    fn g10_trace_reachable_closures_and_cycles_without_collecting() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        let baseline = vm.trace_heap_reachability().unwrap();
        vm.eval_script(
            r#"
            var cycle={tag:'live'};
            cycle.self=cycle;
            function make(){
                var captured={value:42};
                return function(){return captured.value;};
            }
            var keeper=make();
            var abandoned={value:99};
            abandoned.self=abandoned;
            abandoned=null;
        "#,
        )
        .unwrap();
        let before = vm.heap_usage();
        let snapshot = vm.trace_heap_reachability().unwrap();
        assert_eq!(snapshot.object_slots, before.object_slots);
        assert_eq!(snapshot.environment_slots, before.environment_slots);
        assert_eq!(
            snapshot.reachable_objects + snapshot.unreachable_objects,
            before.object_slots
        );
        assert_eq!(
            snapshot.reachable_environments + snapshot.unreachable_environments,
            before.environment_slots
        );
        assert!(snapshot.reachable_objects > baseline.reachable_objects);
        assert!(snapshot.reachable_environments > baseline.reachable_environments);
        assert!(
            snapshot.unreachable_objects >= 1,
            "abandoned self-cycle must not be a root"
        );
        assert_eq!(vm.heap_usage(), before, "mark-only pass must not reclaim");
        vm.eval_script("var outcome=keeper();").unwrap();
        assert_eq!(vm.global("outcome"), Some(&JsValue::Number(42.0)));
    }

    #[test]
    fn g10_trace_dom_event_and_pending_timer_roots() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        let before = vm.trace_heap_reachability().unwrap();
        vm.eval_script(
            r#"
            var c=new AbortController();
            var button=document.getElementById('button');
            button.addEventListener('ping',function(){return 'ok';},{signal:c.signal});
            setTimeout(function(){return 'later';},50000);
        "#,
        )
        .unwrap();
        let pending = vm.trace_heap_reachability().unwrap();
        assert!(pending.reachable_objects > before.reachable_objects);
        assert_eq!(pending.object_slots, vm.heap_usage().object_slots);
        vm.eval_script("c.abort();").unwrap();
        let after = vm.trace_heap_reachability().unwrap();
        assert_eq!(after.object_slots, vm.heap_usage().object_slots);
    }

    #[test]
    fn g3_orphan_abort_any_graph_no_longer_roots_source_or_composite() {
        let mut vm = JsRuntime::new();
        let source = vm.new_abort_signal().unwrap();
        let composite = vm.new_abort_signal().unwrap();
        vm.abort_followers
            .entry(source)
            .or_default()
            .push(composite);
        let before = vm.trace_heap_reachability().unwrap();
        assert!(before.unreachable_objects >= 2);
        let collected = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(collected.freed_objects >= 2);
        assert!(vm.object(source).is_err());
        assert!(vm.object(composite).is_err());
        assert!(vm.abort_followers.is_empty());
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_live_composite_preserves_sources_and_abort_propagation_after_gc() {
        let mut vm = JsRuntime::new();
        let first = vm.new_abort_signal().unwrap();
        let second = vm.new_abort_signal().unwrap();
        let combined = vm.new_abort_signal().unwrap();
        let nested = vm.new_abort_signal().unwrap();
        vm.abort_followers.entry(first).or_default().push(combined);
        vm.abort_followers.entry(second).or_default().push(combined);
        vm.abort_followers.entry(combined).or_default().push(nested);
        let report = vm
            .collect_garbage_with_roots(&[JsValue::Object(nested)])
            .unwrap();
        assert!(report.live_objects >= 4);
        for id in [first, second, combined, nested] {
            assert!(
                vm.object(id).is_ok(),
                "reachable composite must preserve every upstream signal"
            );
        }
        vm.abort_signal(first, JsValue::String("stop".into()))
            .unwrap();
        for id in [combined, nested] {
            let properties = &vm.object(id).unwrap().properties;
            assert_eq!(properties.get("aborted"), Some(&JsValue::Boolean(true)));
            assert_eq!(
                properties.get("reason"),
                Some(&JsValue::String("stop".into()))
            );
        }
        assert!(
            vm.abort_followers.is_empty(),
            "abort must drop links to other sources"
        );
        assert!(
            vm.collect_garbage_with_roots(&[JsValue::Object(nested)])
                .is_ok()
        );
    }

    #[test]
    fn g3_timeout_source_reachable_only_through_live_composite_still_fires() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var fired=0;
               var composite=AbortSignal.any([AbortSignal.timeout(0)]);
               composite.addEventListener('abort',function(){
                   if(composite.reason.name==='TimeoutError')fired=fired+1;
               });"#,
        )
        .unwrap();
        let source = vm.abort_deadlines[0].signal;
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(source).is_ok());
        assert_eq!(vm.abort_deadlines.len(), 1);
        let tick = vm.run_due_timers(16);
        assert_eq!(tick.failed, 0);
        assert_eq!(tick.fired, 1);
        assert_eq!(vm.global("fired"), Some(&JsValue::Number(1.0)));
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_removed_timeout_listener_no_longer_anchors_discarded_signal() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"function install(){
                   var signal=AbortSignal.timeout(60000);
                   function unused(){}
                   signal.addEventListener('abort',unused);
                   signal.removeEventListener('abort',unused);
               }
               install();"#,
        )
        .unwrap();
        let id = vm.abort_deadlines[0].signal;
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(id).is_err());
        assert!(vm.abort_deadlines.is_empty());
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_detached_subtree_reclaims_never_wrapped_native_descendants() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(1, "div".into());
        vm.eval_script("var parent=document.createElement('section');document.getElementById('host').appendChild(parent);")
            .unwrap();
        let root = match vm.global("parent").unwrap() {
            JsValue::Object(id) => match vm.object(*id).unwrap().kind {
                ObjectKind::DomElement(node) => node,
                _ => panic!("expected element"),
            },
            _ => panic!("expected DOM object"),
        };
        let text_node = 777;
        let nested_node = 778;
        vm.sync_dom_text_node(text_node, Some(root), "orphan text data".into());
        vm.sync_dom_tag(nested_node, "strong".into());
        vm.sync_dom_existing_node(
            nested_node,
            Some(root),
            vec![("title".into(), "orphan".into())],
        );
        vm.sync_dom_children(root, vec![text_node, nested_node]);
        assert!(!vm.dom_node_objects.contains_key(&text_node));
        assert!(!vm.dom_node_objects.contains_key(&nested_node));
        vm.eval_script("parent.remove();parent=null;").unwrap();
        vm.take_dom_operations();
        assert!(!vm.dom_attached.contains(&text_node));
        vm.collect_garbage_with_roots(&[]).unwrap();
        for node in [root, text_node, nested_node] {
            assert!(!vm.dom_text.contains_key(&node), "stale text for {node}");
            assert!(
                !vm.dom_attributes.contains_key(&node),
                "stale attributes for {node}"
            );
            assert!(!vm.dom_tags.contains_key(&node), "stale tag for {node}");
            assert!(
                !vm.dom_pending_parents.contains_key(&node),
                "stale parent for {node}"
            );
            assert!(!vm.dom_attached.contains(&node));
        }
        assert!(!vm.dom_text_nodes.contains(&text_node));
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_static_query_result_retains_unwrapped_child_and_native_parent() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(1, "div".into());
        vm.eval_script("var parent=document.createElement('section');document.getElementById('host').appendChild(parent);")
            .unwrap();
        let root = match vm.global("parent").unwrap() {
            JsValue::Object(id) => match vm.object(*id).unwrap().kind {
                ObjectKind::DomElement(node) => node,
                _ => panic!("expected element"),
            },
            _ => panic!("expected DOM object"),
        };
        vm.sync_dom_tag(root, "section".into());
        vm.sync_dom_tag(778, "span".into());
        vm.sync_dom_existing_node(778, Some(root), vec![]);
        vm.sync_dom_children(root, vec![778]);
        vm.eval_script("var keptList=parent.querySelectorAll('span');parent.remove();parent=null;")
            .unwrap();
        vm.take_dom_operations();
        assert!(!vm.dom_node_objects.contains_key(&778));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.dom_tags.contains_key(&778));
        assert!(vm.dom_tags.contains_key(&root));
        vm.eval_script("var keptChild=keptList.item(0);var good=keptChild.tagName==='SPAN'&&keptChild.parentNode.tagName==='SECTION';")
            .unwrap();
        assert_eq!(vm.global("good"), Some(&JsValue::Boolean(true)));
        vm.eval_script("keptList=null;keptChild=null;").unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.dom_tags.contains_key(&778));
    }

    #[test]
    fn g3_retained_detached_subtree_preserves_unwrapped_native_children() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script("var parent=document.createElement('section');document.getElementById('host').appendChild(parent);")
            .unwrap();
        let root = match vm.global("parent").unwrap() {
            JsValue::Object(id) => match vm.object(*id).unwrap().kind {
                ObjectKind::DomElement(node) => node,
                _ => panic!("expected element"),
            },
            _ => panic!("expected DOM object"),
        };
        vm.sync_dom_text_node(777, Some(root), "retained text".into());
        vm.sync_dom_children(root, vec![777]);
        vm.eval_script("parent.remove();").unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.dom_text.get(&777).map(String::as_str),
            Some("retained text")
        );
        vm.eval_script("var stable=parent.firstChild.textContent==='retained text';")
            .unwrap();
        assert_eq!(vm.global("stable"), Some(&JsValue::Boolean(true)));
        vm.eval_script("parent=null;").unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.dom_text.contains_key(&777));
    }

    #[test]
    fn g3_detached_dom_listener_cycle_and_views_are_collectible() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(1, "div".into());
        vm.eval_script(
            r#"function build(){
            var host=document.getElementById('host');
            var child=document.createElement('button');
            host.appendChild(child);
            var data={owner:child};
            child.addEventListener('ping',function(){return data.owner;});
            child.onclick=function(){return data;};
            child.classList; child.style; child.childNodes; child.children;
            host.removeChild(child);
        }
        build();"#,
        )
        .unwrap();
        let node = *vm.dom_node_objects.keys().find(|&&node| node != 1).unwrap();
        let orphan = vm.dom_node_objects[&node];
        let handler = vm
            .dom_typed_listeners
            .get(&(node, "ping".to_owned(), false))
            .unwrap()[0]
            .clone();
        assert!(!vm.dom_attached.contains(&node));
        vm.take_dom_operations();
        let report = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(report.freed_objects > 0);
        assert!(vm.object(orphan).is_err());
        assert!(!vm.dom_node_objects.contains_key(&node));
        assert!(!vm.dom_typed_listeners.keys().any(|(id, _, _)| *id == node));
        assert!(
            !vm.dom_listener_options
                .keys()
                .any(|(id, _, _, _)| *id == node)
        );
        assert!(!vm.dom_onclick.contains_key(&node));
        assert!(!vm.dom_class_lists.contains_key(&node));
        assert!(!vm.dom_styles.contains_key(&node));
        assert!(!vm.dom_node_lists.contains_key(&node));
        assert!(!vm.dom_html_collections.contains_key(&node));
        assert!(vm.trace_heap_reachability_with_roots(&[handler]).is_err());
    }

    #[test]
    fn g3_detached_dom_reachable_node_preserves_event_and_view_identity() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(1, "div".into());
        vm.eval_script(
            r#"var kept=document.createElement('section');
            var host=document.getElementById('host');
            host.appendChild(kept);
            var styleView=kept.style;
            var classView=kept.classList;
            var nodeView=kept.childNodes;
            var child=document.createElement('span');
            kept.appendChild(child);
            var calls=0;
            kept.addEventListener('ping',function(){calls=calls+1;});
            host.removeChild(kept);"#,
        )
        .unwrap();
        let node = match vm.global("kept").unwrap() {
            JsValue::Object(id) => *id,
            _ => panic!("expected DOM node"),
        };
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(node).is_ok());
        vm.eval_script(
            r#"var intact=kept.style===styleView&&
            kept.classList===classView&&kept.childNodes===nodeView&&
            kept.firstChild===child&&child.parentNode===kept;
            kept.dispatchEvent(new Event('ping'));"#,
        )
        .unwrap();
        assert_eq!(vm.global("intact"), Some(&JsValue::Boolean(true)));
        assert_eq!(vm.global("calls"), Some(&JsValue::Number(1.0)));
        vm.eval_script("kept=null;child=null;styleView=null;classView=null;nodeView=null;")
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(node).is_err());
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_repeated_detached_dom_churn_recycles_heap_and_native_metadata() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(1, "div".into());
        let reserved_baseline = vm.heap_usage().object_slots;
        for cycle in 0..40 {
            vm.eval_script(
                r#"function churn(){
                    var parent=document.getElementById('host');
                    var element=document.createElement('b');
                    element.setAttribute('data-token','scratch');
                    parent.appendChild(element);
                    element.addEventListener('ping',function(){return element;});
                    element.classList; element.style;
                    parent.removeChild(element);
                }
                churn();"#,
            )
            .unwrap();
            vm.take_dom_operations();
            let report = vm.collect_garbage_with_roots(&[]).unwrap();
            assert!(report.freed_objects > 0);
            assert_eq!(
                vm.dom_node_objects.len(),
                1,
                "cycle {cycle}: orphan wrapper"
            );
            assert_eq!(
                vm.dom_typed_listeners.len(),
                0,
                "cycle {cycle}: dead callbacks"
            );
            assert_eq!(
                vm.dom_listener_options.len(),
                0,
                "cycle {cycle}: dead options"
            );
            assert_eq!(vm.dom_tags.len(), 1, "cycle {cycle}: old tag metadata");
            assert!(
                vm.dom_attributes.len() <= 1,
                "cycle {cycle}: stale attributes"
            );
            assert!(
                vm.dom_pending_parents.is_empty(),
                "cycle {cycle}: tree links"
            );
            assert!(vm.heap_usage().object_slots <= reserved_baseline + 100);
            assert!(vm.trace_heap_reachability().is_ok());
        }
    }

    #[test]
    fn g3_detached_dom_caller_root_keeps_wrapper_and_listener() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        let escaped = vm
            .eval_script(
                r#"function create(){
                var n=document.createElement('button');
                n.addEventListener('ping',function(){return n;});
                return n;
            }
            create();"#,
            )
            .unwrap();
        let JsValue::Object(id) = escaped.clone() else {
            panic!("expected detached node");
        };
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(std::slice::from_ref(&escaped))
            .unwrap();
        assert!(vm.object(id).is_ok());
        let node = match vm.object(id).unwrap().kind {
            ObjectKind::DomElement(node) => node,
            _ => panic!("expected detached DOM element"),
        };
        assert!(vm.dom_typed_listeners.keys().any(|(n, _, _)| *n == node));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(id).is_err());
        assert!(!vm.dom_node_objects.contains_key(&node));
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_connected_dom_still_roots_registered_listener_and_signal() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"var seen=0;
            function install(){
              var captured={n:7};
              var controller=new AbortController();
              document.getElementById('button').addEventListener('ping',
                function(){seen=seen+captured.n;},{signal:controller.signal});
            }
            install();"#,
        )
        .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("document.getElementById('button').dispatchEvent(new Event('ping'));")
            .unwrap();
        assert_eq!(vm.global("seen"), Some(&JsValue::Number(7.0)));
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_orphan_timeout_deadlines_are_weak_and_reopen_timeout_budget() {
        let mut vm = JsRuntime::new();
        vm.eval_script("for(var i=0;i<64;i=i+1){AbortSignal.timeout(60000);}")
            .unwrap();
        let orphan = vm.abort_deadlines[0].signal;
        assert_eq!(vm.abort_deadlines.len(), 64);
        let report = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(report.freed_objects > 64);
        assert!(
            vm.abort_deadlines.is_empty(),
            "orphan timeouts must be pruned"
        );
        assert!(vm.object(orphan).is_err());
        assert_eq!(vm.next_timer_wait(), None);
        vm.eval_script("var next=AbortSignal.timeout(60000);")
            .unwrap();
        assert_eq!(vm.abort_deadlines.len(), 1, "budget must be reusable");
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_observed_timeout_survives_sweep_and_fires_both_abort_handlers() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var fired=0;
               function install(){
                   var signal=AbortSignal.timeout(0);
                   signal.addEventListener('abort',function(e){
                       if(e.target.reason.name==='TimeoutError')fired=fired+1;
                   });
                   var other=AbortSignal.timeout(0);
                   other.onabort=function(){fired=fired+10;};
               }
               install();"#,
        )
        .unwrap();
        assert_eq!(vm.abort_deadlines.len(), 2);
        let handles = vm
            .abort_deadlines
            .iter()
            .map(|d| d.signal)
            .collect::<Vec<_>>();
        vm.collect_garbage_with_roots(&[]).unwrap();
        for handle in handles {
            assert!(
                vm.object(handle).is_ok(),
                "active abort observer keeps signal"
            );
        }
        assert_eq!(vm.abort_deadlines.len(), 2);
        let report = vm.run_due_timers(16);
        assert_eq!(report.failed, 0);
        assert_eq!(report.fired, 2);
        assert_eq!(vm.global("fired"), Some(&JsValue::Number(11.0)));
        assert!(vm.abort_deadlines.is_empty());
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_pending_network_signal_preserves_unobserved_timeout_until_request_ends() {
        let mut vm = JsRuntime::new();
        vm.eval_script("AbortSignal.timeout(60000);").unwrap();
        let signal = vm.abort_deadlines[0].signal;
        vm.text_request_signals.insert(123, signal);
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(signal).is_ok());
        assert_eq!(vm.abort_deadlines.len(), 1);
        vm.text_request_signals.remove(&123);
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(signal).is_err());
        assert!(vm.abort_deadlines.is_empty());
    }

    #[test]
    fn g3_orphan_abort_target_listener_cycles_are_reclaimed() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"function abandon(){
                var controller=new AbortController();
                var signal=controller.signal;
                var captured={signal:signal};
                signal.addEventListener('abort',function(){return captured.signal.aborted;});
                signal.onabort=function(){return captured;};
            }
            abandon();"#,
        )
        .unwrap();
        let signal = vm.lifecycle_listeners.keys().next().unwrap().0;
        let callback = match vm.lifecycle_listeners.values().next().unwrap()[0] {
            JsValue::Object(id) => id,
            _ => panic!("expected callback object"),
        };
        assert!(
            vm.lifecycle_property_registration
                .contains_key(&(signal, "onabort".into()))
        );
        let report = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(report.freed_objects > 0);
        assert!(
            vm.object(signal).is_err(),
            "orphan AbortSignal must be collected"
        );
        assert!(
            vm.object(callback).is_err(),
            "orphan handler must be collected"
        );
        assert!(vm.lifecycle_listeners.is_empty());
        assert!(vm.lifecycle_listener_options.is_empty());
        assert!(vm.lifecycle_property_registration.is_empty());
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_live_window_listener_option_retains_abort_signal_until_abort() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "sample".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"var delivered=0;
               function register(){
                   var controller=new AbortController();
                   window.addEventListener('gc-option',function(){
                       delivered=delivered+1;
                   },{signal:controller.signal});
               }
               register();"#,
        )
        .unwrap();
        let signal = vm
            .lifecycle_listener_options
            .values()
            .find_map(|options| options.signal)
            .expect("window listener must have AbortSignal option");
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(
            vm.object(signal).is_ok(),
            "live listener option owns signal"
        );
        vm.eval_script("window.dispatchEvent(new Event('gc-option'));")
            .unwrap();
        assert_eq!(vm.global("delivered"), Some(&JsValue::Number(1.0)));
        vm.abort_signal(signal, JsValue::String("done".into()))
            .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.object(signal).is_err(), "aborted option can be freed");
        vm.eval_script("window.dispatchEvent(new Event('gc-option'));")
            .unwrap();
        assert_eq!(vm.global("delivered"), Some(&JsValue::Number(1.0)));
    }

    #[test]
    fn g3_live_abort_target_preserves_listener_closure_and_signal_options() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var controller=new AbortController();
               var observed=0;
               function install(){
                   var captured={value:7};
                   controller.signal.addEventListener('abort',function(){
                       observed=observed+captured.value;
                   },{once:true});
               }
               install();
               var temporary={unused:true};
               temporary=null;"#,
        )
        .unwrap();
        let signal = vm.lifecycle_listeners.keys().next().unwrap().0;
        let callback = match vm.lifecycle_listeners.values().next().unwrap()[0] {
            JsValue::Object(id) => id,
            _ => panic!("expected callback object"),
        };
        let report = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(report.freed_objects > 0);
        assert!(vm.object(signal).is_ok());
        assert!(vm.object(callback).is_ok());
        vm.eval_script("controller.abort('done');").unwrap();
        assert_eq!(vm.global("observed"), Some(&JsValue::Number(7.0)));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g2b_timer_and_dom_listener_closures_survive_automatic_heap_reclamation() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.next_gc_live_trigger = 64;
        vm.eval_script(
            r#"var observed='';
            function setup(){
                var captured={value:'ok'};
                document.getElementById('button').addEventListener('click',function(){observed=observed+'click-'+captured.value+';';});
                setTimeout(function(){observed=observed+'timer-'+captured.value+';';},0);
            }
            setup();for(var i=0;i<100;i=i+1){var garbage={n:i};}garbage=null;"#
        ).unwrap();
        let report = vm
            .collect_if_needed_at_idle()
            .unwrap()
            .expect("script allocation pressure");
        assert!(report.freed_objects > 50);
        assert!(vm.dispatch_dom_click(1).unwrap());
        let timer = vm.run_due_timers(16);
        assert!(
            timer.fired >= 1,
            "pending callback must remain live after collection"
        );
        assert_eq!(
            vm.global("observed"),
            Some(&JsValue::String("click-ok;timer-ok;".into()))
        );
    }

    #[test]
    fn g2b_owner_side_tables_do_not_pin_unreachable_headers_or_query_results() {
        let mut vm = JsRuntime::new();
        let headers = vm
            .make_headers(HashMap::from([("x-test".into(), "one".into())]))
            .unwrap();
        let query = vm
            .allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        let tag = vm
            .allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        vm.dom_query_lists.insert(query, vec![1, 2]);
        vm.dom_tag_collections.insert(tag, (1, "span".into()));
        let child = vm
            .allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        let wrapper = vm
            .allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        vm.boxed_values.insert(wrapper, JsValue::Object(child));

        let rooted = vm
            .collect_garbage_with_roots(&[JsValue::Object(wrapper)])
            .unwrap();
        assert!(rooted.freed_objects >= 3);
        assert!(!vm.header_values.contains_key(&headers));
        assert!(!vm.dom_query_lists.contains_key(&query));
        assert!(!vm.dom_tag_collections.contains_key(&tag));
        assert_eq!(vm.boxed_values.get(&wrapper), Some(&JsValue::Object(child)));
        assert!(
            vm.object(child).is_ok(),
            "live wrapper must retain its boxed value"
        );

        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.boxed_values.contains_key(&wrapper));
        assert!(vm.object(wrapper).is_err());
        assert!(vm.object(child).is_err());
    }

    #[test]
    fn g3_idle_gc_triggers_early_and_reuses_free_slots_between_task_bursts() {
        let mut vm = JsRuntime::new();
        let initial_slots = vm.heap.len();
        vm.object_budget = initial_slots + 80;
        vm.next_gc_live_trigger = 100_000;
        for _ in 0..65 {
            vm.allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        }
        assert!(vm.heap.len() < vm.object_budget);
        let report = vm
            .collect_if_needed_at_idle()
            .unwrap()
            .expect("approaching budget");
        assert!(report.freed_objects >= 65);
        for _ in 0..65 {
            vm.allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        }
        assert_eq!(vm.heap.len(), initial_slots + 65);
        assert!(vm.collect_if_needed_at_idle().unwrap().is_some());
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_idle_gc_reclaims_when_object_budget_is_full() {
        let mut vm = JsRuntime::new();
        vm.object_budget = vm.heap.len() + 12;
        vm.next_gc_live_trigger = 100_000;
        for _ in 0..12 {
            vm.allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new(),
            )
            .unwrap();
        }
        let report = vm.collect_if_needed_at_idle().unwrap().unwrap();
        assert!(report.freed_objects >= 12);
        assert!(
            vm.allocate_object(
                ObjectKind::Ordinary,
                Some(vm.object_prototype),
                HashMap::new()
            )
            .is_ok()
        );
    }

    #[test]
    fn g3_idle_gc_reclaims_when_environment_budget_is_full() {
        let mut vm = JsRuntime::new();
        vm.environment_budget = vm.environments.len() + 12;
        vm.next_gc_live_trigger = 100_000;
        for _ in 0..12 {
            vm.allocate_environment(Some(vm.global_env), EnvironmentKind::Block)
                .unwrap();
        }
        let report = vm.collect_if_needed_at_idle().unwrap().unwrap();
        assert_eq!(report.freed_environments, 12);
        assert!(vm.environment_is_live(vm.global_env));
        assert!(
            vm.allocate_environment(Some(vm.global_env), EnvironmentKind::Block)
                .is_ok()
        );
    }

    #[test]
    fn g3_live_detached_tree_traces_wrappers_across_unwrapped_native_nodes() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "root".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 3,
                id: "leaf".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.sync_dom_tag(2, "div".into());
        vm.sync_dom_children(1, vec![2]);
        vm.sync_dom_existing_node(3, Some(2), vec![("id".into(), "leaf".into())]);
        vm.sync_dom_tag(3, "button".into());
        vm.sync_dom_children(2, vec![3]);
        vm.eval_script("var root=document.getElementById('root');var leaf=document.getElementById('leaf');var hits=0;leaf.addEventListener('click',function(){hits=hits+1;});leaf=null;").unwrap();
        assert!(!vm.dom_node_objects.contains_key(&2));
        vm.detach_dom_subtree(1).unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.dom_node_objects.contains_key(&3));
        vm.eval_script("var kept=root.firstChild.firstChild;kept.click();root=null;")
            .unwrap();
        assert_eq!(vm.global("hits"), Some(&JsValue::Number(1.0)));
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("kept.parentNode.parentNode.firstChild.firstChild.click();")
            .unwrap();
        assert_eq!(vm.global("hits"), Some(&JsValue::Number(2.0)));
    }

    #[test]
    fn g3_native_binding_preserves_detachment_and_canonical_subtree_edges() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            "var parent=document.createElement('div');var child=document.createTextNode('kept');\
             parent.appendChild(child);document.getElementById('host').appendChild(parent);\
             document.getElementById('host').removeChild(parent);",
        )
        .unwrap();
        let parent = vm.global("parent").unwrap().clone();
        let child = vm.global("child").unwrap().clone();
        let operations = vm.take_dom_operations();
        let virtual_parent = operations
            .iter()
            .find_map(|op| match op {
                DomOperation::CreateElement { node, .. } => Some(*node),
                _ => None,
            })
            .unwrap();
        let virtual_child = operations
            .iter()
            .find_map(|op| match op {
                DomOperation::CreateText { node, .. } => Some(*node),
                _ => None,
            })
            .unwrap();
        vm.bind_dom_node(virtual_parent, 10);
        vm.bind_dom_node(virtual_child, 11);
        for node in [virtual_parent, virtual_child, 10, 11] {
            assert!(!vm.dom_attached.contains(&node));
        }
        assert_eq!(vm.dom_children.get(&10), Some(&vec![11]));
        assert_eq!(vm.dom_pending_parents.get(&11), Some(&10));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(vm.get_property(&parent, "firstChild").unwrap(), child);
        assert_eq!(vm.get_property(&child, "parentNode").unwrap(), parent);
        vm.eval_script(
            "parent.removeChild(child);parent.appendChild(child);parent=null;child=null;",
        )
        .unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.dom_node_objects.contains_key(&10));
        assert!(!vm.dom_node_objects.contains_key(&11));
        assert!(vm.dom_node_aliases.is_empty());
    }

    #[test]
    fn g3_bound_attached_node_can_detach_without_a_virtual_alias_root() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script("var node=document.createElement('div');document.getElementById('host').appendChild(node);")
            .unwrap();
        let virtual_node = vm
            .take_dom_operations()
            .into_iter()
            .find_map(|op| match op {
                DomOperation::CreateElement { node, .. } => Some(node),
                _ => None,
            })
            .unwrap();
        vm.bind_dom_node(virtual_node, 10);
        assert!(!vm.dom_attached.contains(&virtual_node));
        assert!(vm.dom_attached.contains(&10));
        vm.eval_script("node=null;").unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(
            vm.dom_node_objects.contains_key(&10),
            "connected wrapper is a host root"
        );
        vm.eval_script(
            "var host=document.getElementById('host');host.removeChild(host.firstChild);",
        )
        .unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.dom_node_objects.contains_key(&10));
        assert!(!vm.dom_node_objects.contains_key(&virtual_node));
    }

    #[test]
    fn g3_virtual_dom_budget_recovers_after_collection_without_id_reuse() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "for(var i=0;i<128;i=i+1){document.createElement('div');document.createTextNode('x');}",
        )
        .unwrap();
        vm.take_dom_operations();
        assert!(vm.eval_script("document.createElement('div');").is_err());
        assert!(vm.eval_script("document.createTextNode('x');").is_err());
        let previous_identity = usize::MAX - (vm.next_virtual_dom_node - 1);
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("document.createElement('div');document.createTextNode('x');")
            .unwrap();
        let operations = vm.take_dom_operations();
        for op in operations {
            let node = match op {
                DomOperation::CreateElement { node, .. }
                | DomOperation::CreateText { node, .. } => node,
                _ => panic!("unexpected operation"),
            };
            assert!(
                node < previous_identity,
                "synthetic IDs must never be reused"
            );
        }
        vm.next_virtual_dom_node = usize::MAX / 2;
        assert!(vm.eval_script("document.createElement('div');").is_err());
    }

    #[test]
    fn g3_pause_histogram_covers_bucket_edges_percentiles_and_overflow() {
        let mut histogram = JsGcPauseHistogram::default();
        assert_eq!(histogram.percentile_upper_bound(50), None);
        for nanos in [0, 1, 2, 3, 4, 5, 8, 9] {
            histogram.record(Duration::from_nanos(nanos));
        }
        assert_eq!(histogram.samples, 8);
        assert_eq!(histogram.percentile_upper_bound(0), None);
        assert_eq!(histogram.percentile_upper_bound(101), None);
        for (percentile, upper_nanos) in [(1, 1), (25, 1), (50, 4), (95, 16), (100, 16)] {
            assert_eq!(
                histogram.percentile_upper_bound(percentile),
                Some(Duration::from_nanos(upper_nanos))
            );
        }
        histogram.record(Duration::MAX);
        assert_eq!(histogram.percentile_upper_bound(100), Some(Duration::MAX));
    }

    #[test]
    fn g2b_idle_pressure_auto_gc_reuses_arena_and_preserves_reachable_state() {
        let mut vm = JsRuntime::new();
        vm.next_gc_live_trigger = 64;
        vm.eval_script(
            "var keep={answer:42};for(var i=0;i<150;i=i+1){var garbage={index:i};}garbage=null;",
        )
        .unwrap();
        let report = vm
            .collect_if_needed_at_idle()
            .unwrap()
            .expect("pressure must trigger automatic sweep");
        assert!(report.freed_objects > 100);
        assert_eq!(vm.automatic_gc_runs(), 1);
        assert_eq!(vm.automatic_gc_failures(), 0);
        assert_eq!(vm.last_automatic_gc_report(), Some(report));
        let elapsed = vm.last_automatic_gc_pause().expect("GC pause recorded");
        assert_eq!(vm.max_automatic_gc_pause(), elapsed);
        let diagnostics = vm.gc_telemetry();
        let phases = diagnostics
            .max_pause_phases
            .expect("phase breakdown recorded");
        assert!(phases.mark + phases.metadata + phases.sweep <= elapsed);
        assert_eq!(
            diagnostics.pauses_over_16ms,
            usize::from(elapsed >= Duration::from_millis(16))
        );
        assert_eq!(
            diagnostics.pauses_over_50ms,
            usize::from(elapsed >= Duration::from_millis(50))
        );
        let histogram = vm.gc_telemetry().pause_histogram;
        assert_eq!(histogram.samples, 1);
        assert!(histogram.percentile_upper_bound(100).unwrap() >= elapsed);
        assert!(vm.collect_if_needed_at_idle().unwrap().is_none());
        assert_eq!(vm.gc_telemetry().pause_histogram, histogram);
        assert_eq!(
            vm.get_property(&vm.global("keep").unwrap().clone(), "answer")
                .unwrap(),
            JsValue::Number(42.0)
        );
        let first_capacity = vm.heap_usage().object_slots;
        vm.eval_script("for(var j=0;j<150;j=j+1){var scratch={index:j};}scratch=null;")
            .unwrap();
        assert!(
            vm.heap_usage().object_slots <= first_capacity + 2,
            "free slots should absorb fresh allocations"
        );
        let _ = vm.collect_if_needed_at_idle().unwrap();
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g2b_auto_checkpoint_must_not_sweep_with_active_interpreter_frame() {
        let mut vm = JsRuntime::new();
        vm.next_gc_live_trigger = 1;
        let before = vm.heap_usage();
        {
            let _frame = ActiveExecutionGuard::enter(Arc::clone(&vm.active_execution_depth));
            assert!(vm.collect_if_needed_at_idle().is_err());
        }
        assert_eq!(vm.heap_usage(), before);
        assert_eq!(vm.automatic_gc_runs(), 0);
        assert_eq!(vm.automatic_gc_failures(), 1);
        assert_eq!(vm.last_automatic_gc_report(), None);
        assert_eq!(vm.last_automatic_gc_pause(), None);
        assert_eq!(vm.gc_telemetry().pause_histogram.samples, 0);
        assert!(vm.collect_if_needed_at_idle().unwrap().is_some());
        assert_eq!(vm.automatic_gc_failures(), 1);
        assert_eq!(vm.gc_telemetry().pause_histogram.samples, 1);
    }

    #[test]
    fn g2a_sweeps_cyclic_objects_and_reuses_slots_without_stale_identity_aliases() {
        let mut vm = JsRuntime::new();
        let old = vm
            .eval_script("var abandoned={payload:42}; abandoned.self=abandoned; abandoned;")
            .unwrap();
        let JsValue::Object(old_id) = old.clone() else {
            panic!("expected an object");
        };
        vm.eval_script("abandoned=null;").unwrap();
        let before = vm.trace_heap_reachability().unwrap();
        assert!(before.unreachable_objects > 0);
        let report = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(report.freed_objects > 0);
        assert_eq!(vm.heap_usage().object_slots, report.reserved_object_slots);
        assert!(vm.object(old_id).is_err(), "swept handle must be invalid");
        let replacement = vm.eval_script("({fresh:7});").unwrap();
        let JsValue::Object(new_id) = replacement else {
            panic!("expected replacement object");
        };
        assert_eq!(
            old_id.slot(),
            new_id.slot(),
            "free-list must recycle memory"
        );
        assert_ne!(
            old_id, new_id,
            "generation must distinguish old and new objects"
        );
        assert!(
            vm.get_property(&old, "payload").is_err(),
            "stale object access must fail"
        );
        assert_eq!(
            vm.get_property(&JsValue::Object(new_id), "fresh").unwrap(),
            JsValue::Number(7.0)
        );
        assert!(vm.trace_heap_reachability_with_roots(&[old]).is_err());
    }

    #[test]
    fn g2a_sweeps_environment_cycles_without_recycling_stale_lexical_handles() {
        let mut vm = JsRuntime::new();
        let previous = vm
            .allocate_environment(Some(vm.global_env), EnvironmentKind::Block)
            .unwrap();
        assert!(vm.environment_is_live(previous));
        let report = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(report.freed_environments > 0);
        assert!(!vm.environment_is_live(previous));
        let recycled = vm
            .allocate_environment(Some(vm.global_env), EnvironmentKind::Block)
            .unwrap();
        assert_eq!(recycled.slot(), previous.slot());
        assert_ne!(recycled, previous);
        assert!(vm.environment_is_live(recycled));
        assert!(vm.parent_environment(previous).is_err());
    }

    #[test]
    fn g2a_host_root_preserves_escaped_closure_and_captured_environment() {
        let mut vm = JsRuntime::new();
        let escaped = vm.eval_script(
            "function make(){var payload={value:42}; return function(){return payload.value;};} var held=make(); held;"
        ).unwrap();
        vm.eval_script("held=null;").unwrap();
        let before = vm
            .trace_heap_reachability_with_roots(std::slice::from_ref(&escaped))
            .unwrap();
        let report = vm
            .collect_garbage_with_roots(std::slice::from_ref(&escaped))
            .unwrap();
        assert_eq!(report.live_objects, before.reachable_objects);
        assert_eq!(report.live_environments, before.reachable_environments);
        vm.install_global_binding("hostCallback", escaped, true, VariableKind::Var);
        vm.eval_script("var result=hostCallback();").unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Number(42.0)));
    }

    #[test]
    fn g2a_bounded_explicit_collection_reuses_object_and_environment_arenas() {
        let mut vm = JsRuntime::new();
        vm.eval_script("function churn(){ var a={x:1}; var b={target:a}; b.self=b; return 1; }")
            .unwrap();
        let baseline = vm.heap_usage();
        for _ in 0..80 {
            vm.eval_script("churn();").unwrap();
            let report = vm.collect_garbage_with_roots(&[]).unwrap();
            assert!(report.freed_objects > 0);
            assert!(report.freed_environments > 0);
        }
        assert!(vm.heap_usage().object_slots <= baseline.object_slots + 5);
        assert!(vm.heap_usage().environment_slots <= baseline.environment_slots + 2);
        assert_eq!(vm.eval_script("churn();").unwrap(), JsValue::Number(1.0));
    }

    #[test]
    fn g2a_failing_root_validation_leaves_arenas_unchanged() {
        let mut vm = JsRuntime::new();
        vm.eval_script("var garbage={x:1};garbage=null;").unwrap();
        let before = vm.heap_usage();
        let bad = JsValue::Object(ObjectId(vm.heap.len()));
        assert!(vm.collect_garbage_with_roots(&[bad]).is_err());
        assert_eq!(vm.heap_usage(), before);
        assert!(vm.free_objects.is_empty());
        let _barrier = ActiveExecutionGuard::enter(Arc::clone(&vm.active_execution_depth));
        assert!(vm.collect_garbage_with_roots(&[]).is_err());
        assert_eq!(vm.heap_usage(), before);
    }

    #[test]
    fn g11_native_call_frame_barrier_is_nested_and_unwinds_on_error() {
        let mut vm = JsRuntime::new();
        let barrier = Arc::clone(&vm.active_execution_depth);
        assert_eq!(barrier.load(Ordering::Relaxed), 0);
        {
            let _outer = ActiveExecutionGuard::enter(Arc::clone(&barrier));
            assert_eq!(barrier.load(Ordering::Relaxed), 1);
            assert!(vm.trace_heap_reachability().is_err());
            {
                let _inner = ActiveExecutionGuard::enter(Arc::clone(&barrier));
                assert_eq!(barrier.load(Ordering::Relaxed), 2);
                assert!(vm.trace_heap_reachability_with_roots(&[]).is_err());
            }
            assert_eq!(barrier.load(Ordering::Relaxed), 1);
        }
        assert_eq!(barrier.load(Ordering::Relaxed), 0);
        assert!(vm.trace_heap_reachability().is_ok());

        vm.eval_script("function invoke(){return {x:1};} var kept=invoke();")
            .unwrap();
        assert_eq!(barrier.load(Ordering::Relaxed), 0);
        assert!(
            vm.eval_script("function bad(){ throw 'failure'; } bad();")
                .is_err()
        );
        assert_eq!(
            barrier.load(Ordering::Relaxed),
            0,
            "nested throw must unwind native roots"
        );
        assert!(vm.eval_script("missingIdentifier;").is_err());
        assert_eq!(
            barrier.load(Ordering::Relaxed),
            0,
            "early interpreter error must unwind barrier"
        );
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g11_host_owned_temporary_closure_is_an_explicit_trace_root() {
        let mut vm = JsRuntime::new();
        let escaped = vm.eval_script(
            "function maker(){var state={v:42}; return function(){return state.v;};} var retained=maker(); retained;"
        ).unwrap();
        assert!(matches!(escaped, JsValue::Object(_)));
        vm.eval_script("retained=null;").unwrap();
        let orphan = vm.trace_heap_reachability().unwrap();
        let rooted = vm
            .trace_heap_reachability_with_roots(std::slice::from_ref(&escaped))
            .unwrap();
        assert!(rooted.reachable_objects > orphan.reachable_objects);
        assert!(rooted.reachable_environments > orphan.reachable_environments);
        assert_eq!(rooted.object_slots, orphan.object_slots);
        assert_eq!(rooted.environment_slots, orphan.environment_slots);
        assert_eq!(vm.trace_heap_reachability().unwrap(), orphan);
        assert!(
            vm.trace_heap_reachability_with_roots(&[JsValue::Object(ObjectId(vm.heap.len()))])
                .is_err(),
            "invalid host root must not silently pass"
        );
    }

    #[test]
    fn g11_programmatic_dispatch_barrier_rejects_nested_checkpoint() {
        let mut vm = JsRuntime::new();
        vm.dom_programmatic_click_depth = 1;
        assert!(vm.trace_heap_reachability().is_err());
        vm.dom_programmatic_click_depth = 0;
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g2c_pending_network_callback_is_rooted_until_completion() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var result=0;function make(){var saved={answer:42};return function(){result=saved.answer;};}var task=make();",
        ).unwrap();
        let task = vm.global("task").cloned().unwrap();
        vm.text_callbacks.insert(77, task.clone());
        vm.eval_script("task=null;").unwrap();
        let before = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(before.live_objects > 0);
        let JsValue::Object(id) = task else {
            panic!("expected callable handle");
        };
        assert!(
            vm.object(id).is_ok(),
            "pending fetch callback must remain reachable"
        );
        // Removing the pending host callback makes its captured graph reclaimable.
        vm.text_callbacks.remove(&77);
        let after = vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(after.freed_environments > 0);
        assert!(vm.object(id).is_err());
    }

    #[test]
    fn g10_no_heap_trace_during_active_event_dispatch() {
        let mut vm = JsRuntime::new();
        vm.dom_dispatch_depth = 1;
        assert!(vm.trace_heap_reachability().is_err());
        vm.dom_dispatch_depth = 0;
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g10_trace_queued_microtasks_and_pending_text_callbacks() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "function make(){var captured={answer:42};return function(){return captured.answer;};}var callback=make();",
        )
        .unwrap();
        let callback = vm.global("callback").cloned().unwrap();
        vm.eval_script("callback=null;").unwrap();
        let unrooted = vm.trace_heap_reachability().unwrap();

        vm.microtasks.push_back(callback.clone());
        let queued = vm.trace_heap_reachability().unwrap();
        assert!(queued.reachable_objects > unrooted.reachable_objects);
        assert!(queued.reachable_environments > unrooted.reachable_environments);

        vm.microtasks.clear();
        vm.text_callbacks.insert(7, callback);
        let pending_request = vm.trace_heap_reachability().unwrap();
        assert_eq!(pending_request.reachable_objects, queued.reachable_objects);
        assert_eq!(
            pending_request.reachable_environments,
            queued.reachable_environments
        );

        vm.text_callbacks.clear();
        assert_eq!(vm.trace_heap_reachability().unwrap(), unrooted);

        vm.text_callbacks
            .insert(8, JsValue::Object(ObjectId(vm.heap.len())));
        assert!(
            vm.trace_heap_reachability().is_err(),
            "a dangling host callback handle must fail the trace"
        );
    }

    #[test]
    fn r12_scroll_bounds_reconcile_pending_requests_and_resize() {
        let mut vm = JsRuntime::new();
        assert!(vm.set_dom_scroll_top(123, 999));
        assert_eq!(vm.dom_scroll_offsets().get(&123), Some(&999));
        vm.sync_dom_scroll_limits([(123, 40)]);
        assert_eq!(vm.dom_scroll_offsets().get(&123), Some(&40));
        assert!(!vm.set_dom_scroll_top(123, 999));
        vm.sync_dom_scroll_limits([(123, 8)]);
        assert_eq!(vm.dom_scroll_offsets().get(&123), Some(&8));
        vm.sync_dom_scroll_limits(std::iter::empty());
        assert!(!vm.dom_scroll_offsets().contains_key(&123));
        assert!(!vm.set_dom_scroll_top(123, 99));
    }

    #[test]
    fn m435_gc_baseline_exposes_repeated_allocation_growth_without_claiming_collection() {
        let mut vm = JsRuntime::new();
        let initial = vm.heap_usage();
        vm.eval_script(
            r#"
            for(var i=0;i<80;i=i+1){
                var temporary={index:i, child:{v:i}};
                (function(){var scoped={payload:i};})();
            }
        "#,
        )
        .unwrap();
        let after = vm.heap_usage();
        assert!(after.object_slots >= initial.object_slots + 160);
        assert!(after.environment_slots > initial.environment_slots);
        assert_eq!(after.object_budget, initial.object_budget);
        assert_eq!(after.environment_budget, initial.environment_budget);
    }

    #[test]
    fn m435_stop_before_dispatch_suppresses_target_and_resets_after() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "parent".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "child".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var parent=document.getElementById('parent');
            var child=document.getElementById('child');
            var hits='';
            parent.addEventListener('go',function(){hits=hits+'P';},true);
            child.addEventListener('go',function(){hits=hits+'T';});
            var e=new Event('go',{bubbles:true});
            e.stopPropagation();
            child.dispatchEvent(e);
            var before=hits===''&&!e.cancelBubble;
            child.dispatchEvent(e);
            var result=before&&hits==='PT'&&!e.cancelBubble;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m435_pre_dispatch_cancel_bubble_stops_global_custom_event() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            window.addEventListener('hello',function(){trace=trace+'W';},true);
            document.addEventListener('hello',function(){trace=trace+'D';});
            var e=document.createEvent('Event');
            e.initEvent('hello',true,true);
            e.cancelBubble=true;
            document.dispatchEvent(e);
            var initial=trace===''&&!e.cancelBubble;
            document.dispatchEvent(e);
            var result=initial&&trace==='WD';
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m434_function_prototype_call_binds_this_and_forwards_arguments() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            function sum(a,b){return this.base+a+b;}
            var obj={base:20};
            var x=sum.call(obj,3,4);
            function globalThis(){return this===window;}
            var global=globalThis.call(null)&&globalThis.call(undefined);
            var invalid=false;
            try {sum.call.call({});} catch(e){invalid=true;}
            var result=x===27&&global&&invalid;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn real_site_global_this_is_live_window_alias_and_can_be_shadowed() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var initial=globalThis===window&&globalThis===self&&
                window.globalThis===globalThis&&globalThis.document===document;
            globalThis.siteFeature=42;
            var propertyRead=siteFeature===42&&window.siteFeature===42;
            function localShadow(globalThis){return globalThis===7;}
            var result=initial&&propertyRead&&localShadow(7);
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn real_site_console_records_bounded_logs_without_printing_web_content() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var invalid=false;
            try { new console.log('unexpected'); } catch(e) { invalid=true; }
            var result=invalid&&console===window.console&&
                typeof console.info==='function'&&
                console.log('ready',4,null)===undefined;
            console.error('failure');
            console.warn('careful');
            console.debug('trace');
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
        assert_eq!(
            vm.take_console_records(),
            vec![
                ("log".into(), "ready 4 null".into()),
                ("error".into(), "failure".into()),
                ("warn".into(), "careful".into()),
                ("debug".into(), "trace".into()),
            ]
        );
        assert!(vm.take_console_records().is_empty());
        vm.eval_script("for(var i=0;i<70;i++)console.info(i);")
            .unwrap();
        let output = vm.take_console_records();
        assert_eq!(output.len(), 64);
        assert_eq!(output.first().unwrap(), &("info".into(), "6".into()));
        assert_eq!(output.last().unwrap(), &("info".into(), "69".into()));
    }

    #[test]
    fn canvas_2d_owns_premultiplied_pixels_and_reuses_context() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 2,
            id: "painting".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(2, "canvas".into());
        vm.sync_dom_attributes(
            2,
            vec![("width".into(), "4".into()), ("height".into(), "2".into())],
        );
        vm.eval_script(
            r#"
            var el=document.getElementById('painting');
            var ctx=el.getContext('2d');
            var same=ctx===el.getContext('2d')&&el.getContext('webgl')===null;
            ctx.fillStyle='#ff0000';
            ctx.fillRect(0,0,4,2);
            ctx.clearRect(1,0,1,1);
            var invalid=false;
            try {ctx.fillRect.call({},0,0,1,1);}catch(e){invalid=true;}
            var success=same&&invalid&&ctx.canvas===el;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("success"), Some(&JsValue::Boolean(true)));
        let frame = vm.canvas_frames().pop().unwrap();
        assert_eq!((frame.width, frame.height), (4, 2));
        assert_eq!(&frame.pixels[0..4], &[0, 0, 255, 255]);
        assert_eq!(&frame.pixels[4..8], &[0, 0, 0, 0]);
        assert_eq!(&frame.pixels[8..12], &[0, 0, 255, 255]);
        assert!(vm.take_canvas_dirty());
        assert!(!vm.take_canvas_dirty());
    }

    #[test]
    fn canvas_width_resets_backing_store_and_invalid_size_is_rejected() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 9,
            id: "canvas".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.sync_dom_tag(9, "canvas".into());
        vm.eval_script(
            r#"
            var el=document.getElementById('canvas');
            var defaults=el.width===300&&el.height===150;
            el.width=4; el.height=2;
            var ctx=el.getContext('2d');
            ctx.fillStyle='blue';ctx.fillRect(0,0,4,2);
            el.width=4;
            var preserved=ctx===el.getContext('2d')&&el.width===4&&el.height===2;
            var ok=defaults&&preserved&&el.width===4;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("ok"), Some(&JsValue::Boolean(true)));
        assert!(vm.eval_script("el.width=99999;").is_err());
        assert_eq!(vm.eval_script("el.width;").unwrap(), JsValue::Number(4.0));
        let frame = vm.canvas_frames().pop().unwrap();
        assert_eq!((frame.width, frame.height), (4, 2));
        assert!(frame.pixels.iter().all(|pixel| *pixel == 0));
    }

    #[test]
    fn youtube_element_and_custom_event_expose_real_dom_prototypes() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "target".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var element=document.getElementById('target');
            var custom=new CustomEvent('ping',{detail:{answer:42},bubbles:true,cancelable:true,composed:true});
            var ordinary=new Event('ping');
            var received=false;
            element.addEventListener('ping',function(event){
                received=event===custom&&event.detail.answer===42&&event.bubbles&&event.composed;
                event.preventDefault();
            });
            var before=element instanceof Element&&element instanceof EventTarget&&
                element.constructor===Element&&CustomEvent.prototype.constructor===CustomEvent;
            var mk1=custom instanceof CustomEvent;
            var mk2=custom instanceof Event;
            var mk3=ordinary instanceof Event;
            var mk4=!(ordinary instanceof CustomEvent);
            var mk5=custom.detail.answer===42;
            var marker=mk1&&mk2&&mk3&&mk4&&mk5;
            var emptyDetail=(new CustomEvent('empty')).detail===null;
            var canceled=element.dispatchEvent(custom)===false&&custom.defaultPrevented;
            var illegal=false,requiresNew=false;
            try {new Element();}catch(e){illegal=true;}
            try {CustomEvent('ping');}catch(e){requiresNew=true;}
            var result=before&&marker&&canceled&&received&&illegal&&requiresNew;
        "#,
        )
        .unwrap();
        for name in [
            "before",
            "mk1",
            "mk2",
            "mk3",
            "mk4",
            "mk5",
            "marker",
            "canceled",
            "received",
            "illegal",
            "requiresNew",
        ] {
            assert_eq!(vm.global(name), Some(&JsValue::Boolean(true)), "{name}");
        }
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m434_legacy_event_src_element_and_reset_stop_flags() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "target".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var target=document.getElementById('target');
            var event=document.createEvent('Event');
            event.stopPropagation();
            event.initEvent('pulse',true,true);
            var initialized=!event.cancelBubble;
            target.addEventListener('pulse',function(e) {
                e.cancelBubble=true;
                e.srcElement=window;
            });
            target.dispatchEvent(event);
            var reset=!event.cancelBubble&&event.target===target&&event.srcElement===target;
            target.dispatchEvent(event);
            var result=initialized&&reset&&!event.cancelBubble;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433b_object_handle_event_uses_object_receiver_and_late_binding() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var t=new EventTarget();
            var obj={count:0,handleEvent:function(e){
                if(this===obj&&e.currentTarget===t)this.count=this.count+1;
            }};
            t.addEventListener('ping',obj);
            t.dispatchEvent(new Event('ping'));
            obj.handleEvent=function(){this.count=this.count+10;};
            t.dispatchEvent(new Event('ping'));
            t.removeEventListener('ping',obj);
            t.dispatchEvent(new Event('ping'));
            var result=obj.count===11;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433b_object_listeners_preserve_once_signal_and_duplicate_identity() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var t=new EventTarget();
            var c=new AbortController();
            var a={count:0,handleEvent:function(){this.count=this.count+1;}};
            var b={count:0,handleEvent:function(){this.count=this.count+1;}};
            t.addEventListener('ping',a,{once:true});
            t.addEventListener('ping',a);
            t.addEventListener('ping',b,{signal:c.signal});
            t.dispatchEvent(new Event('ping'));
            c.abort();
            t.dispatchEvent(new Event('ping'));
            var result=a.count===1&&b.count===1;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433b_element_and_global_object_listener_receivers() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            var node=document.getElementById('button');
            var e={handleEvent:function(ev){
                if(this===e&&ev.currentTarget===node)trace=trace+'E';
            }};
            var d={handleEvent:function(ev){
                if(this===d&&ev.currentTarget===document)trace=trace+'D';
            }};
            node.addEventListener('ping',e);
            document.addEventListener('pong',d);
            node.dispatchEvent(new Event('ping'));
            document.dispatchEvent(new Event('pong'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("ED".into())));
    }

    #[test]
    fn m433b_null_listeners_are_noops_on_element_and_custom_target() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var node=document.getElementById('button');
            var target=new EventTarget();
            node.addEventListener('ping',null);
            node.addEventListener('ping');
            node.removeEventListener('ping',null);
            target.addEventListener('pong',null);
            target.addEventListener('pong');
            target.removeEventListener('pong',null);
            var result=node.dispatchEvent(new Event('ping'))&&
                target.dispatchEvent(new Event('pong'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433b_bad_object_handler_error_does_not_skip_following_listener() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var t=new EventTarget();
            var trace='';
            var bad={handleEvent:1};
            t.addEventListener('ping',bad);
            t.addEventListener('ping',function(){trace=trace+'GOOD';});
            t.dispatchEvent(new Event('ping'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("GOOD".into())));
        assert_eq!(vm.take_event_listener_errors().len(), 1);
    }

    #[test]
    fn m433_event_target_constructor_and_common_inheritance() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var target=new EventTarget();
            var signal=new AbortController().signal;
            var button=document.getElementById('button');
            var newRequired=false;
            try { EventTarget(); } catch(e){ newRequired=true; }
            var result=typeof EventTarget==='function'&&
                target instanceof EventTarget&&
                target.constructor===EventTarget&&
                target.addEventListener===EventTarget.prototype.addEventListener&&
                signal instanceof EventTarget&&
                document instanceof EventTarget&&
                window instanceof EventTarget&&
                button instanceof EventTarget&&newRequired;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433_standalone_target_orders_capture_before_bubble_and_has_one_point_path() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var t=new EventTarget();
            var trace='';
            var e=new Event('ping',{bubbles:true,cancelable:true});
            var first=t.addEventListener('ping',function(e){
                var path=e.composedPath();
                if(e.target===t&&e.currentTarget===t&&
                   e.eventPhase===2&&path.length===1&&path[0]===t)trace=trace+'C';
            },true);
            t.addEventListener('ping',function(e){
                trace=trace+'B';
            });
            var result1=t.dispatchEvent(e);
            var result=trace==='CB'&&result1&&e.composedPath().length===0&&
                e.currentTarget===null&&e.eventPhase===0;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433_custom_event_target_listener_options_abort_signal_and_cancelation() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var t=new EventTarget();
            var c=new AbortController();
            var trace='';
            t.addEventListener('ping',function(e){
                e.preventDefault();
                trace=trace+(e.defaultPrevented?'BAD':'P');
            },{passive:true});
            t.addEventListener('ping',function(){trace=trace+'O';},{once:true});
            t.addEventListener('ping',function(){trace=trace+'S';},{signal:c.signal});
            t.addEventListener('ping',function(e){e.preventDefault();},{signal:c.signal});
            var before=t.dispatchEvent(new Event('ping',{cancelable:true}));
            c.abort('cancel');
            var after=t.dispatchEvent(new Event('ping',{cancelable:true}));
            var result=trace==='POSP'&&!before&&after;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m433_standalone_event_target_remove_readd_callback_and_exception_isolation() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var target=new EventTarget();
            var trace='';
            var changed=false;
            function late(){trace=trace+'L';}
            target.addEventListener('ping',function(){
                trace=trace+'A';
                if(!changed){
                    changed=true;
                    target.removeEventListener('ping',late);
                    target.addEventListener('ping',late);
                    throw new Error('isolated');
                }
            });
            target.addEventListener('ping',late);
            target.dispatchEvent(new Event('ping'));
            target.dispatchEvent(new Event('ping'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAL".into())));
        assert_eq!(vm.take_event_listener_errors().len(), 1);
    }

    #[test]
    fn m433_standalone_event_target_preserves_receiver_and_cancelation_return_value() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var target=new EventTarget();
            var seen='';
            target.addEventListener('cancel',function(e){
                if(this===target)seen=seen+'T';
                e.preventDefault();
                seen=seen+(e.defaultPrevented?'Y':'BAD');
            });
            var event=new Event('cancel',{cancelable:true});
            var accepted=target.dispatchEvent(event);
            var result=seen==='TY'&&!accepted&&event.defaultPrevented;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432b_event_constructor_composed_and_readonly_fields() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var e=new Event('ping',{bubbles:true,cancelable:true,composed:true});
            var initial=e.type==='ping'&&e.bubbles&&e.cancelable&&e.composed&&
                e.isTrusted===false&&e.defaultPrevented===false;
            e.type='forged';
            e.target=window;
            e.currentTarget=window;
            e.eventPhase=9;
            e.bubbles=false;
            e.cancelable=false;
            e.composed=false;
            e.isTrusted=true;
            e.defaultPrevented=true;
            var protectedFields=initial&&e.type==='ping'&&e.target===null&&
                e.currentTarget===null&&e.eventPhase===0&&e.bubbles&&
                e.cancelable&&e.composed&&!e.isTrusted&&!e.defaultPrevented;
            var defaultEvent=new Event('plain');
            var defaultFlags=!defaultEvent.bubbles&&!defaultEvent.cancelable
                &&!defaultEvent.composed&&!defaultEvent.isTrusted;
            var result=protectedFields&&defaultFlags;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432b_element_click_is_untrusted_native_host_click_is_trusted() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            document.getElementById('button').addEventListener('click',function(e){
                trace=trace+(e.isTrusted?'T':'U')+(e.composed?'C':'BAD');
                e.isTrusted=false;
            });
            document.getElementById('button').click();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("UC".into())));
        assert!(vm.dispatch_dom_click_path(&[1]).unwrap());
        assert_eq!(vm.global("trace"), Some(&JsValue::String("UCTC".into())));
    }

    #[test]
    fn m432b_host_lifecycle_and_abort_events_are_trusted() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            document.addEventListener('readystatechange',function(e){
                if(e.isTrusted===true&&e.composed===false)trace=trace+'D';
                e.isTrusted=false;
                if(e.isTrusted===true)trace=trace+'P';
            });
            var controller=new AbortController();
            controller.signal.addEventListener('abort',function(e){
                if(e.isTrusted===true&&e.composed===false)trace=trace+'A';
            });
        "#,
        )
        .unwrap();
        vm.dispatch_lifecycle_event("readystatechange").unwrap();
        vm.eval_script("controller.abort();").unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("DPA".into())));
    }

    #[test]
    fn m432b_legacy_create_event_keeps_untrusted_uncomposed_defaults() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var legacy=document.createEvent('Event');
            var initial=legacy.isTrusted===false&&legacy.composed===false;
            legacy.initEvent('legacy',true,true);
            var result=initial&&!legacy.isTrusted&&!legacy.composed&&
                legacy.bubbles&&legacy.cancelable&&legacy.type==='legacy';
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432_element_composed_path_is_visible_only_during_dispatch() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "outer".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "inner".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var outer=document.getElementById('outer');
            var inner=document.getElementById('inner');
            var e=new Event('ping',{bubbles:true});
            var before=e.composedPath().length;
            var observed='';
            window.addEventListener('ping',function(e){
                var p=e.composedPath();
                if(p.length===4&&p[0]===inner&&p[1]===outer&&
                  p[2]===document&&p[3]===window)observed=observed+'C';
            },true);
            inner.addEventListener('ping',function(e){
                var p=e.composedPath();
                if(p.length===4&&p[0]===inner&&e.eventPhase===2)observed=observed+'T';
            });
            inner.dispatchEvent(e);
            var after=e.composedPath().length;
            var result=before===0&&after===0&&observed==='CT';
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432_document_window_and_abort_signal_have_distinct_event_paths() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            document.addEventListener('ping',function(e){
                var p=e.composedPath();
                if(p.length===2&&p[0]===document&&p[1]===window)trace=trace+'D';
            });
            window.addEventListener('pong',function(e){
                var p=e.composedPath();
                if(p.length===1&&p[0]===window)trace=trace+'W';
            });
            var c=new AbortController();
            c.signal.addEventListener('abort',function(e){
                var p=e.composedPath();
                if(p.length===1&&p[0]===c.signal)trace=trace+'A';
            });
            document.dispatchEvent(new Event('ping'));
            window.dispatchEvent(new Event('pong'));
            c.abort();
            var result=trace==='DWA';
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432_cancel_bubble_true_stops_ancestors_but_not_same_target_listeners() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "outer".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "inner".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var outer=document.getElementById('outer');
            var inner=document.getElementById('inner');
            var trace='';
            inner.addEventListener('ping',function(e){
                e.cancelBubble=true;
                e.cancelBubble=false;
                trace=trace+(e.cancelBubble?'A':'BAD');
            });
            inner.addEventListener('ping',function(e){
                trace=trace+(e.cancelBubble?'B':'BAD');
            });
            outer.addEventListener('ping',function(){trace=trace+'WRONG';});
            document.addEventListener('ping',function(){trace=trace+'WRONG';});
            var e=new Event('ping',{bubbles:true,cancelable:true});
            inner.dispatchEvent(e);
            var after=e.cancelBubble;
            var result=trace==='AB'&&!after;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432_legacy_create_event_composed_path_resets_between_dispatches() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "x".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.eval_script(
            r#"
            var e=document.createEvent('Event');
            var before=e.composedPath().length;
            e.initEvent('pulse',true,true);
            var hits=0;
            document.getElementById('x').addEventListener('pulse',function(event){
                if(event.composedPath().length===3)hits=hits+1;
            });
            document.getElementById('x').dispatchEvent(e);
            var afterFirst=e.composedPath().length;
            document.getElementById('x').dispatchEvent(e);
            var result=before===0&&afterFirst===0&&hits===2&&e.composedPath().length===0;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m432_native_click_composed_path_exposes_original_connected_ancestors() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "outer".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "inner".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var trace='';
            document.getElementById('inner').addEventListener('click',function(e){
                var p=e.composedPath();
                if(p.length===4&&p[0].id==='inner'&&p[1].id==='outer'
                    &&p[2]===document&&p[3]===window)trace=trace+'C';
                e.cancelBubble=true;
            });
            document.addEventListener('click',function(){trace=trace+'BAD';});
        "#,
        )
        .unwrap();
        assert!(vm.dispatch_dom_click_path(&[2, 1]).unwrap());
        assert_eq!(vm.global("trace"), Some(&JsValue::String("C".into())));
    }

    #[test]
    fn m431c_window_document_and_signal_property_handlers_keep_insertion_order() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            document.onreadystatechange=function(){trace=trace+'D';};
            document.addEventListener('readystatechange',function(){trace=trace+'d';});
            window.onload=function(){trace=trace+'W';};
            window.addEventListener('load',function(){trace=trace+'w';});
            var controller=new AbortController();
            controller.signal.onabort=function(){trace=trace+'S';};
            controller.signal.addEventListener('abort',function(){trace=trace+'s';});
        "#,
        )
        .unwrap();
        vm.dispatch_lifecycle_event("readystatechange").unwrap();
        vm.dispatch_lifecycle_event("load").unwrap();
        vm.eval_script("controller.abort();").unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("DdWwSs".into())));
    }

    #[test]
    fn m431c_window_onload_removed_then_reregistered_same_function_is_new_slot() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            var changed=false;
            function later(){trace=trace+'B';}
            window.addEventListener('load',function(){
                trace=trace+'A';
                if(!changed){
                    changed=true;
                    window.onload=null;
                    window.onload=later;
                }
            });
            window.onload=later;
        "#,
        )
        .unwrap();
        vm.dispatch_lifecycle_event("load").unwrap();
        vm.dispatch_lifecycle_event("load").unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAB".into())));
    }

    #[test]
    fn m431c_reassigning_property_without_null_preserves_event_handler_slot() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            window.onload=function(){trace=trace+'P';};
            window.addEventListener('load',function(){trace=trace+'L';});
            window.onload=function(){trace=trace+'Q';};
        "#,
        )
        .unwrap();
        vm.dispatch_lifecycle_event("load").unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("QL".into())));
    }

    #[test]
    fn m431b_onclick_listener_order_depends_on_registration_time() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "early".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "late".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            var early=document.getElementById('early');
            var late=document.getElementById('late');
            early.onclick=function(){trace=trace+'P';};
            early.addEventListener('click',function(){trace=trace+'A';});
            late.addEventListener('click',function(){trace=trace+'B';});
            late.onclick=function(){trace=trace+'Q';};
            early.click();
            late.click();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("PABQ".into())));
    }

    #[test]
    fn m431b_onclick_clear_then_reassign_moves_handler_to_new_slot() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var b=document.getElementById('button');
            var trace='';
            function cb(){trace=trace+'P';}
            b.onclick=cb;
            b.addEventListener('click',function(){trace=trace+'A';});
            b.click();
            b.onclick=null;
            b.onclick=cb;
            b.click();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("PAAP".into())));
    }

    #[test]
    fn m431b_onclick_immediate_stop_prevents_later_listeners() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            var b=document.getElementById('button');
            b.onclick=function(e){trace=trace+'P';e.stopImmediatePropagation();};
            b.addEventListener('click',function(){trace=trace+'WRONG';});
            b.click();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("P".into())));
    }

    #[test]
    fn m431_element_remove_readd_same_function_does_not_reenter_current_event() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var button=document.getElementById('button');
            var trace='';
            var changed=false;
            function later(){trace=trace+'B';}
            button.addEventListener('pulse',function(){
                trace=trace+'A';
                if(!changed){
                    changed=true;
                    button.removeEventListener('pulse',later);
                    button.addEventListener('pulse',later);
                }
            });
            button.addEventListener('pulse',later);
            button.dispatchEvent(new Event('pulse'));
            button.dispatchEvent(new Event('pulse'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAB".into())));
    }

    #[test]
    fn m431_window_remove_readd_same_function_respects_dispatch_snapshot() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var trace='';
            var changed=false;
            function later(){trace=trace+'B';}
            window.addEventListener('pulse',function(){
                trace=trace+'A';
                if(!changed){
                    changed=true;
                    window.removeEventListener('pulse',later);
                    window.addEventListener('pulse',later);
                }
            });
            window.addEventListener('pulse',later);
            window.dispatchEvent(new Event('pulse'));
            window.dispatchEvent(new Event('pulse'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAB".into())));
    }

    #[test]
    fn m431_abort_signal_event_target_remove_readd_semantics() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var signal=new AbortController().signal;
            var trace='';
            var changed=false;
            function later(){trace=trace+'B';}
            signal.addEventListener('probe',function(){
                trace=trace+'A';
                if(!changed){
                    changed=true;
                    signal.removeEventListener('probe',later);
                    signal.addEventListener('probe',later);
                }
            });
            signal.addEventListener('probe',later);
            signal.dispatchEvent(new Event('probe'));
            signal.dispatchEvent(new Event('probe'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAB".into())));
    }

    #[test]
    fn m431_onclick_readded_same_callback_during_dispatch_does_not_run_stale_slot() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var button=document.getElementById('button');
            var trace='';
            var changed=false;
            function later(){trace=trace+'B';}
            button.addEventListener('click',function(){
                trace=trace+'A';
                if(!changed){
                    changed=true;
                    button.onclick=null;
                    button.onclick=later;
                }
            });
            button.onclick=later;
            button.click();
            button.click();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAB".into())));
    }

    #[test]
    fn m431_once_and_abort_signal_do_not_reanimate_stale_listener() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var button=document.getElementById('button');
            var c=new AbortController();
            var trace='';
            function once(){trace=trace+'O';}
            button.addEventListener('click',function(){
                if(trace===''){
                    button.removeEventListener('click',once);
                    button.addEventListener('click',once,{signal:c.signal,once:true});
                }
                trace=trace+'A';
            });
            button.addEventListener('click',once,{signal:c.signal});
            button.click();
            button.click();
            c.abort();
            button.click();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AAOA".into())));
    }

    #[test]
    fn m430d_dom_exception_to_string_legacy_code_and_readonly_fields() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var a=new DOMException('not here','NotFoundError');
            var b=new DOMException('','SecurityError');
            var c=new DOMException('plain','UnknownError');
            var result=a.toString()==='NotFoundError: not here'&&a.code===8&&
                b.code===18&&b.toString()==='SecurityError'&&
                c.code===0&&c.toString()==='UnknownError: plain';
            a.name='fake';a.message='fake';a.code=99;
            result=result&&a.name==='NotFoundError'&&a.message==='not here'&&a.code===8;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn g3_dispatched_fetch_preserves_callbacks_across_gc_then_reclaims_them() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"var fetchState='pending';
               function start(){
                  var ctrl=new AbortController();
                  fetch('payload.txt',{signal:ctrl.signal})
                    .then(function(response){return response.text();})
                    .then(function(body){fetchState=body;});
               }
               start();"#,
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        let id = requests[0].id;
        let callback = vm.text_callbacks.get(&id).cloned().unwrap();
        let signal = vm.text_request_signals[&id];
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.get_property(&callback, "length").is_ok());
        assert!(vm.object(signal).is_ok());
        assert!(!vm.complete_text_request(id, Ok("safe after GC".into())));
        assert_eq!(
            vm.global("fetchState"),
            Some(&JsValue::String("safe after GC".into()))
        );
        assert!(vm.text_callbacks.is_empty());
        assert!(vm.text_request_signals.is_empty());
        vm.collect_garbage_with_roots(&[]).unwrap();
        let JsValue::Object(callback_id) = callback else {
            panic!("expected callback");
        };
        assert!(vm.object(callback_id).is_err());
        assert!(vm.object(signal).is_err());
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_fetch_composite_abort_survives_repeated_idle_gc_after_dropping_js_signal() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"var source=new AbortController();
               var state='pending';
               var composite=AbortSignal.any([source.signal,AbortSignal.timeout(60000)]);
               fetch('payload.txt',{signal:composite})
                 .then(function(){state='BAD';},
                       function(reason){state=reason;});
               composite=null;"#,
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        let id = requests[0].id;
        let signal = vm.text_request_signals[&id];
        for _ in 0..16 {
            vm.eval_script("for(var i=0;i<24;i=i+1){var tmp={};tmp.self=tmp;}tmp=null;")
                .unwrap();
            vm.collect_garbage_with_roots(&[]).unwrap();
            assert!(vm.object(signal).is_ok(), "in-flight composite signal lost");
        }
        vm.eval_script("source.abort('cancelled');source=null;")
            .unwrap();
        assert_eq!(
            vm.global("state"),
            Some(&JsValue::String("cancelled".into()))
        );
        assert!(!vm.text_callbacks.contains_key(&id));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(
            vm.object(signal).is_err(),
            "completed request must release signal"
        );
        assert!(!vm.complete_text_request(id, Ok("late reply".into())));
        assert_eq!(
            vm.global("state"),
            Some(&JsValue::String("cancelled".into()))
        );
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn g3_cancelled_inflight_fetch_frees_callback_before_stale_reply() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"var ctrl=new AbortController();
               var fetchState='pending';
               fetch('payload.txt',{signal:ctrl.signal})
                 .then(function(){fetchState='BAD';},
                       function(reason){fetchState=reason;});"#,
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        let id = requests[0].id;
        let callback = vm.text_callbacks[&id].clone();
        let signal = vm.text_request_signals[&id];
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("ctrl.abort('cancelled');ctrl=null;")
            .unwrap();
        assert_eq!(
            vm.global("fetchState"),
            Some(&JsValue::String("cancelled".into()))
        );
        assert!(!vm.text_callbacks.contains_key(&id));
        assert!(!vm.text_request_signals.contains_key(&id));
        vm.collect_garbage_with_roots(&[]).unwrap();
        let JsValue::Object(callback_id) = callback else {
            panic!("expected callback");
        };
        assert!(vm.object(callback_id).is_err());
        assert!(vm.object(signal).is_err());
        assert!(!vm.complete_text_request(id, Ok("stale payload".into())));
        assert_eq!(
            vm.global("fetchState"),
            Some(&JsValue::String("cancelled".into()))
        );
        assert!(vm.trace_heap_reachability().is_ok());
    }

    #[test]
    fn m430d_successful_fetch_with_signal_resolves_and_later_abort_cannot_change_result() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var controller=new AbortController();
            var state='pending';
            fetch('data.txt',{signal:controller.signal})
              .then(function(response){return response.text();})
              .then(function(body){state=body;})
              .catch(function(){state='BAD';});
        "#,
        )
        .unwrap();
        let tasks = vm.take_text_requests();
        assert_eq!(tasks.len(), 1);
        assert!(!vm.complete_text_request(tasks[0].id, Ok("RESPONSE-DONE".into())));
        assert_eq!(
            vm.global("state"),
            Some(&JsValue::String("RESPONSE-DONE".into()))
        );
        vm.eval_script("controller.abort();").unwrap();
        assert_eq!(
            vm.global("state"),
            Some(&JsValue::String("RESPONSE-DONE".into()))
        );
    }

    #[test]
    fn m430d_abort_signal_any_timeout_drives_fetch_rejection() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var c=new AbortController();
            var composite=AbortSignal.any([c.signal,AbortSignal.timeout(0)]);
            var state='pending';
            fetch('file.txt',{signal:composite}).catch(function(error){
                state=error.name==='TimeoutError'?'TIMEOUT':'BAD';
            });
        "#,
        )
        .unwrap();
        assert_eq!(vm.take_text_requests().len(), 1);
        assert_eq!(vm.run_due_timers(16).failed, 0);
        assert_eq!(vm.global("state"), Some(&JsValue::String("TIMEOUT".into())));
    }

    #[test]
    fn m430c_fetch_signal_aborts_pending_promise_and_ignores_late_completion() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var c=new AbortController();
            var outcome='pending';
            fetch('message.txt',{signal:c.signal}).then(
                function(){outcome='BAD resolved';},
                function(reason){outcome=reason==='stop'?'aborted':'BAD reason';}
            );
        "#,
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            vm.global("outcome"),
            Some(&JsValue::String("pending".into()))
        );
        vm.eval_script("c.abort('stop');").unwrap();
        assert_eq!(
            vm.global("outcome"),
            Some(&JsValue::String("aborted".into()))
        );
        assert!(!vm.complete_text_request(requests[0].id, Ok("late".into())));
        assert_eq!(
            vm.global("outcome"),
            Some(&JsValue::String("aborted".into()))
        );
    }

    #[test]
    fn m430c_fetch_preaborted_signal_rejects_without_queueing_request() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(r#"
            var c=new AbortController();
            c.abort(new DOMException('cancelled','AbortError'));
            var state='pending';
            fetch('message.txt',{signal:c.signal}).then(
                function(){state='BAD resolved';},
                function(reason){state=reason===c.signal.reason&&reason.code===20?'ok':'BAD reason';}
            );
        "#).unwrap();
        assert_eq!(vm.global("state"), Some(&JsValue::String("ok".into())));
        assert!(vm.take_text_requests().is_empty());
        assert!(!vm.has_text_requests());
    }

    #[test]
    fn m430c_fetch_abort_before_native_dispatch_removes_queued_request() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var c=new AbortController();
            var state='pending';
            var input=new Request('message.txt',{signal:c.signal});
            var cloned=new Request(input);
            fetch(cloned).catch(function(reason){
                state=reason==='queued'?'removed':'BAD reason';
            });
            c.abort('queued');
            var same=cloned.signal===c.signal;
        "#,
        )
        .unwrap();
        assert!(vm.take_text_requests().is_empty());
        assert_eq!(vm.global("state"), Some(&JsValue::String("removed".into())));
        assert_eq!(vm.global("same"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430c_fetch_timeout_signal_rejects_with_timeout_error() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var signal=AbortSignal.timeout(0);
            var state='pending';
            fetch('message.txt',{signal:signal}).catch(function(reason){
                state=reason.name==='TimeoutError'&&reason.code===23?'timeout':'BAD';
            });
        "#,
        )
        .unwrap();
        assert_eq!(vm.take_text_requests().len(), 1);
        assert_eq!(vm.run_due_timers(16).failed, 0);
        assert_eq!(vm.global("state"), Some(&JsValue::String("timeout".into())));
    }

    #[test]
    fn m430c_invalid_fetch_signal_rejects_without_queueing() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var state='pending';
            fetch('message.txt',{signal:{aborted:false,
                addEventListener:function(){},removeEventListener:function(){}}})
            .catch(function(reason){state=reason.name==='TypeError'?'rejected':'BAD';});
        "#,
        )
        .unwrap();
        assert_eq!(
            vm.global("state"),
            Some(&JsValue::String("rejected".into()))
        );
        assert!(vm.take_text_requests().is_empty());
    }

    #[test]
    fn m430b_dom_exception_abort_error_instanceof_and_custom_reason() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "x".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var x=new DOMException('No access','AbortError');
            var c=new AbortController();
            c.abort();
            var reason=c.signal.reason;
            var staticReason=AbortSignal.abort().reason;
            var caught=false;
            try {c.signal.throwIfAborted();} catch(error){caught=error===reason;}
            var result=x.name==='AbortError'&&x.message==='No access'&&x.code===20&&
              x instanceof DOMException&&reason instanceof DOMException&&
              reason.name==='AbortError'&&reason.code===20&&
              staticReason instanceof DOMException&&caught;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430b_timeout_aborts_during_host_tick_and_runs_abort_handler_once() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "x".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var signal=AbortSignal.timeout(0);
            var trace='';
            signal.addEventListener('abort',function(e){
                if(signal.aborted&&e.target===signal&&signal.reason.name==='TimeoutError')
                   trace=trace+'T';
            });
            var before=!signal.aborted;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("before"), Some(&JsValue::Boolean(true)));
        assert_eq!(vm.next_timer_wait(), Some(Duration::ZERO));
        let tick = vm.run_due_timers(16);
        assert_eq!(tick.failed, 0);
        assert_eq!(tick.fired, 1);
        assert_eq!(vm.global("trace"), Some(&JsValue::String("T".into())));
        vm.eval_script("var result=signal.aborted&&signal.reason.code===23;")
            .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
        assert_eq!(vm.next_timer_wait(), None);
    }

    #[test]
    fn m430b_signal_any_first_aborted_wins_and_cascades() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "x".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var a=new AbortController();
            var b=new AbortController();
            var combined=AbortSignal.any([a.signal,b.signal]);
            var nested=AbortSignal.any([combined]);
            var trace='';
            combined.addEventListener('abort',function(){trace=trace+'C';});
            nested.addEventListener('abort',function(){trace=trace+'N';});
            var started=!combined.aborted&&!nested.aborted;
            b.abort('second');
            a.abort('first');
            var pre=AbortSignal.any([a.signal,b.signal]);
            var empty=AbortSignal.any([]);
            var result=started&&combined.aborted&&nested.aborted&&
                combined.reason==='second'&&nested.reason==='second'&&
                pre.aborted&&pre.reason==='first'&&!empty.aborted&&trace==='CN';
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430b_signal_any_releases_bound_listener_before_dispatch() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "x".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var a=new AbortController();
            var b=new AbortController();
            var combined=AbortSignal.any([a.signal,b.signal]);
            var trace='';
            document.addEventListener('pulse',function(){trace=trace+'BAD';},
                {signal:combined});
            a.abort('stop');
            document.dispatchEvent(new Event('pulse'));
            var result=trace===''&&combined.aborted&&combined.reason==='stop';
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430b_timeout_and_any_reject_invalid_inputs() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "x".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var errors=0;
            try {AbortSignal.timeout(-1);} catch(e){errors=errors+1;}
            try {AbortSignal.timeout(1.5);} catch(e){errors=errors+1;}
            try {AbortSignal.any([{}]);} catch(e){errors=errors+1;}
            try {AbortSignal.any('bad');} catch(e){errors=errors+1;}
            var result=errors===4;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430_abort_signal_static_abort_and_throw_if_aborted() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var idle=new AbortController().signal;
            var safe=idle.throwIfAborted()===undefined;
            var signal=AbortSignal.abort('closed');
            var threw=false;
            try { signal.throwIfAborted(); } catch(e){ threw=e==='closed'; }
            var forbidden=false;
            try { new AbortSignal(); } catch(e){ forbidden=true; }
            var result=typeof AbortSignal==='function'&&safe&&forbidden&&
                       signal.aborted&&signal.reason==='closed'&&threw;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430_abort_controller_signal_state_reason_and_idempotent_abort_event() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "node".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var ctrl=new AbortController();
            var signal=ctrl.signal;
            var same=signal===ctrl.signal;
            var before=!signal.aborted&&signal.reason===undefined;
            var hits=0;
            signal.addEventListener('abort',function(e){
                if(e.type==='abort'&&e.target===signal&&this===signal&&e.eventPhase===2)hits=hits+1;
            });
            signal.onabort=function(){hits=hits+10;};
            ctrl.abort('finished');
            ctrl.abort('ignored');
            signal.aborted=false;
            signal.reason='forged';
            ctrl.signal=null;
            var state=same&&before&&signal.aborted&&signal.reason==='finished'&&
                      hits===11&&ctrl.signal===signal;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("state"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m430_signal_removes_element_window_document_handlers_and_skips_aborted_registration() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.eval_script(
            r#"
            var ctrl=new AbortController();
            var button=document.getElementById('button');
            var trace='';
            button.addEventListener('ping',function(){trace=trace+'E';},{signal:ctrl.signal});
            document.addEventListener('ping',function(){trace=trace+'D';},{signal:ctrl.signal});
            window.addEventListener('ping',function(){trace=trace+'W';},
                {signal:ctrl.signal,capture:true});
            button.addEventListener('ping',function(){trace=trace+'K';});
            button.dispatchEvent(new Event('ping',{bubbles:true}));
            ctrl.abort();
            button.dispatchEvent(new Event('ping',{bubbles:true}));
            button.addEventListener('ping',function(){trace=trace+'BAD';},{signal:ctrl.signal});
            button.dispatchEvent(new Event('ping',{bubbles:true}));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("WEKDKK".into())));
        assert!(vm.event_listener_errors().is_empty());
    }

    #[test]
    fn m430_abort_during_callback_removes_pending_handlers_in_same_dispatch() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 2,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var ctrl=new AbortController();
            var button=document.getElementById('button');
            var trace='';
            button.addEventListener('ping',function(){
                trace=trace+'A';
                ctrl.abort('cancel');
            });
            button.addEventListener('ping',function(){trace=trace+'BAD';},{signal:ctrl.signal});
            button.addEventListener('ping',function(){trace=trace+'Z';});
            button.dispatchEvent(new Event('ping'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AZ".into())));
    }

    #[test]
    fn m430_duplicate_registration_keeps_initial_signal_options() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 3,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var ctrl=new AbortController();
            var button=document.getElementById('button');
            var trace='';
            function cb(){trace=trace+'A';}
            function free(){trace=trace+'B';}
            button.addEventListener('ping',cb);
            button.addEventListener('ping',cb,{signal:ctrl.signal,once:true});
            button.addEventListener('ping',free,{signal:ctrl.signal});
            ctrl.abort();
            button.dispatchEvent(new Event('ping'));
            button.dispatchEvent(new Event('ping'));
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("AA".into())));
    }

    #[test]
    fn m430_abort_signal_event_reports_exceptions_without_stopping_handlers() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 4,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var ctrl=new AbortController();
            var trace='';
            ctrl.signal.addEventListener('abort',function(){throw new Error('abort error')});
            ctrl.signal.addEventListener('abort',function(){trace=trace+'ok';},{once:true});
            ctrl.abort();
            ctrl.abort();
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("ok".into())));
        let errors = vm.take_event_listener_errors();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("abort error"), "{errors:?}");
    }

    #[test]
    fn m430_invalid_listener_signal_throws_and_manual_removal_still_works() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 5,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var ctrl=new AbortController();
            var button=document.getElementById('button');
            var invalid=false;
            function handler(){}
            try { button.addEventListener('ping',handler,{signal:{aborted:false}}); }
            catch(e) { invalid=true; }
            button.addEventListener('ping',handler,{signal:ctrl.signal});
            button.removeEventListener('ping',handler,false);
            ctrl.abort();
            var result=invalid&&ctrl.signal.aborted;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn m429b_element_event_reaches_window_document_with_full_phase_order() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "outer".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "inner".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var outer=document.getElementById('outer');
            var inner=document.getElementById('inner');
            var trace='';
            window.addEventListener('ping',function(e){
                if(e.eventPhase===1&&e.target===inner)trace=trace+'W';
            },true);
            document.addEventListener('ping',function(e){
                if(e.eventPhase===1&&e.currentTarget===document)trace=trace+'D';
            },true);
            outer.addEventListener('ping',function(e){
                if(e.eventPhase===1)trace=trace+'R';
            },true);
            inner.addEventListener('ping',function(e){
                if(e.eventPhase===2)trace=trace+'T';
            },true);
            inner.addEventListener('ping',function(e){
                if(e.eventPhase===2)trace=trace+'A';
            });
            outer.addEventListener('ping',function(e){
                if(e.eventPhase===3)trace=trace+'r';
            });
            document.addEventListener('ping',function(e){
                if(e.eventPhase===3)trace=trace+'d';
            });
            window.addEventListener('ping',function(e){
                if(e.eventPhase===3)trace=trace+'w';
            });
            var full=new Event('ping',{bubbles:true});
            var accepted=inner.dispatchEvent(full);
            var fullResult=trace+'|'+accepted+'|'+full.eventPhase+'|'+(full.currentTarget===null);
            trace='';
            var short=new Event('ping');
            inner.dispatchEvent(short);
            var shortResult=trace;
        "#,
        )
        .unwrap();
        assert_eq!(
            vm.global("fullResult"),
            Some(&JsValue::String("WDRTArdw|true|0|true".into()))
        );
        assert_eq!(
            vm.global("shortResult"),
            Some(&JsValue::String("WDRTA".into()))
        );
    }

    #[test]
    fn m429b_global_only_click_handlers_receive_native_and_programmatic_click() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "outer".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "inner".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var trace='';
            window.addEventListener('click',function(e){trace=trace+'C';},true);
            document.addEventListener('click',function(e){trace=trace+'D';},true);
            document.addEventListener('click',function(e){trace=trace+'d';});
            window.addEventListener('click',function(e){trace=trace+'w';});
        "#,
        )
        .unwrap();
        assert!(!vm.has_dom_click_listener(2));
        assert!(vm.has_dom_click_path_listener(&[2, 1]));
        assert!(vm.dispatch_dom_click_path(&[2, 1]).unwrap());
        vm.eval_script("document.getElementById('inner').click();")
            .unwrap();
        assert_eq!(
            vm.global("trace"),
            Some(&JsValue::String("CDdwCDdw".into()))
        );
    }

    #[test]
    fn m429b_removed_connected_element_stops_reaching_window_and_document() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([
            DomElementSnapshot {
                node: 1,
                id: "parent".into(),
                text_content: String::new(),
            },
            DomElementSnapshot {
                node: 2,
                id: "child".into(),
                text_content: String::new(),
            },
        ])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_tag(2, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_existing_node(2, Some(1), vec![]);
        vm.eval_script(
            r#"
            var parent=document.getElementById('parent');
            var child=document.getElementById('child');
            var trace='';
            window.addEventListener('gone',function(){trace=trace+'W';},true);
            document.addEventListener('gone',function(){trace=trace+'D';});
            child.addEventListener('gone',function(){trace=trace+'T';});
            child.dispatchEvent(new Event('gone',{bubbles:true}));
            var whileConnected=trace;
            trace='';
            child.remove();
            child.dispatchEvent(new Event('gone',{bubbles:true}));
            var afterRemove=trace;
        "#,
        )
        .unwrap();
        assert_eq!(
            vm.global("whileConnected"),
            Some(&JsValue::String("WTD".into()))
        );
        assert_eq!(vm.global("afterRemove"), Some(&JsValue::String("T".into())));
    }

    #[test]
    fn m429b_detached_nodes_do_not_reach_global_event_targets() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "attached".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "div".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.eval_script(
            r#"
            var trace='';
            document.addEventListener('signal',function(){trace=trace+'D';});
            window.addEventListener('signal',function(){trace=trace+'W';},true);
            var lone=document.createElement('span');
            lone.addEventListener('signal',function(){trace=trace+'L';});
            lone.dispatchEvent(new Event('signal',{bubbles:true}));
            var afterLone=trace;
            document.getElementById('attached').dispatchEvent(
                new Event('signal',{bubbles:true}));
            var afterAttached=trace;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("afterLone"), Some(&JsValue::String("L".into())));
        assert_eq!(
            vm.global("afterAttached"),
            Some(&JsValue::String("LW D".replace(" ", "")))
        );
    }

    #[test]
    fn m429b_document_capture_stop_blocks_element_then_allows_event_reuse() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "inner".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_tag(1, "button".into());
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.eval_script(
            r#"
            var trace='';
            function stop(e){trace=trace+'C';e.stopPropagation();}
            document.addEventListener('ping',stop,true);
            document.getElementById('inner').addEventListener('ping',
                function(){trace=trace+'T';});
            var event=new Event('ping',{bubbles:true});
            document.getElementById('inner').dispatchEvent(event);
            document.removeEventListener('ping',stop,{capture:true});
            document.getElementById('inner').dispatchEvent(event);
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("CT".into())));
    }

    #[test]
    fn m429_document_custom_event_crosses_window_capture_and_bubble() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "node".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            window.addEventListener('custom',function(e){
                if(e.eventPhase===1&&e.target===document&&this===window)trace=trace+'C';
            },{capture:true});
            document.addEventListener('custom',function(e){
                if(e.eventPhase===2&&e.currentTarget===document)trace=trace+'T';
            },true);
            document.addEventListener('custom',function(){trace=trace+'D'});
            window.addEventListener('custom',function(e){
                if(e.eventPhase===3&&e.currentTarget===window)trace=trace+'W';
            });
            var event=new Event('custom',{bubbles:true,cancelable:true});
            var accepted=document.dispatchEvent(event);
            var result=trace+'|'+accepted+'|'+event.eventPhase+'|'+(event.currentTarget===null);
        "#,
        )
        .unwrap();
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String("CTDW|true|0|true".into()))
        );
    }

    #[test]
    fn m429_lifecycle_once_capture_and_remove_options_before_parser_completion() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "node".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            function early(){trace=trace+'BAD'}
            document.addEventListener('readystatechange',early,{capture:true});
            document.removeEventListener('readystatechange',early,{capture:true});
            function once(){trace=trace+'O'}
            document.addEventListener('readystatechange',once,{once:true});
            document.addEventListener('readystatechange',once,{once:false});
            document.addEventListener('readystatechange',function(){trace=trace+'R';});
            document.onreadystatechange=function(){trace=trace+'P'};
        "#,
        )
        .unwrap();
        vm.dispatch_lifecycle_event("readystatechange").unwrap();
        vm.dispatch_lifecycle_event("readystatechange").unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("ORPRP".into())));
    }

    #[test]
    fn m429_global_once_nested_and_passive_cancelation() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "node".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            window.addEventListener('beep',function(e){
                trace=trace+'O';
                window.dispatchEvent(new Event('beep'));
            },{once:true});
            window.addEventListener('beep',function(e){
                e.preventDefault();e.returnValue=false;
                trace=trace+(e.defaultPrevented?'WRONG':'P');
            },{passive:true});
            var a=window.dispatchEvent(new Event('beep',{cancelable:true}));
            var b=window.dispatchEvent(new Event('beep'));
            var result=trace+'|'+a+'|'+b;
        "#,
        )
        .unwrap();
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String("OPPP|true|true".into()))
        );
    }

    #[test]
    fn m429_lifecycle_exceptions_and_immediate_stop_isolate_remaining_listeners() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "node".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            document.addEventListener('DOMContentLoaded',function(){
                throw new Error('lifecycle failure');
            });
            document.addEventListener('DOMContentLoaded',function(e){
                trace=trace+'A';
                e.stopImmediatePropagation();
            });
            document.addEventListener('DOMContentLoaded',function(){
                trace=trace+'WRONG';
            });
        "#,
        )
        .unwrap();
        vm.dispatch_lifecycle_event("DOMContentLoaded").unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("A".into())));
        let errors = vm.take_event_listener_errors();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("lifecycle failure"), "{errors:?}");
    }

    #[test]
    fn m429_window_capture_stop_blocks_document_target_then_allows_event_reuse() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "node".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var trace='';
            function halt(e){trace=trace+'C';e.stopPropagation();}
            window.addEventListener('alert',halt,true);
            document.addEventListener('alert',function(){trace=trace+'D';});
            var e=new Event('alert',{bubbles:true});
            document.dispatchEvent(e);
            window.removeEventListener('alert',halt,{capture:true});
            document.dispatchEvent(e);
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("CD".into())));
    }

    #[test]
    fn event_once_is_removed_before_nested_dispatch_and_dedup_keeps_first_options() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 7,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var node=document.getElementById('button');
            var hits=0;
            function once(e) {
                hits=hits+1;
                node.dispatchEvent(new Event('ping'));
            }
            node.addEventListener('ping', once, {once:true});
            node.addEventListener('ping', once, {once:false});
            var a=node.dispatchEvent(new Event('ping'));
            var b=node.dispatchEvent(new Event('ping'));
            var count=hits;
        "#,
        )
        .unwrap();
        assert_eq!(vm.global("count"), Some(&JsValue::Number(1.0)));
        assert_eq!(vm.global("a"), Some(&JsValue::Boolean(true)));
        assert_eq!(vm.global("b"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn passive_listener_cannot_cancel_with_prevent_default_or_return_value() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 8,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(r#"
            var node=document.getElementById('button');
            var seen='';
            function passive(e) {
                e.preventDefault();
                e.returnValue=false;
                seen=seen+(e.defaultPrevented?'WRONG':'P');
            }
            node.addEventListener('change',passive,{passive:true});
            var first=new Event('change',{cancelable:true});
            var accepted=node.dispatchEvent(first);
            node.removeEventListener('change',passive,{capture:false});
            node.addEventListener('change',function(e) {
                e.preventDefault();
                seen=seen+(e.defaultPrevented?'N':'WRONG');
            });
            var second=new Event('change',{cancelable:true});
            var denied=node.dispatchEvent(second);
            var outcome=seen+'|'+accepted+'|'+first.defaultPrevented+'|'+denied+'|'+second.defaultPrevented;
        "#).unwrap();
        assert_eq!(
            vm.global("outcome"),
            Some(&JsValue::String("PN|true|false|false|true".into()))
        );
    }

    #[test]
    fn listener_throw_isolated_and_later_listeners_run() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 9,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var node=document.getElementById('button');
            var trace='';
            node.addEventListener('save',function(){throw new Error('listener boom');});
            node.addEventListener('save',function(){trace=trace+'ok';});
            var event=new Event('save');
            var accepted=node.dispatchEvent(event);
            var done=trace+'|'+accepted+'|'+(event.currentTarget===null);
        "#,
        )
        .unwrap();
        assert_eq!(
            vm.global("done"),
            Some(&JsValue::String("ok|true|true".into()))
        );
        let errors = vm.take_event_listener_errors();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("listener boom"), "{errors:?}");
        assert!(vm.event_listener_errors().is_empty());
    }

    #[test]
    fn capture_options_removal_and_listener_removed_mid_dispatch() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 10,
            id: "button".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(r#"
            var node=document.getElementById('button');
            var trace='';
            function cap(e){trace=trace+'capture';}
            function later(e){trace=trace+'wrong';}
            node.addEventListener('note',cap,{capture:true});
            node.addEventListener('note',function(e){trace=trace+'ok';node.removeEventListener('note',later);});
            node.addEventListener('note',later);
            node.removeEventListener('note',cap,{capture:true});
            node.dispatchEvent(new Event('note'));
        "#).unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("ok".into())));
    }

    #[test]
    fn native_click_once_and_passive_options_apply_to_real_click_path() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 12,
            id: "control".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            r#"
            var node=document.getElementById('control');
            var hits=0;var canceled=false;
            node.addEventListener('click',function(e) {
                hits=hits+1;
                e.preventDefault();
                canceled=e.defaultPrevented;
            }, {once:true, passive:true});
        "#,
        )
        .unwrap();
        assert!(vm.dispatch_dom_click(12).unwrap());
        assert!(!vm.has_dom_click_listener(12));
        assert!(!vm.dispatch_dom_click(12).unwrap());
        assert_eq!(vm.global("hits"), Some(&JsValue::Number(1.0)));
        assert_eq!(vm.global("canceled"), Some(&JsValue::Boolean(false)));
    }

    #[test]
    fn removing_the_last_listener_disables_click_dispatch() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 3,
            id: "press".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.eval_script(
            "var el=document.getElementById('press');             function handler(){}             el.addEventListener('click',handler);             el.addEventListener('click',handler);             el.removeEventListener('click',handler);"
        ).unwrap();
        assert!(!vm.has_dom_click_listener(3));
        assert!(!vm.dispatch_dom_click(3).unwrap());
    }

    #[test]
    fn browser_dom_host_returns_objects_and_records_changes() {
        let mut runtime = JsRuntime::with_instruction_budget(10_000);
        runtime
            .install_dom_snapshot([DomElementSnapshot {
                node: 12,
                id: "headline".into(),
                text_content: "Old".into(),
            }])
            .unwrap();
        assert_eq!(
            runtime
                .eval_script("document.getElementById('headline').textContent")
                .unwrap(),
            JsValue::String("Old".into())
        );
        assert_eq!(
            runtime
                .eval_script("document.getElementById('absent')")
                .unwrap(),
            JsValue::Null
        );
        runtime
            .eval_script(
                "var heading=document.getElementById('headline');\
             heading.textContent='Updated';",
            )
            .unwrap();
        assert_eq!(
            runtime
                .eval_script("document.getElementById('headline').textContent")
                .unwrap(),
            JsValue::String("Updated".into())
        );
        assert_eq!(
            runtime.take_dom_mutations(),
            vec![DomTextMutation {
                node: 12,
                text_content: "Updated".into(),
            }]
        );
        assert!(runtime.take_dom_mutations().is_empty());
    }

    #[test]
    fn browser_dom_host_rejects_oversized_text() {
        let mut runtime = JsRuntime::new();
        runtime
            .install_dom_snapshot([DomElementSnapshot {
                node: 1,
                id: "entry".into(),
                text_content: String::new(),
            }])
            .unwrap();
        let source = format!(
            "document.getElementById('entry').textContent='{}';",
            "x".repeat(65537)
        );
        let err = runtime.eval_script(&source).unwrap_err();
        assert_eq!(err.kind, crate::JsErrorKind::ExecutionLimit);
        assert!(runtime.take_dom_mutations().is_empty());
    }

    #[test]
    fn const_assignment_and_unknown_names_fail() {
        let mut runtime = JsRuntime::new();
        runtime.eval_script("const answer = 42").unwrap();
        let error = runtime.eval_script("answer = 7").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Type);

        let error = runtime.eval_script("missing + 1").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Reference);
    }

    #[test]
    fn executes_control_flow_and_multiple_declarations() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let x = 0, total = 0; \
                     while (x < 10) { \
                       x = x + 1; \
                       if (x === 2) { continue; } \
                       if (x === 5) { break; } \
                       total = total + x; \
                     } \
                     total",
                )
                .unwrap(),
            JsValue::Number(8.0)
        );
        assert_eq!(runtime.global("x"), Some(&JsValue::Number(5.0)));
        assert_eq!(runtime.global("total"), Some(&JsValue::Number(8.0)));
    }

    #[test]
    fn executes_for_do_while_switch_fallthrough_break_and_continue() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let total = 0;                      for (let i = 0; i < 6; i++) {                        if (i === 2) continue;                        if (i === 5) break;                        total = total + i;                      }                      let d = 0; do { d = d + 1; } while (d < 3);                      total + d",
                )
                .unwrap(),
            JsValue::Number(11.0)
        );

        assert_eq!(
            runtime
                .eval_script(
                    "let out = 0; switch (2) {                        case 1: out = 1; break;                        case 2: out = 2;                        default: out = out + 3;                        case 4: out = out + 4;                      } out",
                )
                .unwrap(),
            JsValue::Number(9.0)
        );

        assert_eq!(
            runtime
                .eval_script(
                    "let loopSwitch = 0; for (let n = 0; n < 3; n++) {                        switch (n) { case 1: continue; default: loopSwitch = loopSwitch + n; }                      } loopSwitch",
                )
                .unwrap(),
            JsValue::Number(2.0)
        );
    }

    #[test]
    fn for_let_is_lexical_while_for_var_escapes_to_function_scope() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script("for (var j = 0; j < 2; j++) {} j")
                .unwrap(),
            JsValue::Number(2.0)
        );
        runtime
            .eval_script("for (let k = 0; k < 1; k++) {}")
            .unwrap();
        let error = runtime.eval_script("k").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Reference);
    }

    #[test]
    fn prefix_and_postfix_updates_preserve_expression_values() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let i = 1; let a = i++; let b = ++i;                      let object = {x: 5}; let c = object.x--; let d = --object.x;                      (a === 1) && (b === 3) && (c === 5) && (d === 3) &&                      (i === 3) && (object.x === 3)",
                )
                .unwrap(),
            JsValue::Boolean(true)
        );
        let error = runtime
            .eval_script("const fixed = 1; fixed++;")
            .unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Type);
    }

    #[test]
    fn function_declarations_are_available_before_their_source_position() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script("let result = add(2, 3); function add(a, b) { return a + b; } result",)
                .unwrap(),
            JsValue::Number(5.0)
        );
        assert_eq!(
            runtime
                .eval_script(
                    "function outer() { return inner(); function inner() { return 7; } } outer()",
                )
                .unwrap(),
            JsValue::Number(7.0)
        );
    }

    #[test]
    fn explicit_throw_crosses_calls_and_catch_finally_obey_abrupt_completion() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "function boom() { throw 7; }                      let x = 0;                      try { boom(); } catch (e) { x = e + 1; } finally { x = x + 2; }                      x",
                )
                .unwrap(),
            JsValue::Number(10.0)
        );

        assert_eq!(
            runtime
                .eval_script(
                    "function finalReturn() { try { return 1; } finally { return 2; } } finalReturn()",
                )
                .unwrap(),
            JsValue::Number(2.0)
        );
        assert_eq!(
            runtime
                .eval_script(
                    "function preserveReturn() { try { return 3; } finally { let ignored = 1; } } preserveReturn()",
                )
                .unwrap(),
            JsValue::Number(3.0)
        );

        let error = runtime
            .eval_script("try { throw 'boom'; } finally { 1; }")
            .unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Exception);
        assert_eq!(error.message, "boom");
    }

    #[test]
    fn finally_runs_before_break_and_continue_cross_try_boundaries() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let i = 0, seen = 0;                      while (i < 4) {                        i = i + 1;                        try {                          if (i === 2) continue;                          if (i === 4) break;                          seen = seen + i;                        } finally { seen = seen + 10; }                      }                      seen",
                )
                .unwrap(),
            JsValue::Number(44.0)
        );
    }

    #[test]
    fn block_let_const_shadow_while_var_uses_function_scope() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script("let x = 1; { let x = 2; const y = 3; } x",)
                .unwrap(),
            JsValue::Number(1.0)
        );
        assert_eq!(
            runtime
                .eval_script(
                    "function scoped() { { var inside = 7; let hidden = 9; } return inside; } scoped()",
                )
                .unwrap(),
            JsValue::Number(7.0)
        );
        let error = runtime.eval_script("hidden").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Reference);
    }

    #[test]
    fn break_and_continue_unwind_nested_block_scopes() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let i = 0, total = 0; while (i < 6) { { i = i + 1; let local = i; if (i === 2) continue; if (i === 5) break; total = total + local; } } total",
                )
                .unwrap(),
            JsValue::Number(8.0)
        );
    }

    #[test]
    fn functions_accept_arguments_return_values_and_recurse() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script("function add(a, b) { return a + b; } add(4, 5)",)
                .unwrap(),
            JsValue::Number(9.0)
        );
        assert_eq!(
            runtime
                .eval_script(
                    "function fact(n) { if (n <= 1) return 1; return n * fact(n - 1); } fact(6)",
                )
                .unwrap(),
            JsValue::Number(720.0)
        );
        assert_eq!(
            runtime.eval_script("add.length").unwrap(),
            JsValue::Number(2.0)
        );
        assert_eq!(
            runtime.eval_script("add.name").unwrap(),
            JsValue::String("add".into())
        );
    }

    #[test]
    fn method_calls_bind_this_and_bare_calls_use_the_global_object() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "function addToValue(extra) { return this.value + extra; }                      let object = {value: 5, addToValue};                      object.addToValue(3)",
                )
                .unwrap(),
            JsValue::Number(8.0)
        );
        assert_eq!(
            runtime
                .eval_script(
                    "this.marker = 11; function readGlobal() { return this.marker; } readGlobal()",
                )
                .unwrap(),
            JsValue::Number(11.0)
        );
    }

    #[test]
    fn arguments_is_array_like_and_available_inside_user_functions() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "function inspect(first) { return arguments.length * 100 + arguments[0] * 10 + arguments[2]; } inspect(2, 4, 6)",
                )
                .unwrap(),
            JsValue::Number(326.0)
        );
    }

    #[test]
    fn constructors_use_function_prototypes_and_constructor_return_rules() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "function Point(x, y) { this.x = x; this.y = y; }                      Point.prototype.sum = function() { return this.x + this.y; };                      let point = new Point(4, 5);                      point.sum()",
                )
                .unwrap(),
            JsValue::Number(9.0)
        );
        assert_eq!(
            runtime
                .eval_script("function Replace() { this.x = 1; return {x: 7}; } (new Replace()).x",)
                .unwrap(),
            JsValue::Number(7.0)
        );
        assert_eq!(
            runtime
                .eval_script("Point.prototype.constructor === Point")
                .unwrap(),
            JsValue::Boolean(true)
        );
    }

    #[test]
    fn runtime_type_and_reference_errors_become_catchable_error_objects() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let typeName = ''; try { null.x; } catch (e) { typeName = e.name; } typeName",
                )
                .unwrap(),
            JsValue::String("TypeError".into())
        );
        assert_eq!(
            runtime
                .eval_script(
                    "let refName = ''; try { missingName; } catch (e) { refName = e.name; } refName",
                )
                .unwrap(),
            JsValue::String("ReferenceError".into())
        );
        assert_eq!(
            runtime
                .eval_script(
                    "let error = new TypeError('bad input'); error.name + ': ' + error.message",
                )
                .unwrap(),
            JsValue::String("TypeError: bad input".into())
        );
        let error = runtime
            .eval_script("throw new ReferenceError('missing thing')")
            .unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Exception);
        assert_eq!(error.message, "ReferenceError: missing thing");
    }

    #[test]
    fn closures_capture_and_mutate_lexical_environments_after_return() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "function makeCounter(start) { let value = start; return function(step) { value = value + step; return value; }; } let counter = makeCounter(10); counter(2); counter(3)",
                )
                .unwrap(),
            JsValue::Number(15.0)
        );
        assert_eq!(
            runtime.eval_script("counter(5)").unwrap(),
            JsValue::Number(20.0)
        );
    }

    #[test]
    fn closures_keep_exited_block_environments_alive() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let read; { let secret = 42; read = function() { return secret; }; } read()",
                )
                .unwrap(),
            JsValue::Number(42.0)
        );
    }

    #[test]
    fn named_function_expressions_can_recurse_without_leaking_the_name() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let factorial = function inner(n) { if (n <= 1) return 1; return n * inner(n - 1); }; factorial(5)",
                )
                .unwrap(),
            JsValue::Number(120.0)
        );
        let error = runtime.eval_script("inner").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Reference);
    }

    #[test]
    fn calling_non_functions_and_excessive_recursion_fail_cleanly() {
        let mut runtime = JsRuntime::new();
        let error = runtime.eval_script("let x = 1; x()").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Type);

        let error = runtime
            .eval_script("function recurse() { return recurse(); } recurse()")
            .unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::ExecutionLimit);
    }

    #[test]
    fn logical_operators_short_circuit_and_preserve_operand_values() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime.eval_script("false && missing").unwrap(),
            JsValue::Boolean(false)
        );
        assert_eq!(
            runtime.eval_script("true || missing").unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            runtime
                .eval_script("let x = 0; false && (x = 1); true || (x = 2); x")
                .unwrap(),
            JsValue::Number(0.0)
        );
        assert_eq!(
            runtime.eval_script("0 || 'fallback'").unwrap(),
            JsValue::String("fallback".into())
        );
    }

    #[test]
    fn stops_runaway_control_flow_at_instruction_budget() {
        let mut runtime = JsRuntime::with_instruction_budget(100);
        let error = runtime.eval_script("while (true) {}").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::ExecutionLimit);
    }

    #[test]
    fn objects_preserve_identity_properties_and_assignment_values() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let x = 2; let a = {x, y: 3, 'name': 'op'}; let b = a; \
                     a.y = 7; a['z'] = a.y + 1; \
                     (a === b) && (a.x + a.y + a.z === 17)",
                )
                .unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            runtime.eval_script("a.name + 'browser'").unwrap(),
            JsValue::String("opbrowser".into())
        );
        assert_eq!(
            runtime.eval_script("a.y = 9").unwrap(),
            JsValue::Number(9.0)
        );
    }

    #[test]
    fn prototype_chain_reads_inherited_properties_and_rejects_cycles() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script(
                    "let base = {answer: 42}; \
                     let child = {__proto__: base, own: 1}; \
                     child.answer + child.own",
                )
                .unwrap(),
            JsValue::Number(43.0)
        );
        assert_eq!(
            runtime.eval_script("child.__proto__ === base").unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            runtime
                .eval_script("child.answer = 7; base.answer + child.answer")
                .unwrap(),
            JsValue::Number(49.0)
        );
        let error = runtime.eval_script("base.__proto__ = child").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Type);
    }

    #[test]
    fn proto_shorthand_creates_an_ordinary_shadowing_property() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script("let __proto__ = 7; let object = {__proto__}; object.__proto__")
                .unwrap(),
            JsValue::Number(7.0)
        );
        assert_eq!(
            runtime
                .eval_script("object.__proto__ = 9; object.__proto__")
                .unwrap(),
            JsValue::Number(9.0)
        );
    }

    #[test]
    fn arrays_use_index_properties_holes_and_dynamic_length_growth() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime
                .eval_script("let values = [1,,3]; values.length")
                .unwrap(),
            JsValue::Number(3.0)
        );
        assert_eq!(
            runtime.eval_script("values[1] === undefined").unwrap(),
            JsValue::Boolean(true)
        );
        assert_eq!(
            runtime.eval_script("values[5] = 9; values.length").unwrap(),
            JsValue::Number(6.0)
        );
        assert_eq!(
            runtime.eval_script("values[5]").unwrap(),
            JsValue::Number(9.0)
        );
    }

    #[test]
    fn nullish_property_access_is_a_type_error_and_string_length_is_utf16() {
        let mut runtime = JsRuntime::new();
        assert_eq!(
            runtime.eval_script("'A😀'.length").unwrap(),
            JsValue::Number(3.0)
        );
        let error = runtime.eval_script("null.x").unwrap_err();
        assert_eq!(error.kind, crate::JsErrorKind::Type);
    }
    #[test]
    fn microtasks_wait_until_click_dispatch_finishes() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "button".into(),
            text_content: "Click".into(),
        }])
        .unwrap();
        vm.eval_script(
            "var order='';\
             document.getElementById('button').addEventListener('click',function(){\
             order=order+'A';\
             queueMicrotask(function(){order=order+'M';});\
             order=order+'B';});",
        )
        .unwrap();
        assert!(vm.dispatch_dom_click(1).unwrap());
        assert_eq!(vm.global("order"), Some(&JsValue::String("ABM".into())));
    }

    #[test]
    fn recursive_microtasks_are_bounded_and_worker_can_go_idle() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var count=0; function spin(){count=count+1;queueMicrotask(spin);}\
             queueMicrotask(spin);",
        )
        .unwrap();
        for _ in 0..5 {
            vm.run_due_timers(16);
        }
        assert!(vm.next_timer_wait().is_none());
        assert_eq!(vm.global("count"), Some(&JsValue::Number(1024.0)));
    }

    #[test]
    fn promise_executor_is_sync_but_reactions_are_fifo_microtasks() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var log=''; var p=new Promise(function(resolve){log=log+'E';resolve(3);});\
             p.then(function(x){log=log+'A'+x;return x+4;})\
              .then(function(x){log=log+'B'+x;});\
             queueMicrotask(function(){log=log+'M';});log=log+'S';",
        )
        .unwrap();
        assert_eq!(vm.global("log"), Some(&JsValue::String("ESA3MB7".into())));
    }

    #[test]
    fn async_functions_without_await_return_real_promises_and_reject_failures() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var report='';\
             async function add(x){return x+2;}\
             async function empty(){}\
             async function fail(){throw 'broken';}\
             async function missing(){missingReference;}\
             var expression=async function named(x){return Promise.resolve(x*2);};\
             add(3).then(function(v){report=report+'add:'+v+';';});\
             empty().then(function(v){report=report+'empty:'+(v===undefined)+';';});\
             fail().catch(function(e){report=report+'fail:'+e+';';});\
             missing().catch(function(e){report=report+'error:'+e.name+';';});\
             expression(4).then(function(v){report=report+'expression:'+v+';';});",
        )
        .unwrap();
        assert_eq!(
            vm.global("report"),
            Some(&JsValue::String(
                "add:5;empty:true;fail:broken;error:ReferenceError;expression:8;".into()
            ))
        );
        assert_eq!(
            vm.eval_script("typeof add.prototype").unwrap(),
            JsValue::String("undefined".into())
        );
        assert!(vm.eval_script("new add()").is_err());
    }

    #[test]
    fn async_await_resumes_after_pending_promise_across_jobs() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var settle;var order='';\
             var pending=new Promise(function(resolve){settle=resolve;});\
             async function work(n){\
               order+='start;';\
               const value=await pending;\
               order+='resumed;';\
               await Promise.resolve('next');\
               return value+n;\
             }\
             work(2).then(function(v){order+='done:'+v+';';});\
             order+='sync;';",
        )
        .unwrap();
        assert_eq!(
            vm.global("order"),
            Some(&JsValue::String("start;sync;".into()))
        );
        vm.eval_script("settle(5);").unwrap();
        assert_eq!(
            vm.global("order"),
            Some(&JsValue::String("start;sync;resumed;done:7;".into()))
        );
    }

    #[test]
    fn async_await_preserves_lexical_this_arguments_and_rejection() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var output='';\
             var receiver={base:10, run:async function(n){\
               const increment=await Promise.resolve(3);\
               return this.base+arguments[0]+increment;\
             }};\
             receiver.run(2).then(function(value){output+='value:'+value+';';});\
             async function fail(){await Promise.resolve(1);throw 'broken';}\
             fail().catch(function(reason){output+='fail:'+reason+';';});\
             async function reject(){return await Promise.reject('oops');}\
             reject().catch(function(reason){output+='reject:'+reason+';';});",
        )
        .unwrap();
        assert_eq!(
            vm.global("output"),
            Some(&JsValue::String("value:15;fail:broken;reject:oops;".into()))
        );
    }

    #[test]
    fn async_arrows_preserve_lexical_binding_and_promise_scheduling() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var doubled,joined,withAwait,lexical;\
             var f=async x=>x*2;\
             f(4).then(function(x){doubled=x;});\
             (async e=>e+e)('abc').then(function(x){joined=x;});\
             var g=async (x,y)=>{const z=await Promise.resolve(x);return z+y;};\
             g(3,7).then(function(x){withAwait=x;});\
             var holder={base:20, run:function(x){\
                var arrow=async y=>{const z=await Promise.resolve(y);return this.base+x+z;};\
                return arrow(2);\
             }};\
             holder.run(5).then(function(x){lexical=x;});",
        )
        .unwrap();
        assert_eq!(vm.global("doubled"), Some(&JsValue::Number(8.0)));
        assert_eq!(vm.global("joined"), Some(&JsValue::String("abcabc".into())));
        assert_eq!(vm.global("withAwait"), Some(&JsValue::Number(10.0)));
        assert_eq!(vm.global("lexical"), Some(&JsValue::Number(27.0)));
        assert!(vm.eval_script("new (async x=>x)()").is_err());
    }

    #[test]
    fn async_await_fetch_survives_gc_and_resumes_from_host_completion() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var state='waiting';\
             async function load(){\
               const response=await fetch('async-data.txt');\
               const text=await response.text();\
               state='loaded:'+text;\
             }\
             load();",
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(vm.global("state"), Some(&JsValue::String("waiting".into())));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(!vm.complete_text_request(requests[0].id, Ok("payload".into())));
        assert_eq!(
            vm.global("state"),
            Some(&JsValue::String("loaded:payload".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
    }

    #[test]
    fn await_nested_in_method_arguments_preserves_receiver_getter_and_evaluation_order() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var log=''; var complete;var result;             var pending=new Promise(function(resolve){complete=resolve;});             function first(){log+='first;';return 3;}             var receiver={base:10};             Object.defineProperty(receiver,'method',{get:function(){               log+='getter;';return function(a,b){log+='call:'+this.base+';';return a+b+this.base;};             }});             async function work(){               const answer=receiver.method(first(),await pending)*2;               log+='body:'+answer+';';return answer;             }             work().then(function(value){result=value;log+='then;';});             log+='sync;';",
        )
        .unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("getter;first;sync;".into()))
        );
        vm.eval_script("complete(4);").unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Number(34.0)));
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String(
                "getter;first;sync;call:10;body:34;then;".into()
            ))
        );
    }

    #[test]
    fn nested_awaits_in_binary_arrays_and_assignments_settle_in_order() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var result,side=0;             async function sum(){               const value=(await Promise.resolve(5))*(2+await Promise.resolve(4));               const entries=[side++,await Promise.resolve(3),side++];               side=await Promise.resolve(side+1);               return value+entries[1]+side;             }             sum().then(function(v){result=v;});",
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Number(36.0)));
        assert_eq!(vm.global("side"), Some(&JsValue::Number(3.0)));
    }

    #[test]
    fn nested_await_rejection_and_unsupported_control_flow_are_not_faked() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var message='';             async function fail(){return 10+(await Promise.reject('nope'));}             fail().catch(function(error){message=error;});",
        )
        .unwrap();
        assert_eq!(vm.global("message"), Some(&JsValue::String("nope".into())));
        for script in [
            "async function f(){return (await false) && await Promise.resolve(1);}",
            "async function f(){return (await true) ? await 1 : 2;}",
            "async function f(){try{return await 1;}finally{var finished=true;}}",
            "async function f(){while(true){await 1;break;}}",
            "async function f(){return {__proto__:{},value:await 1};}",
        ] {
            assert!(vm.eval_script(script).is_err(), "must reject: {script}");
        }
    }

    #[test]
    fn await_method_arguments_bypass_polluted_call_and_survive_gc() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var finish,result='waiting';             var pending=new Promise(function(resolve){finish=resolve;});             async function run(){               var object={base:6,calculate:function(a,b){return this.base+a+b;}};               object.calculate.call=function(){throw 'poisoned call';};               return object.calculate(await pending,await Promise.resolve(4));             }             run().then(function(value){result=value;},function(e){result='bad:'+e;});",
        )
        .unwrap();
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String("waiting".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("finish(2);").unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Number(12.0)));
    }

    #[test]
    fn object_literal_await_captures_values_before_suspension_and_gc() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var log='',finish,result='waiting';
               var pending=new Promise(function(resolve){finish=resolve;});
               function first(){log+='first;';return {base:7};}
               function last(){log+='last;';return 4;}
               async function work(){
                 var entry={head:first(),middle:await pending,tail:last()};
                 return entry.head.base+entry.middle+entry.tail;
               }
               work().then(function(n){result=n;});log+='sync;';"#,
        )
        .unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("first;sync;".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("finish(3)").unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Number(14.0)));
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("first;sync;last;".into()))
        );
        vm.eval_script(
            r#"async function twice(){
                 return {a:await Promise.resolve(2),b:await Promise.resolve(5)};
               }
               twice().then(function(e){result=e.a+e.b;});"#,
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::Number(7.0)));
        for script in [
            "async function f(){return {__proto__: {}, value: await 1};}",
            "async function f(){return {get x(){return 2;}, value: await 1};}",
        ] {
            assert!(vm.eval_script(script).is_err(), "unsupported: {script}");
        }
    }

    #[test]
    fn conditional_await_selects_exactly_one_branch() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var trace='',result='';
               function take(name){trace+=name;return Promise.resolve(name);}
               async function choose(flag){
                 return flag ? await take('Y') : await take('N');
               }
               async function chooseAfterAwait(flag){
                 return (await Promise.resolve(flag)) ? await take('T') : await take('F');
               }
               choose(true).then(function(x){result+=x;});
               choose(false).then(function(x){result+=x;});
               chooseAfterAwait(true).then(function(x){result+=x;});"#,
        )
        .unwrap();
        assert_eq!(vm.global("trace"), Some(&JsValue::String("YNT".into())));
        assert_eq!(vm.global("result"), Some(&JsValue::String("YNT".into())));
        assert!(
            vm.eval_script("async function invalid(){return (await true) ? await 1 : 2;}")
                .is_err()
        );
    }

    #[test]
    fn one_sided_return_await_resumes_only_chosen_branch_across_gc() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var resolveLater,log='',yes='pending',no='pending';
               var pending=new Promise(function(resolve){resolveLater=resolve;});
               function yesArm(){log+='Y';return pending;}
               function noArm(){log+='N';return 4;}
               async function choose(flag){
                 return flag ? await yesArm() : noArm();
               }
               choose(false).then(function(x){no=x;});
               choose(true).then(function(x){yes=x;});
               log+='S';"#,
        )
        .unwrap();
        assert_eq!(vm.global("log"), Some(&JsValue::String("NYS".into())));
        assert_eq!(vm.global("no"), Some(&JsValue::Number(4.0)));
        assert_eq!(vm.global("yes"), Some(&JsValue::String("pending".into())));
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("resolveLater(8)").unwrap();
        assert_eq!(vm.global("yes"), Some(&JsValue::Number(8.0)));

        vm.eval_script(
            r#"async function chooseOther(flag){
                  return flag ? 12 : await Promise.resolve(5);
               }
               chooseOther(true).then(function(x){yes=x;});
               chooseOther(false).then(function(x){no=x;});
               async function rejected(){return true ? await Promise.reject('x') : 2;}
               rejected().catch(function(e){log+=e;});"#,
        )
        .unwrap();
        assert_eq!(vm.global("yes"), Some(&JsValue::Number(12.0)));
        assert_eq!(vm.global("no"), Some(&JsValue::Number(5.0)));
        assert_eq!(vm.global("log"), Some(&JsValue::String("NYSx".into())));
    }

    #[test]
    fn short_circuit_return_await_preserves_values_and_skips_jobs() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var calls=0,report='';
               function initial(v){calls+=1;return v;}
               function take(){calls+=100;return Promise.resolve(17);}
               async function andValue(v){return initial(v) && await take();}
               async function orValue(v){return initial(v) || await take();}
               async function nullishValue(v){return initial(v) ?? await take();}
               andValue(0).then(function(v){report+='a'+v+';';});
               andValue('go').then(function(v){report+='b'+v+';';});
               orValue('keep').then(function(v){report+='c'+v+';';});
               orValue(false).then(function(v){report+='d'+v+';';});
               nullishValue(0).then(function(v){report+='e'+v+';';});
               nullishValue(null).then(function(v){report+='f'+v+';';});
               nullishValue(undefined).then(function(v){report+='g'+v+';';});"#,
        )
        .unwrap();
        assert_eq!(
            vm.global("report"),
            Some(&JsValue::String("a0;ckeep;e0;b17;d17;f17;g17;".into()))
        );
        assert_eq!(vm.global("calls"), Some(&JsValue::Number(407.0)));
        for script in [
            "async function invalid(){return (await 1) && await 2;}",
            "async function invalid(){return true && await await 2;}",
            "async function invalid(){try{return true && await 2;}finally{}}",
            "async function invalid(){return true ? await 2 : await 3 + 1;}",
        ] {
            assert!(vm.eval_script(script).is_err(), "must reject: {script}");
        }
    }

    #[test]
    fn async_await_if_test_resumes_and_runs_following_statements() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var settle, log='', answer='waiting';
               var pending=new Promise(function(resolve){settle=resolve;});
               async function work(){
                 log+='before;';
                 if (await pending) {log+='yes;';} else {log+='no;';}
                 log+='after;';
                 return 7;
               }
               work().then(function(x){answer=x;log+='resolved;';});
               log+='sync;';"#,
        )
        .unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("before;sync;".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("settle(false)").unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("before;sync;no;after;resolved;".into()))
        );
        assert_eq!(vm.global("answer"), Some(&JsValue::Number(7.0)));
    }

    #[test]
    fn async_throw_await_rejects_after_microtask_checkpoint() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var log='',finish;
               var pending=new Promise(function(resolve){finish=resolve;});
               async function fail(){log+='start;';throw await pending;}
               fail().catch(function(value){log+='caught:'+value+';';});
               log+='sync;';"#,
        )
        .unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("start;sync;".into()))
        );
        vm.eval_script("finish('broken')").unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("start;sync;caught:broken;".into()))
        );
    }

    #[test]
    fn async_template_substitutions_preserve_prior_side_effects() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var log='',finish,result='waiting';
               var pending=new Promise(function(resolve){finish=resolve;});
               function first(){log+='first;';return 'A';}
               function second(){log+='second;';return 'C';}
               async function build(){
                 return `pre:${first()}:${await pending}:${second()}:post`;
               }
               build().then(function(value){result=value;});
               log+='sync;';"#,
        )
        .unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("first;sync;".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("finish('B')").unwrap();
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String("pre:A:B:C:post".into()))
        );
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("first;sync;second;".into()))
        );
    }

    #[test]
    fn async_if_return_branches_preserve_fallthrough_and_pending_gc() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var resolveLater,log='',yes='waiting',no='waiting';
               var pending=new Promise(function(resolve){resolveLater=resolve;});
               async function choose(flag) {
                 if(flag) {
                   log+='before-await;';
                   const data=await pending;
                   log+='resumed;';
                   return data+2;
                 }
                 log+='else-path;';
                 return 9;
               }
               choose(true).then(function(v){yes=v;});
               choose(false).then(function(v){no=v;});
               log+='sync;';"#,
        )
        .unwrap();
        assert_eq!(vm.global("no"), Some(&JsValue::Number(9.0)));
        assert_eq!(vm.global("yes"), Some(&JsValue::String("waiting".into())));
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("before-await;else-path;sync;".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("resolveLater(5)").unwrap();
        assert_eq!(vm.global("yes"), Some(&JsValue::Number(7.0)));
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String(
                "before-await;else-path;sync;resumed;".into()
            ))
        );
    }

    #[test]
    fn async_if_nested_return_and_throw_await() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var output='';
               async function nested(flag) {
                 if (flag) {
                   if (flag===1) {return await Promise.resolve(3);}
                   else {return 9;}
                 }
                 return 0;
               }
               async function both(flag) {
                 if (flag) {return await Promise.resolve(4);}
                 else {throw await Promise.resolve('bad');}
               }
               nested(1).then(function(x){output+='a'+x+';';});
               nested(2).then(function(x){output+='b'+x+';';});
               nested(0).then(function(x){output+='c'+x+';';});
               both(true).then(function(x){output+='d'+x+';';});
               both(false).catch(function(e){output+='e'+e+';';});"#,
        )
        .unwrap();
        assert_eq!(
            vm.global("output"),
            Some(&JsValue::String("b9;c0;a3;d4;ebad;".into()))
        );
        for script in [
            "async function f(){if (await true) {await 1;} return 2;}",
            "async function f(){if (true) {while (true) {await 1;}} return 2;}",
            "async function f(){while (true) {if (true) return await 1;}}",
            "async function f(){try {if (true) return await 1;} finally {}}",
        ] {
            assert!(vm.eval_script(script).is_err(), "must reject: {script}");
        }
    }

    #[test]
    fn async_multideclarator_await_preserves_order_gc_and_following_bindings() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var settle,count=0,answer='waiting';
               var pending=new Promise(function(resolve){settle=resolve;});
               function first(){count+=1;return 2;}
               function last(){count+=10;return 4;}
               async function work() {
                 const a=first(),b=await pending,c=last();
                 return a+b+c;
               }
               work().then(function(x){answer=x;});"#,
        )
        .unwrap();
        assert_eq!(vm.global("count"), Some(&JsValue::Number(1.0)));
        assert_eq!(
            vm.global("answer"),
            Some(&JsValue::String("waiting".into()))
        );
        vm.collect_garbage_with_roots(&[]).unwrap();
        vm.eval_script("settle(5)").unwrap();
        assert_eq!(vm.global("count"), Some(&JsValue::Number(11.0)));
        assert_eq!(vm.global("answer"), Some(&JsValue::Number(11.0)));
        vm.eval_script(
            r#"async function second(){
                 let a=await Promise.resolve(3),b=a+1,c=await Promise.resolve(5);
                 return a+b+c;
               }
               second().then(function(value){answer=value;});"#,
        )
        .unwrap();
        assert_eq!(vm.global("answer"), Some(&JsValue::Number(12.0)));
        assert!(
            vm.eval_script("async function invalid(){try{const a=0,b=await 2;}finally{}}")
                .is_err()
        );
    }

    #[test]
    fn pending_promise_settles_later_and_adopts_returned_promise() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var later; var log='';\
             var pending=new Promise(function(resolve){later=resolve;});\
             pending.then(function(value){return Promise.resolve(value+1);})\
                    .then(function(value){log=log+value;});",
        )
        .unwrap();
        assert_eq!(vm.global("log"), Some(&JsValue::String(String::new())));
        vm.eval_script("later(6);later(99);").unwrap();
        assert_eq!(vm.global("log"), Some(&JsValue::String("7".into())));
    }

    #[test]
    fn rejected_promise_catches_throw_and_finally_preserves_resolution() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var result='';\
             Promise.resolve(2).then(function(){throw 'bad';})\
                .catch(function(error){result=result+error;return 8;})\
                .finally(function(){result=result+'F';})\
                .then(function(value){result=result+value;});",
        )
        .unwrap();
        assert_eq!(vm.global("result"), Some(&JsValue::String("badF8".into())));
    }

    #[test]
    fn fetch_returns_promise_and_response_text_is_single_use() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var output='';\
             fetch('message.txt').then(function(response){\
                 output=output+response.ok+':'+response.status+':';\
                 var text=response.text();\
                 response.text().catch(function(error){output=output+'used;';});\
                 return text;\
             }).then(function(text){output=output+text;});",
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "message.txt");
        assert!(!vm.complete_text_request(requests[0].id, Ok("body".into())));
        assert_eq!(
            vm.global("output"),
            Some(&JsValue::String("true:200:used;body".into()))
        );
    }

    #[test]
    fn fetch_response_headers_are_case_insensitive_and_http_error_is_fulfilled() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var result='';fetch('missing.txt').then(function(r){\
             result=r.status+'|'+r.ok+'|'+r.statusText+'|'+r.redirected+'|'+\
             r.headers.get('X-REQUEST-ID')+'|'+r.headers.has('x-request-id')+'|'+\
             r.headers.get('missing')+'|'+r.headers.get('set-cookie')+'|'+r.url;\
             return r.text();}).then(function(body){result=result+'|'+body;});",
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].include_http_errors);
        assert!(!vm.complete_text_response_request(
            requests[0].id,
            Ok(TextResponse {
                text: "not found".into(),
                address: "https://site.test/missing.txt".into(),
                status: 404,
                status_text: "Not Found".into(),
                redirected: true,
                headers: vec![("x-request-id".into(), "abc".into())],
            }),
        ));
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String(
                "404|false|Not Found|true|abc|true|null|null|https://site.test/missing.txt|not found".into()
            ))
        );
    }

    #[test]
    fn constructed_headers_are_bounded_case_insensitive_and_copied() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var a = new Headers({'X-One':'first'});\
             a.append('x-one','second');\
             var b = new Headers(a);\
             a.set('x-one','changed');\
             var result=b.get('X-ONE')+'|'+a.get('x-one')+'|'+b.has('x-one');\
             a.delete('X-One');result=result+'|'+a.has('x-one');\
             var pair = new Headers([['X-Pair','array']]);\
             result=result+'|'+pair.get('x-pair');",
        )
        .unwrap();
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String(
                "first, second|changed|true|false|array".into()
            ))
        );
        assert!(
            vm.eval_script("new Headers({'bad header':'unsafe'});")
                .is_err()
        );
        assert!(
            vm.eval_script("new Headers({'X-OK':'hello\\r\\nInjected: yes'});")
                .is_err()
        );
    }

    #[test]
    fn request_init_is_filtered_before_host_dispatch_and_input_is_cloned() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var headers=new Headers({'X-Client':'one'});\
             var req=new Request('hello.txt',{method:'get',headers:headers,redirect:'error'});\
             headers.set('x-client','two');\
             var result=req.method+'|'+req.headers.get('x-client')+'|'+req.redirect;\
             fetch(req);\
             var errors='';\
             fetch('no.txt',{method:'POST'}).catch(function(e){errors=errors+'method;';});\
             fetch('no.txt',{headers:{Authorization:'bad'}})\
               .catch(function(e){errors=errors+'auth;';});\
             fetch('no.txt',{credentials:'include'})\
               .catch(function(e){errors=errors+'creds;';});\
             fetch('no.txt',{redirect:'manual'})\
               .catch(function(e){errors=errors+'redirect;';});",
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "hello.txt");
        assert_eq!(
            requests[0].request_headers,
            vec![("x-client".into(), "one".into())]
        );
        assert!(requests[0].reject_redirect);
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String("GET|one|error".into()))
        );
        assert_eq!(
            vm.global("errors"),
            Some(&JsValue::String("method;auth;creds;redirect;".into()))
        );
    }

    #[test]
    fn json_native_parse_stringify_nested_arrays_and_safe_proto() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var obj=JSON.parse('{"person":{"name":"Привет","age":29},"array":[true,null,-1.5],"__proto__":{"safe":7}}');
            var result=obj.person.name+'|'+obj.array[0]+'|'+obj.array[2]+'|'+obj.__proto__.safe;
            var again=JSON.parse(JSON.stringify(obj));
            result=result+'|'+again.person.age+'|'+again.array.length;
            var hole=[1,,3];result=result+'|'+JSON.stringify(hole);
            var undef=JSON.stringify(undefined);result=result+'|'+(undef===undefined);
            var nonfinite=JSON.stringify([0/0,1/0]);result=result+'|'+nonfinite;"#,
        ).unwrap();
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String(
                "Привет|true|-1.5|7|29|3|[1,null,3]|true|[null,null]".into()
            ))
        );
    }

    #[test]
    fn json_errors_are_catchable_and_stringify_rejects_cycles() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var errors='';\
             try{JSON.parse('{bad:1}');}catch(e){errors=errors+e.name+';';}\
             try{JSON.parse('1e');}catch(e){errors=errors+e.name+';';}\
             var cycle={};cycle.self=cycle;\
             try{JSON.stringify(cycle);}catch(e){errors=errors+e.name+';';}\
             var obj={a:1,skip:undefined};\
             errors=errors+JSON.stringify(obj);",
        )
        .unwrap();
        assert_eq!(
            vm.global("errors"),
            Some(&JsValue::String(
                "SyntaxError;SyntaxError;TypeError;{\"a\":1}".into()
            ))
        );
    }

    #[test]
    fn promise_combinators_fulfill_reject_in_input_order() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            r#"var output='';
            Promise.all([Promise.resolve(2),3,Promise.resolve(5)])
              .then(function(a){output=output+'all:'+a[0]+a[1]+a[2]+';';});
            Promise.race([Promise.resolve('first'),Promise.resolve('second')])
              .then(function(x){output=output+'race:'+x+';';});
            Promise.allSettled([Promise.resolve('good'),Promise.reject('bad')])
              .then(function(a){output=output+'settled:'+a[0].status+'/'+a[1].reason+';';});
            Promise.any([Promise.reject('err'),Promise.resolve('ok')])
              .then(function(v){output=output+'any:'+v+';';});
            Promise.any([]).catch(function(e){output=output+'empty:'+e.name+';';});
            Promise.all([Promise.resolve(1),Promise.reject('FAIL')])
              .catch(function(e){output=output+'rejected:'+e+';';});"#,
        )
        .unwrap();
        let output = vm.global("output").unwrap().to_js_string();
        for expected in [
            "all:235;",
            "race:first;",
            "settled:fulfilled/bad;",
            "any:ok;",
            "empty:AggregateError;",
            "rejected:FAIL;",
        ] {
            assert!(
                output.contains(expected),
                "missing {expected:?} in {output:?}"
            );
        }
    }

    #[test]
    fn promise_all_waits_for_pending_inputs_and_race_empty_stays_pending() {
        let mut vm = JsRuntime::new();
        vm.eval_script(
            "var done='';var later;\
             var p=new Promise(function(resolve){later=resolve;});\
             Promise.all([p,Promise.resolve(2)]).then(function(items){\
                done=done+'all:'+items[0]+items[1]+';';\
             });\
             Promise.race([]).then(function(){done=done+'unexpected;';});\
             Promise.all([]).then(function(items){done=done+'empty:'+items.length+';';});\
             Promise.race([p,Promise.resolve('fast')]).then(function(x){\
                done=done+'race:'+x+';';\
             });",
        )
        .unwrap();
        assert_eq!(
            vm.global("done"),
            Some(&JsValue::String("empty:0;race:fast;".into()))
        );
        vm.eval_script("later(9);").unwrap();
        assert_eq!(
            vm.global("done"),
            Some(&JsValue::String("empty:0;race:fast;all:92;".into()))
        );
    }

    #[test]
    fn json_parser_rejects_excessive_depth_and_large_input() {
        let mut vm = JsRuntime::new();
        let deep = "[".repeat(70) + "0" + &"]".repeat(70);
        let input = format!("JSON.parse({});", crate::json::quote(&deep));
        let error = vm.eval_script(&input).unwrap_err().to_string();
        assert!(
            error.contains("SyntaxError") || error.contains("nesting"),
            "{error}"
        );
        assert!(crate::json::parse(&" ".repeat(65_537)).is_err());
        assert_eq!(
            crate::json::parse("1e999"),
            Ok(crate::json::JsonValue::Number(f64::INFINITY))
        );
    }

    #[test]
    fn json_response_consumption_and_invalid_json_reject_as_promise() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"var result='';
            fetch('valid.json').then(function(r){
              var promise=r.json();
              r.text().catch(function(e){result=result+'used;';});
              return promise;
            }).then(function(data){result=result+data.answer+';';});
            fetch('bad.json').then(function(r){return r.json();})
              .catch(function(e){result=result+'bad:'+e.name+';';});"#,
        )
        .unwrap();
        let jobs = vm.take_text_requests();
        assert_eq!(jobs.len(), 2);
        assert!(!vm.complete_text_request(jobs[0].id, Ok("{\"answer\":42}".into())));
        assert!(!vm.complete_text_request(jobs[1].id, Ok("{bad}".into())));
        assert_eq!(
            vm.global("result"),
            Some(&JsValue::String("used;42;bad:SyntaxError;".into()))
        );
    }

    #[test]
    fn fetch_failure_rejects_and_unsupported_method_never_sends_request() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var errors='';\
             fetch('message.txt').catch(function(error){errors=errors+error.message;});\
             fetch('message.txt',{method:'POST'}).catch(function(error){\
                 errors=errors+'|'+error.message;\
             });",
        )
        .unwrap();
        let requests = vm.take_text_requests();
        assert_eq!(requests.len(), 1);
        assert!(!vm.complete_text_request(requests[0].id, Err("blocked".into())));
        assert_eq!(
            vm.global("errors"),
            Some(&JsValue::String("|Only GET is supportedblocked".into()))
        );
    }
}
