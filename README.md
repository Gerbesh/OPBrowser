# OPBrowser

[![CI](https://github.com/Gerbesh/OPBrowser/actions/workflows/ci.yml/badge.svg)](https://github.com/Gerbesh/OPBrowser/actions/workflows/ci.yml)
[![WPT static v1](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FGerbesh%2FOPBrowser%2Fmetrics%2Fwpt-static-v1-badge.json)](docs/COMPATIBILITY.md)
[![WPT positioning v1](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FGerbesh%2FOPBrowser%2Fmetrics%2Fwpt-positioning-v1-badge.json)](docs/COMPATIBILITY.md)
[![Test262 parser v1](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FGerbesh%2FOPBrowser%2Fmetrics%2Ftest262-parser-v1-badge.json)](docs/COMPATIBILITY.md)

Public repository: https://github.com/Gerbesh/OPBrowser

**Documentation:** [Published Wiki](https://github.com/Gerbesh/OPBrowser/wiki) ·
[Current status](wiki/Current-Status.md) ·
[Project plan](docs/PROJECT_PLAN.md) ·
[Code Graph](docs/GENERATED_CODE_GRAPH.md) ·
[Code Slicer](docs/GENERATED_CODE_SLICES.md) ·
[Known WPT reference divergences](docs/KNOWN_TEST_DIVERGENCES.md).

Run `target\release\op_browser.exe` on Windows for a local new tab. Enter a
domain or search phrase, open tabs with Ctrl+T, switch with Ctrl+Tab and
reopen with Ctrl+Shift+T. Ctrl+F finds text and Ctrl+D saves a bookmark.
Search uses DuckDuckGo HTML on submission. See [navigation, shortcuts and
local data](wiki/Navigation.md) and try the [interactive offline form](examples/forms/choices.html).

On 12 December 2026 the native engine matched **2,000/2,000** pinned Test262
parse expectations. The runtime samples passed **91/91** and **289/289**
with zero skips. They measure three fixed selections. See the [method and
limits](docs/COMPATIBILITY.md) before comparing the numbers with other suites.
The December WPT retest matched 197/200 static references, 198/200 with upstream
fuzzy tolerances and 56/100 positioning.

[Try HTML forms and named disclosures](wiki/Navigation.md) on the bundled
PHP route planner. The Windows transport negotiates HTTP/3 when available.
The [transport notes](wiki/Document-Source-Loading.md) show how to check the
actual response protocol.

M4.19 adds String.prototype.charAt, Array.prototype.push/pop,
and SyntaxError inheritance for malformed JSON.parse. The pinned broad
runtime v2 reaches 78/179 (43.58%) with the same 110 explicit SKIPs.
The former 91-case arithmetic/equality suite remains 82/91 (90.11%);
the two scores are separate and must not be averaged.
Two Rec.2020 tests remain counted as failures but are classified as
known reference divergences against current CSS Color 4 gamma 2.4.

`python tools/code_intelligence.py --write` regenerates the source-backed crate
graph and curated code slices; `python tools/code_intelligence.py --check`
verifies their freshness and Wiki internal links in CI. The `wiki/`
directory remains the canonical source for the
[published GitHub Wiki](https://github.com/Gerbesh/OPBrowser/wiki).
Use `python tools/publish_wiki.py --target WIKI_CHECKOUT --write` to
synchronize after documentation updates.

**G3 native memory work:** the original JS VM and native DOM now use
idle-only generation-safe mark/sweep with slot reuse. Live detached nodes,
queries, views and pending callbacks retain their native tree components;
weak page image/stylesheet/scroll caches are cleaned after reclamation.
Native sweeps wait until parsing is complete and JS roots have validated.
The stress probe exposes live/reserved native nodes and separate native
pause/failure counters alongside JS pause percentile bounds. Short synthetic
profiles do not establish the full 30-minute Windows memory gate or
representative site readiness. See [GC stress results](docs/GC_STRESS_RESULTS.md).

**R2c shrink, basis and flex shorthand:** original CSS now resolves
flex-shrink, flex-basis (auto/pixels/percentages) and common
flex shorthands such as flex:1, flex:none and flex:2 1 80px.
Flex lines shrink items by weighted base width, redistribute
deficits after min-width limits, and reflow real text and paint
at final dimensions. Shorthand/longhand CSS cascade and actual
native GDI pixels are tested. See examples/css/flex-sizing.html.
This remains row-direction-only: no align-items, column layout,
item ordering, full automatic min-content rules or Grid.

**R2b flexible row spacing and growth:** the original CSS cascade
recognizes justify-content (start/end/center/between/around/evenly)
and bounded nonnegative flex-grow factors. Each flex line computes
its available space; grown elements are re-laid out at the new
width, including internal text and decorations. Native GDI pixel
regressions verify widths, offsets, and transparent gaps.
Try examples/css/flex-distribution.html. This is deliberately
row-only: flex-shrink, flex-basis, shorthand flex, align-items,
flex-direction, full min-content and real-site fidelity remain open.

**R2a bounded Flexbox rows and gaps:** original CSS computed styles
now carry flex-wrap:wrap and length-based gap into the row formatter.
Intrinsic-width flex items wrap across rows with distinct column
and row gaps; later blocks follow the full multiline container.
Correct behavior is covered by geometry and actual Win32 GDI pixel
tests. Try examples/css/flex-wrap-cards.html.
No grow/shrink, column-direction flex, justify-content, align-items,
item ordering, full min-content rules, Grid or web-site parity yet.


**R1.2c native thumb dragging:** Mouse capture starts on a painted
vertical scrollbar thumb, continues beyond track boundaries and
ends on release, OS capture loss or navigation. Original layout
computes bounded scrollTop for nested JS/no-script pages; queued
pointer moves are coalesced while the worker is busy.
Native input and engine tests verify behavior. Try
examples/css/overflow-scrollbars.html.
Horizontal axes, reserved gutters and complex clipping remain pending.


**R1.2b visible vertical scrollbars:** Original layout-derived tracks
and proportional thumbs are painted through Win32 GDI. CSS
overflow:auto shows a track only for vertical overflow; overflow:scroll
keeps a track without overflow; hidden has none. Clicking the track
changes the scroll offset without dispatching a DOM click or opening
a link underneath it. Real GDI pixel and engine tests pass.
See examples/css/overflow-scrollbars.html for a demo.
Vertical thumb dragging is provided in R1.2c;
horizontal axes and reserved layout gutters remain unimplemented.

**R1.2a layout-clamped scrollTop readback:** after render or
reflow, real vertical scroll ranges are reconciled with JS and
native no-script offsets. Out-of-range JS assignments report
their effective clamped positions; DOM style changes and resize
update the limits. Initial parser-time JS reads before layout
are not yet synchronized. Vertical scrollbars arrive in R1.2b;
horizontal overflow-x/y remains open. VM and engine tests cover this.


**R1.1 bounded native vertical scrolling delivered:** CSS
`overflow:auto/scroll` now clips and moves descendant content
via original page-owned layout scroll offsets. JavaScript
`element.scrollTop` updates pixels and click positions; timer-only
scroll changes repaint. Native Win32 mouse wheel routes to nested
containers, chaining to the parent or original document-scroll
fallback at boundaries, including HTML pages without any VM.
GDI pixels, nested wheels and mouse hit targets are regression-tested.
Pinned WPT Static v1 remains 197/200; Positioning v1 is
**54/100** versus 53/100 previously.

This is a bounded vertical-only slice: no visible scrollbars,
horizontal overflow-x/y, full pre-layout JS scrollTop semantics or
advanced positioning. The JS garbage collector is **still missing**.

**R1.0 rendering delivered:** CSS `overflow:hidden/clip` now
clips normal-flow descendants through original CSS/layout/paint
into real GDI pixels, including nested padding-box intersections,
hyperlink regions and native click hit testing. Two Win32 bitmap
tests, one native click regression and one computed-style cascade
test prove this behavior. Existing pinned WPT Static v1 remains
197/200, Positioning v1 53/100, no new render errors.

**Historical R1.0 limit:** `overflow:scroll/auto` were parsed but
had no offset or clipping until R1.1 implemented vertical scrolling.
The original VM still has no garbage collector.

**Priority reset (11 October 2026):** P0 is rendering with
working overflow/scrolling, and a real garbage collector in the
original JS VM. No more EventTarget-only milestone streaks. See
[active roadmap](docs/PROJECT_PLAN.md) and
[GC design](docs/GC_IMPLEMENTATION.md). There is **no GC yet**;
the new heap_usage() API reports allocated arena slots.

M4.35 extends the pinned, original-source WPT DOM/Events smoke to
21/21 attempted PASS, 3 explicit SKIP (24 selected). Implemented
parser-backed document.documentElement, Event phase constants and
correct pre-dispatch stopPropagation/cancelBubble behavior.
These are narrowly selected tests, not representative readiness.

M4.34 expands original pinned WPT DOM/Events smoke to 16/16 attempted HTML files PASS, 3 SKIP, 39 unmodified synchronous callbacks. The VM now has Function.prototype.call, Event.srcElement, and correct cancelBubble reset by initEvent and after dispatch. Narrow WPT shim forwards test context and records first failures. Reproduce: cargo run -p op_engine --bin wpt_dom_probe -- target/compat-wpt. This is not broad official WPT conformance.

M4.33a-b introduces original new EventTarget() with a shared
EventTarget.prototype for native host targets and standalone JS
emitters, synchronous dispatch, capture-before-bubble, once/passive/
AbortSignal support, and cancellation results. Event listeners can
be functions or objects with handleEvent(event), with correct
listener-object receiver and identity, dynamic method replacement,
and null/undefined no-op callbacks. Ten VM and two native-paint
tests cover the new behavior. Full WebIDL/EventTarget and broad
upstream WPT conformance remain future work.

M4.32b differentiates actual layout-hit-tested native clicks
(isTrusted=true) from programmatic Element.click() (false) using
one owned event dispatch pipeline. new Event(type,{composed})
retains its light-DOM composition flag, host lifecycle/abort
events carry original trusted state, and common readonly event
flags cannot be overwritten by ordinary JS assignment. Four
VM and two native integrations pass; full WebIDL/Shadow DOM and
official broad WPT Events conformance remain future work.

M4.32a exposes original Event.composedPath() on constructed,
legacy and host-driven events: paths exist only while dispatch
runs, include actual connected ancestors/document/window and
return [] outside dispatch. Legacy cancelBubble reflects the
propagation-stop flag; returnValue cancellation also works on
native click events. Five VM and two native paint regressions pass.
Shadow DOM retargeting and full WPT Events conformance are pending.

M4.31 adds stable listener registration identities to original
Element/Document/Window/AbortSignal EventTargets, so removing and
re-adding one function during dispatch cannot invoke a stale
registration. onclick, onreadystatechange, onload and onabort
property handlers now respect registration chronology rather
than unconditionally executing last. VM and native DOM-to-pixels
regressions verify these improvements. Full WHATWG EventTarget and
upstream WPT Events conformance remain future goals.

M4.30b-d adds original DOMException objects with legacy codes,
AbortError/TimeoutError default reasons, AbortSignal.timeout (0-60s),
AbortSignal.any (bounded array-like inputs), and Request/fetch signal
support. Aborted fetch Promises reject with signal.reason; queued
requests are canceled and late HTTP completions ignored even if a
blocking WinHTTP worker has already started. Running WinHTTP I/O
is NOT physically interrupted. Tests include real delayed HTTP
and DOM repaint. WPT conformance numbers have not changed.

M4.30a adds original AbortController and AbortSignal objects, native
abort(reason), signal state/onabort, AbortSignal.abort(reason) and
throwIfAborted(), and {signal} listener cancellation for Element,
Document and Window. Aborting during dispatch synchronously removes
linked callbacks; VM and native paint tests cover cancelation from
timers. Default reason still uses a string, not DOMException;
signal.timeout/any and aborting fetch/timers are future work.
Frozen original WPT scores were not changed.

M4.29b connects Element.dispatchEvent, Element.click and native
hit-tested clicks to the complete bounded Window/Document/Element
capture-target-bubble path. Native clicks now recognize document/
window-only listeners; detached/removed elements do not reach global
targets. Five VM and two engine-native rendering tests verify this.
No Shadow DOM, AbortSignal, default browser activation or broad WPT
conformance yet. The original pinned WPT baseline is unchanged.

M4.29a extends original EventTarget to document/window with
options {capture, once, passive}, once-before-callback removal,
exception-isolating host lifecycle events, and synchronous
document/window dispatchEvent. Custom document events run through
window capture, document target and optional bubble; VM and
native DOM-to-pixels tests cover the behavior. Element event paths
do not yet reach document/window, AbortSignal is absent and
the frozen pinned WPT baseline is unchanged.

M4.28b adds Element.addEventListener options {capture, once, passive}
and matching removal capture dictionaries. One-shot callbacks are
removed before nested dispatch, passive callbacks cannot cancel
events, and non-budget callback exceptions are recorded without
silencing later listeners. The native Engine exposes bounded
event-listener diagnostics; dynamic DOM binding/timer regressions
verify native pixels. Browser-wide EventTarget, AbortSignal and
official async WPT remain incomplete; pinned WPT counts are unchanged.

M4.28a adds stopImmediatePropagation() on original native-click
and custom/legacy Event objects, with correct same-target listener
interruption and per-dispatch reset for reused custom events.
Native VM and DOM-to-pixels tests cover the feature; once/passive
and exception-isolating delivery remain future work. The pinned
upstream WPT sample and scores were not changed.

M4.27 expands original DOM selectors to bounded compound #id.class /
tag.class forms, descendant and direct-child combinators, selector
grouping and Element.matches()/closest(). Original Event(type,{bubbles,
cancelable}) and Element.dispatchEvent() now deliver synchronous custom
events through capture/target/bubble phases with cancelation and
stopPropagation; document.createEvent()/initEvent() and returnValue are
available as limited legacy compatibility. Seven new native integration
tests pass, including reentrant dispatch and delayed callbacks.
Pinned WPT DOM/Events smoke v5 now selects 15 original upstream files:
12 attempted/pass (14 test() callbacks), 3 explicit unsupported SKIPs.
This is NOT an official WPT harness or a representative DOM pass rate.

M4.26 broadens the original JavaScript parser/runtime with an initial bounded
relational 'in' operator and original DOM with limited querySelector
and querySelectorAll (simple #id, .class, tag or * selectors).
querySelectorAll returns a static NodeList, unlike live
getElementsByTagName. Programmatic element.click() dispatches through the
existing capture/target/bubbling click handlers, with bounded nested
dispatch; default browser activation/navigation is not yet implemented.
Five new native DOM/page rendering tests cover these surfaces and timers.

Pinned WPT DOM smoke v4 includes 14 manually selected files:
11 original upstream cases attempted and passed, 3 explicit SKIPs.
The executable files contain 12 original synchronous test() callbacks.
The WPT adapter remains deliberately narrow and this is NOT
representative DOM standards compatibility. The earlier 289-case
Test262 runtime selection is separate.

M4.25 extends the **manually selected** original-source WPT DOM smoke
to v3: 13 selected upstream files, 10 attempted/passed, 3 explicit SKIP.
The 10 attempted files contain 11 synchronous test() callbacks,
all accounted for by a sticky-failure multi-test shim. A failing
callback cannot be overwritten by later successes. This is NOT the
official WPT testharness or a broad DOM conformance percentage.
The original JS/DOM engine now supports Element.hasAttribute(s)
and live Document/Element.getElementsByTagName with indexed/item
access across DOM edits and timers.

M4.24 adds live Element.children (numeric indices, item, basic namedItem),
childElementCount, firstElementChild, lastElementChild and element sibling
relationships. The pinned WPT DOM smoke now attempts and passes seven
manually selected original upstream fixtures, with three explicit skips.
The narrow sync harness is not official WPT or overall DOM conformance.

M4.23 adds Node.previousSibling/nextSibling/isConnected/contains,
nodeName/tagName/ownerDocument and Text.length, plus atomic
multi-token DOMTokenList mutations and semicolon-aware CSS style
declarations (quoted strings and balanced function parentheses).
The browser now runs its first **original pinned upstream WPT DOM
source fixture**, using a deliberately limited synchronous harness
adapter: 1 attempted PASS, 3 explicitly SKIP (4 manually selected
fixtures). This is **not** an official WPT score or a representative
DOM conformance result. The old Test262 Runtime v1/v2 baselines
remain separate and unchanged.

M4.22 adds live parentNode, firstChild/lastChild and stable childNodes
collections (length/index/item), replaceChild/remove, classList token
operations and a bounded live style object (display/cssText,
setProperty/getPropertyValue/removeProperty). These operate on actual
native DOM and author CSS, even across timer callbacks and transition
from newly created JS node handles to physical NodeIds. Nine new
end-to-end page tests verify the visible results.

M4.21 adds genuine Text nodes, insertBefore/removeChild,
setAttribute/getAttribute/removeAttribute, and live id/class/style changes.
Nested detach/reattach retains JS identity and updates lookup. Author CSS
is refreshed after timer/click mutations, keeping previously loaded linked
stylesheets and color profiles. Nine new native paint tests cover the slice.

M4.20 adds the first real dynamic DOM path: document.createElement(),
Element.appendChild(), element.id, and element.textContent now mutate the
authoritative DOM tree through page-owned bounded operations, with layout,
computed style and native paint after script/timer/click execution.
document.body is available when the HTML tree-builder creates it; dynamic
JS element identity survives getElementById and event dispatch. This is
not yet a full DOM API: removeChild/insertBefore/createTextNode, general
attributes and style mutation are still missing.

Status: early engine development. OPBrowser opens external HTTP/HTTPS HTML pages,
local files and HTML data URLs from a native address bar or command-line argument.
Its own tokenizer, tree builder, DOM, text layout and display list render the page
into a Win32 window. Text hyperlinks support current-window navigation, including
relative HTTP(S) and local-file links. PNG/JPEG/GIF/BMP images load from HTTP(S),
local files and data URLs, with dimensions, transparency, alt fallback and image links.
Initial embedded, inline and external author CSS plus block/flex/float layout and first relative/absolute/fixed positioning now reach native pixels. A standalone original JavaScript lexer/parser/bytecode/VM with objects, closures, exceptions, `this`, constructors, `arguments` and initial Error objects exists, and a first bounded inline `<script>` execution path can now update
DOM text by id before paint. Bounded relative/local and same-origin
external classic scripts now use the filtered network loader and execute
at parser boundaries. A first native `click` event slice now retains JS
handlers registered by `addEventListener` or `onclick`, allowing text
changes and reflow after user interaction. M4.5 adds capture-target-bubble and
listener removal plus event cancellation state. M4.6 runs classic scripts
during DOM tree construction. M4.7 adds bounded external classic defer
(after parsing, in order) and async (concurrent source fetching,
execution at parser/end-of-load polling points). An independent event loop,
document.write and broad Web APIs are **not** implemented. M4.8 now adds
host-owned document.readyState transitions and initial-load DOMContentLoaded/
window load event delivery after the parser/defer/async boundaries.
M4.9 adds page-owned setTimeout/clearTimeout with bounded task pumping
on the engine worker, so callbacks can repaint after presentation.
M4.10 adds repeating setInterval/clearInterval and bounded FIFO queueMicrotask
checkpoints. M4.11 adds bounded opFetchText(url, callback) for filtered
post-presentation text-network work. M4.12 introduces self-hosted Promise
reactions and a GET-only fetch()/Response.text() subset. M4.13 carries
real HTTP statuses, reason phrases, redirect URL, and filtered Headers
into Response; HTTP 404/500 fulfill with ok=false. M4.14 adds a bounded
Headers constructor, Request, safe GET RequestInit headers and manual
per-hop same-origin redirect checks, including redirect:error.
M4.16 adds a 91-case pinned Test262 classic-script runtime probe and
basic Object/Array/Boolean/Number/String/isNaN/isFinite globals.
See docs/COMPATIBILITY.md for the separate **59/91 (64.84%)** narrow
runtime result, which must not be confused with full JS conformance.
M4.15 adds strict native JSON.parse/stringify, async Response.json and
bounded self-hosted Promise.all/race/allSettled/any. Complete Fetch/CORS,
credentials, streams, caching, abort and ECMAScript Promise conformance
remain pending. See docs/PROGRESS_AUDIT.md for a scoped readiness estimate.

OPBrowser is an experimental Windows 11 browser built around an original web engine.

The project intentionally does **not** embed or fork Chromium/Blink, WebKit, Gecko,
Servo, V8, SpiderMonkey, JavaScriptCore, QuickJS, or another existing browser /
JavaScript engine.

Primary goals:

- low memory and CPU overhead;
- fast startup and responsive UI;
- minimum telemetry;
- built-in content blocking / ad-block integration;
- original HTML/CSS/DOM/layout/rendering/JavaScript engine;
- modern web-platform compatibility;
- built-in browser task manager;
- intelligent tab freezing, discarding and restoration.

Primary implementation language: **Rust**.

Current rendering path:

```text
HTTP(S) URL / local path / file: URL / data:text/html URL
  -> op_net RequestFilter + source loader (WinHTTP for transport/TLS only)
  -> op_html tokenizer/tree builder
  -> op_dom
  -> op_net bounded external stylesheet subresources
  -> op_css DOM-order author rules / selector matching / cascade / computed style
  -> op_layout CSS-aware flow + inline runs
  -> op_paint styled display list
  -> op_platform_win
  -> Win32 pixels
```

First JavaScript-to-DOM demonstration:
`target\\release\\op_browser.exe examples\\js\\dom-text.html`.
This executes two classic inline scripts through the original VM and
shows the resulting DOM text in the native window.

Interactive M4.3 demo: `target\\release\\op_browser.exe examples\\js\\click.html`.
Click the green button repeatedly to run a JavaScript event listener
loaded from sibling `click.js` and update the status without navigation.

Current usage examples:

```text
target\release\op_browser.exe "https://example.com"

target\release\op_browser.exe examples\hello.html
target\release\op_browser.exe examples\css\index.html
target\release\op_browser.exe examples\navigation\index.html
target\release\op_browser.exe "file:///C:/path/to/page.html"
target\release\op_browser.exe "data:text/html,%3Ch1%3EHello%3C%2Fh1%3E"
```

The address bar accepts domains, local paths and HTTP or HTTPS URLs. Press
Ctrl+L to focus it and Enter to navigate. F5 reloads. Back and Forward
traverse the active tab's history. Each worker runs independently.
Failed loads preserve the previous page and history. Window resizing
[reflows the retained page](wiki/Page-Reflow.md) without a new fetch.
The previous CSS start page is available as [an example](examples/browser/engine-tour.html).

`examples\css\index.html` is a focused CSS fixture that loads a real external `theme.css`,
demonstrates source-order override and draws nested block boxes. Links remain blue/underlined with a hand cursor; clicking uses
the same loading/history path. The navigation example demonstrates a relative local link.

The network loader uses Windows and accepts ASCII hostnames, IPv4 and bracketed
IPv6 literals. Pass an explicit HTTP or HTTPS scheme on the command line. Documents support
UTF-8, Windows-1251, Windows-1252 and UTF-16. Encoding selection checks BOM,
transport charset and early HTML meta declarations; no declaration defaults to
strict UTF-8. The full HTML named-reference table and numeric references decode
in text and hrefs, including results containing two Unicode characters.
See [HTML text decoding](wiki/HTML-Text-Decoding.md) for exact limits. Requests
use system proxy/TLS settings, keep certificate validation enabled, follow at most
five redirects, reject HTTPS-to-HTTP redirects, and limit decompressed response bytes to 2 MiB.
Cookies and automatic authentication are disabled. No requests run until you supply
a document address. The initial native request-filter layer now runs before document,
stylesheet and image loads and supports a small Adblock-style network-rule subset,
exceptions, resource types, per-site allowlisting and counters; it does not yet ship a
public-list subscription/update UI or cosmetic filtering. See [source loading](wiki/Document-Source-Loading.md)
and [request filtering](wiki/Request-Filtering.md) for limits.
Image subrequests follow that document load on the same worker. Windows WIC performs
only raster decoding; OPBrowser owns resource policy, layout and painting. Images
share measured lines with text; GIF shows the first frame. Line layout supports
baseline alignment, wrapping, `<br>` and HTML whitespace. Initial CSS supports embedded
`<style>`, `style=""`, and bounded `<link rel="stylesheet">` from local/file/data/HTTP(S),
type/class/ID/universal selectors, attribute selectors, descendant/child/adjacent/general
sibling combinators, :root/:first-child/:last-child/:only-child/:empty/:link plus
`:is()`/`:where()`/`:not()`/`:nth-child()`/`:nth-last-child()` (including `of` filters)
and terminal `::before`/`::after`, cascade/inheritance,
`display` inline/block/none, #hex/all 148 opaque CSS named colors, legacy/modern rgb()/rgba()/hsl()/hsla(),
modern RGB/HSL/HWB and color(srgb ...)/color(srgb-linear ...) with alpha and used-value none components,
the separate `transparent` keyword,
relative/absolute font-size lengths, numeric/normal/bold font weight, inherited text-align,
real line-height geometry, italic/oblique font style, underline/line-through decoration,
white-space normal/nowrap/pre/pre-wrap/pre-line, letter/word spacing and text-transform
none/uppercase/lowercase/capitalize. Inline non-replaced elements also form real
background/padding/solid-border fragments that participate in wrapping and alignment.
Named lookup uses a compact 2,210-byte static table and allocation-free ASCII case-insensitive
binary search; source and generator are pinned.
Nested decorated inline ancestors remain visible around text, images, empty boxes and pseudos;
each wrapped line reserves all ancestor edges and paints outer backgrounds before inner ones.
CSS URL tokens preserve unquoted paths/data URLs and escaped characters; quoted url()
stays a function/string sequence. Generated content can mix text and URL images; the navigation
worker uses stylesheet-relative bases, shared image budgets/cache and retained resize resources.
DOM img padding/background/solid borders form atomic decorated boxes with edge-aware
line fitting and baseline geometry; nowrap suppresses soft image wrapping.
DOM images honor CSS width/height/min/max and box-sizing. HTML size attributes supply
defaults before author cascade; auto restores intrinsic sizing and one fixed dimension
preserves ratio. Percentage heights await containing-height propagation.
An inline before/after containing only one URL gets the same CSS sizes/decorations;
mixed content images keep intrinsic anonymous item sizing.
Block DOM/sole-URL images use intrinsic/CSS width, auto margins, precise border-box height
and adjacent vertical margin collapsing through one replaced-image geometry path.
Unavailable sole-URL images and DOM images without nonempty alt retain CSS geometry around
zero natural dimensions, without raster paint. Nonempty alt uses styled text fallback.
Author declarations retain their style/link/inline source node; the engine retains effective
external stylesheet addresses after redirects, preparing correct CSS resource bases.
`background` also supports the initial color-only shorthand subset. Inherited, case-sensitive
CSS custom properties (`--name`) now participate in the author cascade and `var(--name, fallback)`
substitution before supported value parsing, including generated `content`. `::before`/`::after`
content can concatenate quoted strings, `attr(name)`, `counter(name[, style])` and
`counters(name, separator[, style])`; initial `counter-reset`, `counter-set` and
`counter-increment` feed those values. Inherited `quotes` pairs and the four quote keywords
track document-order nesting; `<q>` receives default before/after quotation marks.
Generated content keeps inherited text styling and its own inline
background/padding/solid-border fragments. Generated `display:block` uses the same box model
as ordinary blocks, including empty decorated boxes. The block box model includes margin/padding shorthands and side longhands,
auto/negative/percentage margins, background color, independent solid/none border sides,
width/height with min/max, `box-sizing`, percentages, em/rem and CSS absolute length units.
Adjacent sibling vertical margins collapse. External CSS is merged with embedded rules in
DOM source order and retained across resize reflow. Parent/child margin collapse, definite
percentage-height propagation, broader custom-property grammar/registration and
language-aware automatic quotes, full
full HTML image-state/quirks-mode fallback semantics, relational selectors, sliced inline decoration edges,
advanced Color 4 spaces/functions,
`@import`, general media queries and CSS `url(...)` background resources are not implemented yet.
The standalone JavaScript engine foundation exists, but page script discovery/execution and DOM/Web API bindings remain unimplemented. Links receive a blue/underlined computed UA default; author CSS
controls their color and decoration through native painting. See [CSS foundation](wiki/CSS-Syntax-Foundation.md),
[CSS box model](wiki/CSS-Box-Model.md), [stylesheet loading](wiki/Stylesheet-Loading.md),
[inline layout](wiki/Inline-Layout.md) and [image loading](wiki/Image-Loading.md).

Custom-property cycles include self-references and references in unused fallbacks. An
iterative dependency graph resolves long chains; empty values remain valid. Substitution
is bounded to 16,384 tokens/256 KiB per value, 2 MiB retained custom values per element/pseudo
and 64 nested fallback levels. Over-budget values become invalid and permit consumer fallbacks.
Invalid computed var() winners keep their cascade priority and become unset for supported
properties; they cannot reveal older declarations. Malformed var() syntax is rejected earlier.
`:is()`/`:where()` discard invalid argument branches and keep supported selectors;
`:not()` and nth `of` lists remain strict. Nth filters count matching element siblings
once in either direction and add the maximum filter specificity. An+B parsing preserves
token sign/whitespace rules; functional selector nesting is limited to 64 levels.
Empty generated and ordinary inline boxes reserve padding/border edges and paint decorations
without creating text glyphs; wrapping, nowrap and alignment use the same line formatter.
Typed structural selectors first/last/only-of-type and nth-of-type/nth-last-of-type count
same-tag siblings, ignoring intervening other element types and text.

Product architecture is also moving earlier instead of waiting for a giant M5 rewrite.
`op_browser_core` now contains the UI-independent tab/lifecycle/discard-policy model,
including active/background/throttled/frozen/discarded/restoring states and protected-tab
rules. The visible Win32 product is still single-tab; native tab UI, renderer processes and
actual memory-pressure teardown/restoration are the next integration steps.

Compatibility measurement has started with a project-owned baseline command plus an
optional parse-only Test262 probe. These are regression/parse measurements, not invented
WPT percentages. See [compatibility measurement](docs/COMPATIBILITY.md).

See:

- [Project plan](docs/PROJECT_PLAN.md)
- [Requirements](docs/REQUIREMENTS.md)
- [Compatibility measurement](docs/COMPATIBILITY.md)
- [Code graph](docs/CODE_GRAPH.md)
- [Code slices](docs/CODE_SLICES.md)
- [Development log](docs/DEV_LOG.md)
- [Local wiki source](wiki/Home.md)
- [Language/platform ADR](docs/ADR-0001-language-and-platform.md)
- [Browser/renderer process ADR](docs/ADR-0002-process-model.md)
- [Windows text-shaping ADR](docs/ADR-0003-text-shaping.md)

The HTML named-reference data is derived from WHATWG and incorporated under
BSD-3-Clause; see [the third-party notice](third_party/WHATWG-HTML-LICENSE.txt).
Include this notice when distributing browser binaries.
