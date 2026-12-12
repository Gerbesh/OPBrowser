# OPBrowser: active project plan

## 12 December 2026 - Native tabbed browsing

- The Windows executable opens a local [new tab](../wiki/Navigation.md) with a combined address and search field. The window supports independent tab workers and history, restoring a recent destination, shortcuts, local bookmarks, in-page find and a draggable document scrollbar. The original [engine tour](../examples/browser/engine-tour.html) remains available.
- Single-choice dropdowns now paint one label, accept mouse and keyboard input, expose live JS reads and participate in validation and form submission. CSS sizing uses the resolved content box for a positioned control. The [real-web retest](REAL_WEB_BASELINE.md) includes the DuckDuckGo results page that exposed the expanded option list.
- Next work includes interrupting outstanding loads, limiting resources retained by background documents, matching across text runs, listboxes and programmatic selection. The outstanding JavaScript and layout gaps still affect public sites.

## 12 December 2026 - Form controls and CSS reference coverage

- The [boat trip example](../examples/forms/choices.html) exercises radio groups, checkboxes, label clicks, keyboard selection and missing required values. Next steps include the other validity states, reset, indeterminate controls and broader form styling.
- Static WPT improved from 194/200 to 197/200 exact and positioning from 39/100 to 56/100. Case selection was unchanged. Work remains on color, bidirectional and vertical layout, fonts, multicolumn layout and viewport sticky updates. [Compatibility notes](COMPATIBILITY.md) describe scope.

## 12 December 2026 - Interactive server pages and transport latency

- Shipped same-origin HTML form submission, named disclosure groups, a local [PHP demonstration](../examples/php/routes/index.php) and a native verifier. Remaining work includes constraint validation, live selection edits, multipart forms, upload UI, default summaries and queued toggle notifications.
- Added WinHTTP negotiation for HTTP/3 over QUIC with HTTP/2 and HTTP/1.x fallback. Track receipt of headers, body completion and negotiated protocol. Reuse up to four sessions, bound handshake waiting and remember recent TCP fallback for a minute per worker.
- The [performance and public page retest](REAL_WEB_BASELINE.md) separates local performance from public response variance. Large resource batches still block navigation. Investigate concurrent scheduling within existing resource limits.
- Current WPT totals are 194/200 static and 39/100 positioning in both builds tested today. Earlier milestone counts are historical. The three Test262 selections remain green.

## 12 December 2026 - Keep all pinned JavaScript selections green

- Completed all 2,000 parse expectations and both runtime selections (91 and 289 files). CI checks for regressions and missing inputs. Keep the manifests frozen and expand with separate samples.
- Next work includes actual loading of attributed modules, wider suspension support, arbitrary precision integers and running both strictness modes where Test262 requires them. The current [results](COMPATIBILITY.md) measure one mode per file.

## 12 December 2026 - JavaScript compatibility and module execution

- The [departures board](../examples/js/departures/index.html) now exercises a live module namespace, startup dynamic import, class state, collection iteration and interactive DOM repaint. The [JavaScript guide](../wiki/JavaScript-Engine.md) describes the supported features and limits.
- On the same pinned Test262 selections as `11b3991`, parse expectations increased from 714 to 1,652 of 1,983. The small runtime suite rose from 85 to 91 of 91. The extended suite rose from 97 to 178 of 179 attempted cases. It skipped 110 other entries. This does not measure overall ECMAScript conformance.
- All five captured MDN modules compile. Work remains on long-running initialization and missing DOM interfaces. On YouTube the previous WeakMap error is gone. Track skipped scripts and discover why the initial document still shows placeholders. See the [site retest](REAL_WEB_BASELINE.md).
- Next language work includes full realm isolation and prototype fallback, full UTF-16 handling in keys, host interfaces and JSON parsing, strict-mode coverage, arbitrary-precision integers and more complete module scheduling. Preserve page resource limits while profiling expensive bootstrap scripts.

## 12 December 2026 - Responsive article illustrations

Static inline SVGs can now size an article's image container even when no SVG pixels were produced. This restores the visible part of an absolutely positioned illustration under nested overflow clips. The [live retest](REAL_WEB_BASELINE.md) showed Pikabu's first illustration on three of four loads. Diagnose the occasional missing image separately from layout. Habr also showed a story image in the taller viewport.

The subsequent JavaScript pass above addresses WeakMap and the MDN syntax failures. Image load diagnostics remain open. Reddit still returned HTTP 403 before parsing.

## 12 December 2026 - Static JavaScript modules

[Morning field log](../examples/js/modules/index.html) loads an external entry and an inline entry sharing a live counter. Both run after parsing, in order with deferred classic scripts. The page loader checks script types, same-origin redirects, MIME and shared budgets. The JavaScript compiler also supports short-circuit logical assignment to names and properties.

The [MDN retest](REAL_WEB_BASELINE.md) reached five module parsers but none of those entries executed. Computed property names, additional regular expression syntax, class fields and dynamic imports need more work. This initial subset excludes cyclic graphs, async module entries, namespace imports, import maps and top-level await.

## 12 December 2026 - Animation frame callbacks and mouse events

The page VM handles `requestAnimationFrame`, `cancelAnimationFrame` and script-created `MouseEvent` instances. The frame queue shares existing timer limits and uses a nominal 60 Hz interval. Added bounded array search, extraction, in-place editing and argument forwarding for client initialization. The [live report](REAL_WEB_BASELINE.md) tracks YouTube's remaining startup failures. A compositor signal and full native pointer event integration remain open.

## 12 December 2026 - Image request priority

Pikabu's first explicitly high-priority story image was behind twelve earlier sources in a captured response. Order the eligible images by the author's `fetchpriority` hint before spending the eight available requests. Keep masks, backgrounds and generated images at normal priority. The [live comparison](REAL_WEB_BASELINE.md) still shows a missing post image. Request order alone does not establish visibility.

## 12 December 2026 - WebP image delivery

Pikabu supplied WebP in four of the first eight image requests on a captured page. OPBrowser can decode the first frame through the Microsoft WIC WebP codec when installed. The [image pipeline](../wiki/Image-Loading.md) keeps the existing transfer and pixel limits. Arbitrary `data-src` attributes still require page code to select an image and external SVG sprites remain unsupported.

## 12 December 2026 - Search icons and keyboard menus

The [field index](../examples/css/declarative-controls.html) demonstrates a component with scoped CSS and a keyboard-operated menu. A static, slot-free subset of open declarative templates now renders controls and path/circle icons. A panel inside a static flex item uses the positioned ancestor after final flex sizing. The [live retest](REAL_WEB_BASELINE.md) shows the MDN search icon at desktop and compact widths, a fully visible three-column panel and focus on its first link.

MDN's search dialog and compact menu logic still require unsupported scripts. Slot projection, JavaScript shadow roots, event retargeting and directly positioned children of the flex container remain open. Next investigate module startup and remaining feed bootstrap errors without weakening the origin or script limits.

## 12 December 2026 - Document response timing

Page scripts can read `performance.timing.navigationStart`, `responseStart` and `responseEnd`. The latter two use receipt of the final document headers and completion of the body read. WinHTTP does not supply the exact first-byte instant here. The [live retest](REAL_WEB_BASELINE.md) found one fewer YouTube script failure and no visible video feed. Continue with the remaining script errors and the limits that affect client startup. Reddit refused both public URLs before rendering.

## 12 December 2026 - Article feeds in flex containers

A flex item now includes its floating columns when computing the height of its contents. Percentage columns use the containing block width. Collapsed filters inside nested flex and inline boxes keep their clips when the boxes move. This restores the Pikabu feed and prevents hidden filter labels from covering Habr articles.

Pages split into small CSS bundles can use up to 48 distinct requests across 64 active links. The unique sheet budget remains 2 MiB. Duplicate link copies have a separate 2 MiB limit. More loaded rules increase CPU and memory cost. See the [public comparison](REAL_WEB_BASELINE.md). Media, script hydration and complete interactions remain open.

## 12 December 2026 - Responsive navigation in CSS Grid

Block grids with explicit columns and automatic rows now place MDN's logo and desktop links in one row. The compact navigation button stays beside the logo, clear of the breadcrumbs. [Shoreline](../examples/css/grid-navigation.html) exercises the same layout primitives offline. Links in a nested flex menu retain their DOM targets when the grid moves or resizes.

The [public comparison](REAL_WEB_BASELINE.md) covers initial rendering at several widths. Next, check the missing custom search control and the behavior of navigation when opened. Explicit row tracks, arbitrary line placement, complex spanning items, subgrid and inline-grid remain open.

## 12 December 2026 - Navigation icons and link decorations

The [vector icon example](../examples/css/vector-icons.html) exercises inline SVG paths, generated separators and link arrows. OPBrowser rasterizes these with its own code. Repeated paths with the same paint share pixels. A failed mask leaves the declared space transparent. Clicks on generated images now use their final painted bounds and DOM owner, fixing navigation from the [image-only link](../examples/css/generated-images.html).

The [public page comparison](REAL_WEB_BASELINE.md) shows separate breadcrumbs and eight visible external-link icons on MDN, plus the GitHub logo, menu markers and feed icons. Next, isolate the MDN header's grid placement and check mixed text and icon widths on narrow screens. SVG transforms, symbol references, live changes to SVG paint and general CSS masking remain open.

## 12 December 2026 - Nested menus and hidden navigation

Nested flex navigation now measures item typography, gaps and box edges through ordinary wrappers. The [responsive example](../examples/css/media-queries.html) no longer needs a fixed navigation width. HTML hidden content stays out of normal rendering unless overridden by author display rules. Offscreen skip links can use calculated offsets and remain reachable by keyboard.

In [Release runs](REAL_WEB_BASELINE.md) the GitHub session notices no longer occupy space. Both main menus have separated labels, including the MDN Blog link. Remaining defects include merged MDN breadcrumb text, blue blocks at external links, incomplete graphics and mixed-content intrinsic sizing. Verify the source of each artifact before changing rendering.

## 12 December 2026 - Share inherited CSS variables

Elements and pseudos reuse an immutable set of resolved custom properties unless a local declaration changes their scope. The [memory comparison](REAL_WEB_BASELINE.md) measured GitHub Explore at 651.3 to 56.1 MiB peak process working set and MDN at 102.6 to 39.6 MiB in independent Release runs. The local stress page and MDN retained identical pixels. Live GitHub feed content varied. A page with many distinct overrides still creates many maps.

## 12 December 2026 - Late navigation stylesheets

The earlier loader allowed 20 distinct stylesheet requests across 32 nodes. The per-sheet cap, 2 MiB unique text budget and ten-second discovery guard remain in place. A rejected oversized sheet leaves the remaining text budget available.

The [Release comparison](REAL_WEB_BASELINE.md) now shows the GitHub Explore feed and sidebar. The MDN article starts higher, but its final menu entry wraps vertically. Next isolate missing spacing and intrinsic widths in nested navigation, plus unexpectedly visible session and skip-link messages. External images, script behavior and full-site compatibility remain unverified.

## 12 December 2026 - Responsive CSS on screen

Implemented comparisons and two-sided ranges, initial em/rem units, bounded length arithmetic, orientation and desktop media features. Inline and cached linked stylesheets and their color profiles respond to a viewport change. The [offline example](../examples/css/media-queries.html) switches at 768 CSS pixels.

With the original eight-request limit, unsupported media diagnostics fell from 357 to zero on GitHub Explore and from 19 to zero on MDN. The two viewports stayed visually unchanged. The [public comparison](REAL_WEB_BASELINE.md) separates query coverage from stylesheet availability. OS preference changes, JavaScript media lists, general CSS math and image changes on resize remain open.

## 12 December 2026 - Automatic flex item minimums (R2d partial)

The CSS cascade distinguishes automatic minimums from explicit zero. Non-scrollable row items use measured content widths and columns reuse natural block heights. The line builder considers these minimums when wrapping, then distributes flexible space from the original bases and freezes constrained items. See the [local example](../examples/css/flex-minimums.html).

The [four-site Release comparison](REAL_WEB_BASELINE.md) found no confirmed visual improvement on live pages. GitHub Explore still shows an expanded menu. Its diagnostics include 357 unsupported media conditions. Reproduce the relevant conditions in isolated fixtures before drawing conclusions about the menu. Intrinsic sizes of complex nested items, aspect ratio transfer, complete line breaking and redistribution after maximum constraints remain open.

## 12 December 2026 - Percentage gaps and flex height constraints (R2d partial)

The cascade keeps percentages until layout can resolve each gap against its own content dimension. Columns and rows now use min/max-height bounds during flex sizing and alignment. The [column fixture](../examples/css/flex-columns.html) shows an auto-height column with a minimum and a wrapped column with mixed percentage and pixel gaps.

Automatic minimum sizes of individual flex items, complex nested intrinsic sizing, vertical writing modes and positioned stacking order remain open. No live-site compatibility claim.

## 12 December 2026 - First and last flex baselines (R2d partial)

Row flex items can share their first or last line baseline with `align-items` and `align-self`. Each flex line reserves room above and below each group after width reflow. Nested flex boxes export placed baselines. Preferred widths now account for forced text breaks and direct inline flex children. The [offline example](../examples/css/flex-baselines.html) compares both choices.

Column items use inline edge fallback in horizontal writing mode. Baseline content distribution, vertical writing, percentage gaps and full automatic sizing remain open. No live-site comparison was run.

## 12 December 2026 - Flex columns and independent gaps (R2d partial)

The shared flex algorithm now handles `column` and `column-reverse` in horizontal writing mode. It sizes and wraps items by height, resolves cross-axis width and RTL placement, and applies `row-gap` and `column-gap` independently. The [offline example](../examples/css/flex-columns.html) covers automatic margins, reversed placement and wrapping. Tests cover cascade, geometry, text reflow, nested columns and Windows pixels.

Remaining work includes automatic minimum sizes, min/max-only container sizing, baseline alignment, percentage gaps, vertical writing modes and positioned stacking order. Live-site rendering has not been assessed for this change.

## 14 November 2026: flex row main-axis auto margins

Row flex items treat horizontal auto margins as zero during sizing and distribute positive remaining line space among them after flexing, before `justify-content`. Physical left/right margins account for RTL and row-reverse; each wrapped line is independent. Geometry and native pixel tests cover multiple margins, growth, overflow and reversed directions. Flex columns, baseline, positioned stacking order and full flex sizing remain incomplete; real-site compatibility remains unverified.


## 14 November 2026: row-reverse and RTL flex main axis

Row flex layout now supports `flex-direction:row-reverse` and direction-aware row placement, including RTL, stable item order, wrapping and distinct `justify-content` flex-relative, inline-start/end and physical left/right values. CSS, geometry and Windows pixel tests cover these combinations. Flex columns, main-axis auto margins, positioned stacking order, baseline alignment, vertical writing modes and full flex sizing remain incomplete; real-site visual compatibility remains unverified.


## 14 November 2026: flex item order (R2d partial)

CSS `order` now sorts row flex items stably before line breaking; equal values retain flattened tree order and anonymous text items use zero. The original DOM order remains unchanged. CSS cascade, negative/equal values, wrapping, anonymous items, JS-visible DOM order and Windows pixels are tested. Positioned stacking-context order, column direction, baseline alignment, min/max-only container cross sizing and full flex sizing remain incomplete; no real-page visual acceptance is claimed.


## 14 November 2026: reverse flex row wrapping (R2d partial)

`flex-wrap:wrap-reverse` now lays row flex lines from the cross-end while preserving item order within each line. Cross-axis flex-start/end, logical start/end, auto margins, line distribution and natural or definite container height use the reversed direction; CSS cascade, geometry and Windows pixels are tested. Baseline, vertical writing modes, flex columns/order, min/max-only container cross sizing and full min-content sizing remain incomplete. Real-page visual compatibility remains unverified.


## 14 November 2026: wrapped Flexbox line distribution (R2d partial)

`align-content` now positions or stretches wrapped row lines inside a definite-height flex container, including start/end/center, space-between/around/evenly, row gaps, overflow fallback and item stretch after line sizing. Main-axis flexing is resolved before cross-size distribution. CSS cascade, line geometry and original Windows pixels are tested. Baseline alignment, wrap-reverse, vertical writing modes, sizing based only on min/max-height, column direction, ordering and full min-content sizing remain incomplete. No real-site visual acceptance is claimed.


## 14 November 2026: Flexbox cross-axis alignment (R2d partial)

Row flex layout now handles `align-items` and `align-self` start/end/center/stretch, per-item overrides and cross-axis auto margins. Stretch reflows auto-height elements with the flexed width and accounts for margins, padding, borders, box sizing and height constraints. Single nowrap rows use a definite container content height; wrapped rows use their own natural heights. CSS cascade, wrapped geometry, box constraints and native Windows pixels are tested. Baseline alignment, `align-content`, distributed wrapped lines in a definite height, column direction, ordering and full automatic min-content sizing remain open; no real-page visual comparison was possible in the name-resolution failure documented below.


## 14 November 2026: document-load performance clock

For loaded documents, the engine now pairs a monotonic instant and wall-clock value immediately before document loading and passes them into the page VM. `performance.now()` includes the document fetch and `performance.timeOrigin` reflects that load boundary; reloading starts a new clock. A delayed local HTTP response and reload are tested end to end. In-memory pages still use VM-creation time, and this is not complete navigation timing: responseStart and other network milestones remain unavailable. WinHTTP receive notifications do not establish the exact first-byte time. No live-site improvement is claimed.


## 14 November 2026: bounded native Array.sort

Implemented stable in-place `Array.prototype.sort` using bounded merge sort and the original VM comparator dispatch. Own indexed values are collected at the initial length, `undefined` values precede holes, comparator exceptions propagate, and default ordering compares UTF-16 string units. This remains an array-only subset: inherited indices, generic receivers, full property descriptor semantics and ECMAScript object-to-primitive coercion are incomplete. No new live-site compatibility claim has been measured. Next: navigation timing, object coercion and remaining site bootstrap diagnostics.


## 30 October 2026: first-party Array.map/filter from real YouTube blocker progression

Added bounded native `Array.prototype.map` and `Array.prototype.filter` in `op_js` via the existing VM callback/call-depth mechanism. Both snapshot the initial length, visit existing indexed own slots, pass value/index/original array and optional `thisArg`, propagate callback throws, and return genuine new arrays; map preserves holes, filter compacts accepted values. Reuse the 4096-element array budget and reject non-callable callbacks or non-array receivers. These are intentionally own-array subsets: inherited numeric properties, generic array-likes, species and proxies are unsupported. Dedicated regression tests cover holes, indices, source identity, callback mutation, errors and non-constructibility.

Original Release YouTube with opt-in sanitized diagnostics: before this change member `map` failed; with map it advanced to `filter`; with both it advanced to `sort`. All three focused passes retained 13 initial scripts executed, 3 failed, 27 skipped, and `no_text_rendered`. Other observed failures include `performance.timing.responseStart` and a prototype access. No improvement in visible page content is claimed. Next: an actual bounded stable `Array.prototype.sort`, real navigation timing data, missing interface prototypes, DOM/CSS fidelity and script trust/type policy; do not emulate success by stubbing APIs.

## 26 October 2026: first-party Canvas 2D to native pixels

Implemented a real bounded Canvas 2D backing store in `op_js`, not a no-op: `getContext('2d')`, stable context identity, `fillStyle` limited to `#rrggbb` and several named colors, `fillRect`, `clearRect`, reflected intrinsic `canvas.width`/`canvas.height` with surface reset, and invalid-dimension rejection. At most eight live contexts, each <=1024 on each axis and <=262144 pixels. Premultiplied BGRA surfaces flow into original `op_image::RasterImage`, `op_layout`'s native replaced-image branch for canvas, and `op_paint` pixels; timers now request repaint on canvas changes even without DOM mutations. VM, engine-to-paint and timed redraw tests pass.

Release `artifacts/live_web/youtube-canvas-2d-after-2026-10-26/` shows YouTube progressed from missing `getContext` to a non-callable `map` member, with other TypeErrors (`performance.timing.responseStart`, another prototype) unchanged, still 13 initial executed / 3 failed / 27 skipped and no visible text. Reddit stays textless. Full 20-site after Canvas is `artifacts/live_web/all-canvas-2d-after-2026-10-26/`; Pikabu has a separate HTTP receive timeout (WinHTTP OS 12002, 12s) on that pass and a focused repeat, not proof of browser code regression. The other broad site outcomes match the previous original Release sweep. Next: full Canvas API (paths, font, transforms, image data), Array.prototype.map, real navigation timing, JS module/external trust handling. No page is visually certified.

## P0 YouTube DOM interface prototypes and Reddit content triage (26 October 2026)

Fresh native opt-in diagnostics before edits showed YouTube's initial TypeErrors on `performance.timing.responseStart`, `Element.prototype`, and `CustomEvent.prototype`; Reddit parsed to an empty visible body (0 body-text characters, 0 image elements, 1 script executed, 0 JS errors). Added first-party Element.prototype inheriting EventTarget.prototype, Event.prototype, and CustomEvent.prototype inheriting Event.prototype, with original dispatchable CustomEvent including `detail` and standard event flags. `Element` cannot be constructed directly, `CustomEvent` requires new; real DOM elements now inherit Element.prototype. First-party native unit tests verify identity, instanceof, cancellation, custom detail, listener dispatch and invalid construction.

Release YouTube recheck now progresses from Element.prototype to absent canvas `getContext` while other failures remain (`responseStart` and an additional prototype access). YouTube is still no_text_rendered; Reddit remains blank_viewport with no body text. 20-site post-fix diagnostic outcomes are unchanged: 4 rendered_unverified, 8 rendered_with_js_errors and 8 blank/textless/navigation/timeout. Next priority: actual first-party canvas rendering, standards-grounded navigation timing, remaining module/external script execution and HTML content diagnostics. Do not synthesize page text, spoof server responses or relax origin rules silently.

## 26 October: globalThis and console blockers

Completed: reran the complete 20-URL native Release test list before and after implementing two observed JS blockers. globalThis now resolves to the same first-party Window object through normal global-property lookup, preserving lexical shadowing. console.log/info/warn/error/debug now produce real, bounded page-local diagnostic records (64 messages, at most 2048 UTF-8 bytes each) without printing web contents to stderr. Native unit tests cover Window identity, global writes, shadowing, logging, non-constructibility and record limits.

Notion improved from 2 initial scripts executed/6 failed to 3/5. MDN moved from a missing console error to rendered_unverified. Pikabu remains 16 executed/0 failed/18 skipped. In the repeated full 20-site sweep, 4 are rendered_unverified, 8 render with JS errors and 8 remain blank, textless, blocked by navigation, or timed out. None is verified fully functional or visually accurate.

Next blockers: Notion unsupported syntax, Google eval/lookahead, YouTube nullish bootstrap and missing body text, Reddit/TikTok/X empty viewports and script-origin/type/limit policy. Preserve privacy/adblock constraints and do not count a pixel sample or absent exceptions as complete site support.

## P0 original XHR and global Window blocking fixes (26 October 2026)

Completed: existing native same-origin GET worker wired to XMLHttpRequest façade, onload/error/abort/readyState callbacks, status/headers/body including actual HTTP 404 verified into native glyph paint. Global classic-script identifier lookup reads fresh Window properties (`window.s; s.type`); top-level `var` mirrors to Window and preserves lexical let/const separation. Real parser DOM exposes parentElement and single top-level window schedules postMessage message events via original timers with origin checks and bounded JSON-safe data cloning. Live Pikabu moved 10/6 -> 11/5 -> 12/4 -> 16/0 executed/failed; 18 scripts still skipped. Do not declare site usable from zero JS errors alone.

Next priorities: investigate 11 count-limited script candidates and 5 unsupported type scripts against actual content and script trust policy, then inspect visual text/shaping/layout; missing cross-origin script support must not silently override adblock/privacy goals. Canary cap=24 yielded 17 executed / 7 URL resolution failures (same-origin external scripts) and was reverted. The current safe cap stays 16. Extend XHR only when native transport implements safe POST/body/timeout, and postMessage when actual frame isolation and full structured clone are available.

## P0 measured Date -> concat -> XHR follow-up (26 October 2026)

From original native Pikabu failure `Date is not defined`, implemented independent epoch/Gregorian Date primitives, JS Date constructor and static/instance methods. Isolated live Release results exposed Date.setMilliseconds, then concat, both implemented with native VM tests; current next actual failure is XMLHttpRequest is not defined, with five repeated undefined s references. Original Pikabu counts remain 10 executed / 6 failed. Prioritize correct XMLHttpRequest networking, same-origin/CORS/event loop and readyState behavior via first-party op_net and op_engine rather than an empty API shim. Do not use Chromium, WebView, other JS runtimes, or fake network results.

Deliberate limitations before full Date compliance: UTC approximation for local Date methods and multi-argument construction, strict ISO parsing subset only, no complete locale/time-zone offsets; Array.concat own sparse-index implementation lacks generic receivers and species semantics. Full validation requires independent test262/WPT additions after API vertical slices. Every live-site result is unverified visually.

## P0 error-driven native DOM and cookie checkpoint (26 October 2026)

Original real Pikabu failures for appendChild, append and indexOf traced to missing real document.head, then absent Element.append, then absent document.cookie. Native document.head now points at the tree-builder's actual HTML head, Element.append uses existing original node and text creation/move operations, and document.cookie exposes empty JS cookie state and bounded same-document name/value updates. HTTP transport intentionally strips Set-Cookie and never sends Cookie; this is not full cookie persistence, scope, expiry or domain semantics. An opt-in bounded last-nullish-member/call diagnostic keeps sanitized names only and says the observations may not be causal. Pikabu initial scripts progressed 8 executed / 8 failed -> 9/7 after head -> 10/6 after append, and cookie moved the next failure to the previously absent Date global (10/6), with five downstream s references. The page is not functionally accepted. Next: implement a standards-shaped bounded Date subset and investigate global s only if grounded by continued failures; do not fake missing data.

## P0 direct Pikabu syntax/call-stack error corrections (26 October 2026)

Continued from the measured 7 executed / 9 failed native Pikabu baseline. Native op_js now lexes `...` for bounded object literal spread (own enumerable string/symbol properties; array/string sources), supports simple identifier array patterns in variable declarations including for-loop initializers, registers `window.self`, implements GC-traced Function.prototype.bind with call, constructor and partial arguments, and adds bounded Array.prototype.forEach with callback/thisArg/sparse indices/initial length. New script frontier is 8 executed / 8 failed; parser syntax failures cleared, site remains visually incorrect. Next actual failing sites are DOM access on null (appendChild/append/indexOf) and downstream undefined `s` globals, rather than blindly creating placeholders. Follow with live JS execution diagnostics and structural DOM assertions before changing site-specific paths.

Safety/performance limits: original JS stack frame growth caused a reproducible overflow at the former recursion budget 64; reduce bounded call depth to 32, verified by the isolated regression and full workspace tests. Document and revisit stack size before expanding recursion again. Spread copy timing currently differs from spec under later source mutation, destructuring lacks iterable protocol, forEach lacks generic array-like receiver behavior, and global Function constructor is not installed; do not certify Test262/real-site conformance for these subsets.

## P0 test-first public-site JS triage (26 October 2026)

Reran the complete anonymous 20-site native Release manifest before implementation. Measured Pikabu's unsupported plain function default initializer (`attrs = {}`) and unavailable `includes` member; added original parser per-call default-assignment lowering and VM Array.prototype.includes with SameValueZero (including NaN and array holes) and bounded fromIndex. After Release rebuild, Pikabu initial executed/failed scripts improved 5/11 to 7/9, without a verified functional viewport. Targeted unit tests pass. Follow-up priorities from actual remaining failures: object spread and destructuring parsing, missing DOM append target, missing sites' JavaScript/Web APIs, script budget and YouTube/Reddit first-viewport completeness. This is a limited subset: no destructuring or arrow defaults, accurate Function.length for defaults, or generic array-like Array.prototype.includes yet; dynamic site responses preclude pixel/performance claims.

## P0 first-party textarea wheel and clickable scrollbar track (24 October 2026)

Extended the original Engine::scroll_at Win32 wheel pipeline to prioritize a visible textarea under the pointer before CSS overflow and page scrolling. Native textarea wheel deltas move its measured visual-row viewport without altering caret/selection, independently of focus; at either end unused wheel input chains to ordinary nested/page scrolling. PreparedDocument now persists bounded per-node textarea_scroll_starts through blur and repaint, while TextEditor.manual_scroll_caret holds a user-scrolled viewport until native keyboard editing or a changed JS selection/value again reveals the caret. A first-party original PaintCommand overlay draws a bounded scrollbar track/thumb only when textarea visual rows overflow, and native track clicks jump to the chosen visual position without dispatching an underlying DOM click. Layout clamps stale visual starts after the textarea content shrinks. Unit, native DOM and rendering regressions cover wheel in focused/unfocused controls, edge chaining, thumb geometry, click precedence, glyph repaint and edit recovery. Limits: thumb dragging is not yet supported; coarse wheel detents map to whole visual rows, no touch gestures, full CSS padding/alignment, IME/bidi/grapheme-aware caret or Up/Down visual-row keyboard navigation. Existing CSS scrollTop and DOM values are unchanged.

## P0 shared visual-line soft wrapping in native textarea (24 October 2026)

Added first-party op_layout::TextareaVisualLine {start,end} and textarea_visual_lines over a bounded 4096-Unicode-scalar source. It splits explicit newline rows and soft-wraps measured text to the CSS-sized control width, preferring internal word spaces when available. No UTF-8 scalar is split; empty/trailing-newline rows, glyphs wider than the viewport and small controls have deterministic row ranges. Context::textarea_atomic uses the shared visual rows for painted glyphs and fixed viewport height; TextEditor scroll_start for textarea now indexes *visual* rather than logical newline rows. Engine::render reuses identical font measurements/row mapping to reveal the focused caret, paint wrapped selection fragments and position the caret; text_caret_at also maps mouse press/drag coordinates through the visible visual row back to live UTF-16 DOM selection. JS text values, native Unicode editing, Undo/Redo and clipboard are not rewritten. Targeted and full Rust/Win32 smoke tests pass. Incomplete: grapheme/bidi shaping, author font-weight-specific width reconciliation, partial-glyph clipping, exact CSS padding, IME, browser scrollbar/wheel UX and vertical Up/Down caret navigation; wrapping is a measured character/space-first implementation, not comprehensive CSS line breaking.

## P0 atomic textarea explicit-line viewport and CSS box geometry (24 October 2026)

Replaced the provisional textarea glyph stream and synthetic per-line nonbreaking-space padding with original op_layout::flow::Context::textarea_atomic. It creates one bounded first-party inline atomic box with HTML cols (default 20, maximum 160) and rows (default 2, maximum 100), CSS width/height/min/max and content-/border-box semantics. Each explicitly separated line paints only the Unicode-safe prefix that fits the content width and only rows that fit the fixed height; blank textareas still have one full hit area, and following inline text stays in the surrounding flow. Native TextEditor::scroll_start represents first visible explicit newline row for textarea (it remains a Unicode scalar start for input). Engine::render adjusts the row viewport after computing actual CSS hit dimensions, while mouse caret positioning, selected fragment Y placement and focus caret subtract/add the same row offset. Full DOM value, JS selection, clipboard and undo/redo remain untruncated. Original layout and JS click/insertion regression tests verify multi-line scrolling and Unicode. **Soft wrapping is not yet implemented**: it needs a shared visual-line map for native layout, caret, selection and drag. Wheel/touch scrollbars, scrollbar DOM APIs, bidi/grapheme shaping, IME and exact CSS padding alignment remain open.

## P0 horizontal caret-follow scrolling for native single-line input (24 October 2026)

The first-party TextEditor now stores a Unicode scalar-indexed visible start for its focused input. A bounded full-value/visible-suffix measuring helper moves the start only when the current caret leaves the available content width, or resets it when the full string fits or the caret moves left. op_layout exposes FormLayoutState and layout_document_with_form_scrolling while keeping the old axis-scrolling entrypoint source compatible: native input scroll starts are passed separately from CSS scrollLeft and the input atom measures/paints the selected Unicode suffix. PreparedDocument::render first resolves the field's CSS-sized hit geometry, then reflows once only if the editor's visible start changes. Caret/selection overlay and mouse click-to-caret use the same hidden-prefix text extent, preserving the untruncated DOM value, UTF-16 selection, clipboard and Undo/Redo. Test cases cover CJK/emoji, password bullets, Home/End scrolling, scrolled mouse placement, selection and full native editing. Not yet browser-grade bidirectional/grapheme shaping, CSS padding offsets, partial-glyph clipping, per-field scroll persistence across blur, IME or textarea scrolling.

## P0 atomic single-line HTML input geometry (24 October 2026)

The original op_layout inline compositor now carries an optional generation-safe input hit identity through its InlineAtomic path. Supported single-line text/search/email/url/tel/password/number inputs receive one bounded box with default/size-derived intrinsic width, author CSS width/height plus min/max sizing and content-box/border-box handling. Visible glyphs are measured and restricted to a Unicode-safe prefix fitting the provisional content width, while the full actual DOM value, native Unicode selection and clipboard remain untouched. Existing inline CSS fragment background/border/padding/margins and relative positioning stay attached to the box; CSS fragment height now follows the atomic input's height rather than the surrounding font metrics. Empty inputs have real clickable geometry, including the unoccupied part of the field. Regression tests check sizing, masked Unicode, long content, inline siblings, CSS border sizing and a real DOM click+input callback. Scope: **single-line inputs only**. Still missing native horizontal caret-follow scrolling, accurate shaped glyph clipping, full layout ink/selection coherence with author padding, and atomic textarea wrapping/scrolling; script-visible text and editing remain fully retained instead of being truncated.

## P0 bounded native form edit history and undo/redo (24 October 2026)

First-party input/textarea editing now retains up to 32 reversible Unicode-safe value/caret/anchor snapshots for the currently active native TextEditor. Ctrl+Z undoes, Ctrl+Y or Ctrl+Shift+Z redoes, and any new edit clears redo. A script-assigned DOM value invalidates stale history; a new document clears any pending canceled/control-key WM_CHAR suppression. Undo/redo reuses the existing cancelable DOM keydown and beforeinput path and triggers normal input events plus UTF-16 selection synchronization on success. Native clipboard cut/paste, character input, Backspace/Delete all use the same edit pipeline. Verified editor and real HTML/JS regressions, including emoji selections, canceled keydown and script mutations. Limitations: history is per current focused editor (switching focus resets it), keystrokes are not grouped, no complete InputEvent.inputType/historyUndo/historyRedo and no cross-field/IME undo transactions.

## P0 first-party form size/cols/rows hints in inline layout (23 October 2026)

The original op_layout form path now honors positive, bounded HTML input size (default 20), textarea cols (default 20) and textarea rows (default 2). Width padding is generated independently on each explicit text row, rather than appended once after the final row; a textarea only receives extra line boxes until the requested minimum row count is met. Existing original Unicode DOM values, native click regions, text selection and clipboard paths remain intact. Regression tests compare per-control hit widths for different size/cols, row-dependent layout height, swapped unequal text rows and bounded hostile numeric hints. Remaining P0: true fixed-size replaced-element boxes, CSS width/height priority, viewport-clipped overflowing text, soft wrapping, horizontal/vertical editing scroll and accurate bidirectional shaping. This is an incremental sizing improvement, not a claim of full HTML form geometry.

## P0 Windows Unicode clipboard for native HTML form fields (23 October 2026)

The original OPBrowser form editor now supports Ctrl+C, Ctrl+X and Ctrl+V against Windows CF_UNICODETEXT without embedding a platform EDIT control or external web engine. Copy reads UTF-16 web selections using safe Unicode scalar indices; cut removes only selected text after a successful OS clipboard write; paste normalizes Windows CRLF into LF for textarea and removes newlines for single-line input. The existing original beforeinput/input and JS selection synchronization paths run for native edits. A page's canceled keydown prevents these defaults. Passwords are excluded from copying, readonly fields are copy-only, and disabled fields are excluded. Win32 clipboard allocation is bounded and encoded/decoded with tested UTF-16/CRLF helpers. Remaining work: native copy/cut/paste DOM ClipboardEvents, edit-history/undo, precise replaced-element geometry, soft wrapping, bidirectional/grapheme handling and IME. OS clipboard end-to-end was not automated to avoid modifying the user's system clipboard.

## P0 captured mouse drag selection in first-party form controls (22 October 2026)

Win32 mouse capture now forwards pointer moves even outside the page and coalesces busy-frame movement without losing press/release order. An original input/textarea pointer-down captures a Unicode-scalar anchor; dragging at least 3 pixels extends the selection using the existing glyph measurer, including explicit textarea newlines and password masks. The original JS runtime receives UTF-16 start/end/direction updates while the selected glyphs repaint through the existing clipped blue/white display commands. A completed text drag suppresses click/link activation; a stationary press keeps existing click, caret and hyperlink behavior. Real engine/native regressions cover forward/backward emoji selection, multiline editing, click suppression, capture beyond viewport and queued move ordering. Remaining gaps: pixel-accurate replaced-element sizing, soft wrapping and horizontal scroll, grapheme/bidi shaping, clipboard and IME.

## P0 visible solitary input/textarea forms without unrelated DOM content (21 October 2026)

Fixed a CSS margin-collapsing fast path in the original op_layout::flow engine: block ancestors containing a paintable input or textarea were mistakenly treated as empty when they had no regular text siblings, preventing both glyph painting and native click hit regions. First-party text/search/email/url/tel/password/number inputs and textareas now count as real layout content for this check, while input[type=hidden], boolean hidden and unsupported non-rendered input types are still excluded. The fix restores standalone text controls, nested inline/block controls and script-only neighbor cases without disabling ordinary empty-block margin collapse. Real DOM tests verify solitary mouse editing, JS selection highlight and textarea multiple-line drawing; full precise form box geometry remains future work.

## P0 first-party HTML text selection highlight (20 October 2026)

Native Unicode editor and JavaScript-selected text ranges in focused input/textarea fields are now visually highlighted using the original op_paint command stream. A measured row-by-row scalar range yields clipped blue selection backgrounds followed by white selected glyphs, including emoji, masked password bullets and explicit textarea newline rows. A noncollapsed selection hides the insertion caret; after native replacement it collapses and the caret returns. Tests cover selection geometry, JS-selected emoji repaint and multiline textarea rows. This is provisional overlay painting over an inline control model, not pixel-perfect shaping/wrapping or a ready-made Windows text widget. Mouse drag selection, IME, clipboard, bidirectional text, soft wrapping remain separate work; standalone minimal markup hit-region coverage was fixed on 21 October 2026.

## P0 native click-to-caret for original HTML text controls (20 October 2026)

OPBrowser now maps a mouse click on supported text-like input and textarea controls to a Unicode-safe native insertion caret using its own text measurer. Mouse coordinates and CSS font size feed a bounded nearest-glyph-boundary search; password controls measure mask bullets, and textarea maps explicit newline rows using the current provisional line-height. The resulting editor selection is synchronized to JS selectionStart/End in UTF-16 *before* focus/click listeners. Clicking an already-focused input repaints when the cursor moves. Real DOM regression tests verify click-to-start, emoji/Unicode insertion and textarea second-line clicks. Limits: provisional inline field layout, no wrapping or horizontal-scroll offset, no exact shaped/bidi caret positioning, drag highlight, clipboard or IME.

## P0 live DOM text selection and UTF-16 bridging (20 October 2026)

Original input/textarea JS proxies now expose selectionStart, selectionEnd, selectionDirection and setSelectionRange() for applicable text-like types, with DOM-facing UTF-16 code-unit offsets. Engine::edit_focused and PreparedDocument::render synchronize those selections with the original scalar-indexed TextEditor. Native replacement edits update the live JS selection before input listeners run, including surrogate-pair emoji handling. Unsupported non-text input types report null selection getters. A real HTML + VM + native edit regression replaces a selected emoji and observes the changed JS caret. This remains bounded: no actual selection highlight, complete click/drag selection, setRangeText, IME, clipboard, grapheme-aware movement or full text selection specification coverage.

## P0 native HTML text editing foundation (20 October 2026)

Original first-party OPBrowser now supports a bounded initial `input`/`textarea` editing slice, without Windows EDIT/WebView/Chromium controls. The original layout paints DOM-backed text, placeholder, basic password masking and stable-width hit regions; original paint adds an outline and visible caret. Windows `WM_CHAR` commits Unicode, including UTF-16 surrogate pairs; browser worker queues `TextInput` with key events. `op_engine::forms::TextEditor` tracks Unicode scalar offsets for caret/anchor, selection, Backspace/Delete, arrows, Home/End and Ctrl+A. Enter inserts a newline in textarea; readonly/disabled inputs reject writes. Author JS `.value` reads/writes reflect a bounded DOM `value` attribute, native edits synchronize VM and tree; native cancelable `beforeinput` and bubbling `input` run through original EventTarget, keydown preventDefault suppresses following WM_CHAR. Added `examples/forms/index.html` for manual evaluation. Native Win32 Cyrillic + emoji surrogate tests, real HTML/JS input/textarea/selection/cancelation/mouse tests, cargo fmt, strict Clippy, full workspace and native link/image/startup smoke pass. Previous 128-deep inline stress test now runs with a dedicated 16MiB test stack on Windows; production layout unchanged. This is **not full HTML form conformance**: inputs currently use simplified inline layout, no accurate visual selection highlight, click-to-caret, full script selection conformance, clipboard, IME composition, form submission/validation or browser-grade multiline wrapping/scrolling. Preserve those gaps as P0.

## P0 script-owned Element.focus()/blur() (20 October 2026)

Original `op_js` DOM elements now expose `focus()` and `blur()`, implemented directly in the first-party JS runtime with native target eligibility (connected nodes; explicit tabindex; standard focusable HTML controls/links; disabled/hidden input exclusion). Programmatic focus changes preserve `document.activeElement`, dispatch non-cancelable `blur`/`focusout` before `focus`/`focusin`, avoid duplicate transitions, and bound nested focus callbacks to depth eight. Host paint consumes an explicit pending programmatic focus change to update original CSS `:focus` state, even when no text mutation was made; a focused element may also change inside a native click handler. New real-HTML tests prove initial script focus, disabled/no-op and repeat-focus rules, focus event ordering and CSS color, blur-to-body behavior and focus from a live click callback. Full Rust workspace, strict Clippy, native Win32 startup/link/image smoke and 5-site Release sample pass. Still incomplete: accurate CSS display:none/inert/fieldset eligibility, relatedTarget, focused-node detach, focus() scrollIntoView, keyboard modality heuristics, form caret and IME. No new full Test262 run or basis to raise the previous ~30–35% engineering estimate of the JS engine.

## P0 DOM activeElement, mouse focus events, cancelable keyboard input (20 October 2026)

Native focus now synchronizes read-only `document.activeElement` with the original DOM/JS runtime: `body` is the initial fallback, and Tab/mouse focus transitions update the live element before `focus`, `blur`, `focusin` and `focusout` callbacks. The existing pointer-click engine now dispatches focus changes **before** the trusted click and preserves handler DOM mutations. Original `JsRuntime::dispatch_dom_native_event_path` accepts trusted, cancelable and bubbling `keydown/keyup` with modern `key`, `code`, `shiftKey`, `ctrlKey`, `repeat` (alt/meta currently false), using the existing registered listener capture/target/bubble, once/passive and `preventDefault` semantics. Win32 sends ordered page keydown/up events through the browser worker, keeping address Enter, Ctrl+L and F5 independent. `Engine::keyboard_event` delivers JS listeners first and only advances Tab focus or activates Enter if keydown was not canceled; other keys still deliver DOM events. Native tests prove canceled Tab/Enter, valid uncanceled Enter navigation, keyup metadata, keydown through body/document without focused element, mouse focus/activeElement callback ordering, worker queue ordering, and Win32 toolbar/shortcut isolation. All Rust tests, strict Clippy, native startup/link/image smoke and five public Release load probes passed. Remaining P0: correct programmatic focus()/blur() and auto-focus, relatedTarget, activeElement when a focused node is removed, keyboard input and editing/IME in real HTML form controls, keypress/composition, alt/meta key state and full default key actions.

## P0 Tab scroll-into-view and DOM focus event delivery (20 October 2026)

The native keyboard focus system now reveals offscreen nodes: original `op_layout::LayoutTree.focus_regions` records un-clipped DOM rectangles before overflow trimming, leaving `click_regions` correctly clipped for hit testing. `PreparedDocument::reveal_nested_focus` walks up to 128 ancestor DOM nodes, recomputing layout as needed while scrolling nested CSS overflow containers from inner to outer, including horizontal offsets and JS-owned `scrollTop`. It sends final document coordinates once through `Engine::take_focus_scroll_bounds` to the Win32 worker; `NativeBrowserWindow::reveal_document_bounds` adjusts the root document's existing scrollbar and skips unnecessary movement. The original JavaScript event dispatcher now supports trusted non-cancelable `focus`/`blur` and bubbling `focusin`/`focusout` using existing capture/target/bubble, once/passive listener machinery. Tab changes dispatch previous blur/focusout then new focus/focusin; handler DOM mutations survive to the next painted frame. Original click behavior and CSS :focus-visible are retained. Native Windows viewport, nested scrolling, root bounds, listener propagation/DOM mutation, workspace, strict Clippy and browser smoke tests pass. P0 limitations: mouse-induced focus change does not yet emit all four events, no relatedTarget or document.activeElement synchronization, no keydown/keyup/keypress listener delivery, full form controls and accessibility remain incomplete.

## P0 native keyboard Tab focus, focus-visible and Enter link activation (20 October 2026)

The original Win32 shell now forwards Tab, Shift+Tab and Enter **only when the browser's page HWND receives WM_KEYDOWN**; the toolbar address control retains its own Tab/Enter handling, and clicking in the page gives focus back to the parent HWND. `NavigationEvent::{FocusNext,ActivateFocused}` are kept in order by the busy worker and passed to `Engine::{focus_next,activate_focused}`. The retained DOM builds a bounded sequential focus order: positive `tabindex` ascending, then zero and natural anchors/form controls in document order, skipping disabled/hidden/`display:none`/`visibility:hidden` and negative tabindex. The focused generation-safe NodeId updates author CSS `:focus/:focus-visible/:focus-within`, and a 2px native blue fallback focus rectangle is painted when the focused node has layout hit geometry. Enter dispatches the original cancelable trusted JS click and honors `preventDefault` before activating current `a[href]`/area URLs (read from DOM after the event). Browser worker detects Enter navigation through history changes and presents page and URL as navigation rather than as reflow. Tests cover forward/reverse order, skip rules, CSS focus-visible and ring, mouse modality reset, DOM cancellation, genuine local-file navigation, native Win32 routing and queue ordering. Full Rust workspace, strict Clippy, native startup/link smoke pass. P0 open: automatic scroll-into-view, focus/blur/keyboard DOM event dispatch, complete form/control focus ink (current fallback ring requires hit geometry), focus scopes, toolbar Tab integration and complete browser accessibility semantics.

## P0 cancelable native link default action and trusted click propagation (20 October 2026)

Original browser link activation now runs a trusted, bubbling, cancelable DOM click through the existing JS capture/target/bubble path **before** its default navigation. A typed `op_js::DomClickDispatch {handled, default_prevented}` preserves the cancellation flag when the original event dispatch finishes, including early stopPropagation exits. `op_engine::scripts::dispatch_click` commits DOM mutations, exposes default prevention and fails closed when VM dispatch fails; `Engine::activate_link_at` reuses the normal native `click_at` event/focus path and navigates only if the verified anchor's event was not canceled. HTML `onclick` handler **property** returning exactly `false` now cancels the event, unlike a normal `addEventListener` callback whose return is ignored. Native tests check `preventDefault` from target, ancestor capture and onclick; legacy `returnValue=false`; property return false; passive listeners and stopPropagation; and normal navigation. All workspace tests, strict Clippy and native startup/link/image smoke pass. Remaining: node/link URL mutation after event, programmatic `Element.click()` default action, more precise keyboard activation, and full UI fidelity.

## P0 HTML pointer-events and painted link occlusion (20 October 2026)

The original CSS computed style now includes inherited `PointerEvents::{Auto,None}`, parsing `pointer-events` with normal cascade precedence and the CSS-wide `inherit/initial/unset` keywords. Hit testing for native hover, press, and JS click skips computed `pointer-events:none` / `visibility:hidden` targets while retaining descendant overrides (a child explicitly declaring `auto` can receive input). Inline raster images now provide generation-safe image-element click regions at their real painted bounds and inherited paint-key. The Win32 painted-link path reports document coordinates with each href (`FollowLinkAt`); `Engine::activate_link_at` verifies the topmost CSS/DOM target is inside the matching `a[href]` before navigating, otherwise dispatches an ordinary DOM click to the overlay. Native link rectangles are examined back-to-front. Includes tests for a high-z pointer-transparent overlay, click-through JS handler, covered-link rejection, valid clickable link under a `none` overlay, and image-link navigation. All Rust workspace tests, Win32 startup/link/image smoke, Clippy and native five-public-site probes pass without changing the site's old partial/blank outcomes. Remaining: precise painted hit/clip/opacity coverage, image atomics without loaded raster, link hover cursors may be conservative/inaccurate, JS click `preventDefault` on navigation, keyboard focus and broader CSS pointer-events semantics.

## P0 paint-group-aware native hit target precedence (20 October 2026)

Implemented original CSS stacking-context-aware ordering for cached hit rectangles in `op_engine::order_native_hit_regions`. `op_layout::ClickRegion` retains the `PaintKey` from positioned block and inline text/fragment output; `mark_positioned_outputs_since` transfers the actual paint group into descendant hit output without re-laying out text. The engine orders candidate targets using `LayoutTree.paint_groups` parent contexts and sorted negative/normal/nonnegative children, matching the original paint compositor's broad traversal; DOM preorder breaks ties for ordinary in-flow overlap. Native hover and press consume the resulting cached front-to-back order, while click dispatch derives matching order from its fresh layout. New Rust regressions confirm z=8 over z=2 and z=-2, nested child z=999 trapped beneath sibling z=2, normal flow over a negative context, later same-level positioned siblings, and actual JS event delivery to the frontmost target. Full Rust workspace, Clippy, Win32 startup and link smoke pass. Five anonymous real-site classifications are unchanged. Limits: this is block and inline-fragment coverage; precisely interleaved text/decoration ink, replaced/atomic inline targets, pointer-events and accurate painted clipping/opacity still require follow-up.

## P0 ordinary DOM hit-testing and pointer-active lifecycle (19 October 2026)

Original layout now produces hit rectangles for all rendered block elements, not just those with an `id`. Inline text and links use source-DOM UTF-8 ranges mapped into glyph-measured text rectangles (bounded to 256 per text run), **without creating synthetic inline CSS boxes or changing wrapping**. Rectangles follow native layout translation, nested scrolling and overflow clipping. Original `Engine::hover_at` can use ordinary elements and text links; `Engine::press_at/release_press` adds pointer `:active` on mouse-down and clears it on mouse-up, cancellation, and navigation. Windows captures left-button input, reports out-of-page release and capture-loss cancellation, and the browser worker retains press/click sequence while coalescing hover moves. Browser startup, native link, Rust, layout and UI regressions pass. Next P0: stacking-order/pseudo/replaced-element precision, style invalidation costs, DOM event-model consistency, keyboard focus-visible and real-site JS bootstrap. No fully functional modern site yet.

## P0 native pointer hover and mouse-driven focus (19 October 2026)

Original Rust CSS author matching now accepts a generation-safe `StyleInteractionState` snapshot, threading it through selector recursion (including `:is/:not/:has`, sibling combinators and nested `:nth-child` filtering). `:hover` matches the live native target and its ancestors; `:focus-within` matches the focused node's ancestor chain; `:focus` matches the focused element. Windows `WM_MOUSEMOVE/WM_MOUSELEAVE` provides pointer coordinates, the original engine uses layout-owned ID-block hit regions cached from the last render, and a target transition alone triggers CSS recascade and native repaint. Repeated mouse moves are coalesced while the worker is busy. Clicking a focusable ID-bearing native block (including `tabindex`) updates `:focus` even without JS handlers. Pending: ordinary inline/non-ID hit testing, keyboard focus-visible behavior, press-time `:active`, JS event/selector state synchronization and screenshot correctness. The same five Release public sites show unchanged JS and CSS errors, no YouTube text and blank Reddit; this is native interaction support, not modern-site certification.


## P0 responsive screen media and static state selectors (19 October 2026)

Original `op_css` now evaluates a bounded CSS `@media` subset against actual viewport dimensions (screen/all/print, conjunctions, OR lists, min/max/exact width/height in px and orientation), preserving source order and nested `@supports`. Unsupported feature conditions fail closed with a specific diagnostic rather than flattening conditional CSS. `op_engine` threads the viewport through inline/linked author styles and recomputes CSS on window resize. Supported initial-state pseudo-classes include `:hover`, `:active`, `:focus`, `:focus-visible`, `:focus-within` (false until input state is wired), plus bounded attribute-based `:enabled`, `:disabled`, `:checked`, `:read-only`. The native diagnostic groups CSS errors without leaking author-defined selectors. Real YouTube CSS errors reduce **35→22**, Pikabu **532→114**, DeviantArt **676→170**, but YouTube paints no text and the visible content counts of the other two pages change significantly. **No verified visual compatibility gain**; future P0: correct dynamic pseudo states, broader media queries, content bootstrap and native layout.


## P0 blank-viewport root-cause census (19 October 2026)

Added a privacy-preserving, read-only connected-DOM census in `op_engine` and per-site values in the native Release probe. Counts DOM elements, form/iframe/input/script structure, body text, CSS-suppressed text, visible candidates and source-only text, without copying page strings or URLs. Real Reddit is now proven to have **zero nonwhitespace text nodes in its body**, despite executing its one script successfully; its markup contains one form, four input elements and no external script tags. The response may be a service/interstitial shell, but this measurement alone does not prove why. YouTube has 13 body text nodes, all CSS-suppressed, 9 external scripts, 35 CSS parser errors and 4 JS failures. Raising the script quota from 16 to 32 made YouTube errors increase from 4 to 7 without painting text and caused Pikabu to time out; reverted. Next: targeted script/bootstrap loading and CSS/DOM reconstruction, never mask absent content with fake pixels.


## P0 live Reddit parser-unblock and guarded async control flow (19 October 2026)

Original Rust async lowering now supports awaited if-tests, terminal return/throw branches (including nested if), template substitutions with pre-await stringification, awaited throw expressions, and **ordered multi-declarator let/const/var initializers**. Parser diagnostics retain the exact source byte offset of the await and label the unsupported statement category. JS VM/GC and HTML -> native paint regressions pass. A repeat real-HTTPS native probe changes Reddit from **0 executed / 1 failed script** to **1 executed / 0 failed**, with no DOM mutations, **0 text** and a white viewport. This is a parser/JS execution milestone, NOT working Reddit. The other four site script failure counts remain Google 2 / YouTube 4 / Pikabu 11 / DeviantArt 3. P0 still requires resumable loop/try/finally and nonterminal branch frames, real content/layout correctness and on-demand profiling.


## P0 short-circuit and one-sided return awaits (19 October 2026)

The original JS lowerer now handles `return flag ? await a() : b`, `return flag ? a : await b()`, and `return value &&/||/?? await expression` where the awaited operand is direct and sole. The compiler emits actual conditional return paths, avoiding Promise jobs on skipped branches, retaining left-hand side identity/truthiness/nullish semantics. Focused JS/GC and native text paint regressions pass. Not covered: variable-initializer and expression-statement one-sided branches, awaited conditions, more deeply nested branch expressions, loops, and try/finally. On five unchanged public URLs the initial JS failures remain **2/4/11/1/3** (Google/YouTube/Pikabu/Reddit/DeviantArt); YouTube paints no text and Reddit stays blank, so no real-site improvement is certified.


## P0 bounded conditional and object awaits (19 October 2026)

Ordinary object literal fields now preserve prior evaluations across suspension and GC. A ternary supports a direct await in **each** arm, selecting the branch before suspension. JS, GC and original HTML-to-native-paint tests pass. The unchanged five-site native Release probe still shows 2/4/11/1/3 JS failures (Google/YouTube/Pikabu/Reddit/DeviantArt), with Reddit blank and YouTube textless. Accessors, __proto__, one-sided/nested branch awaits, loop/try/finally and short-circuit-RHS awaits still reject; a full suspended VM frame and verified first paint remain P0.


## P0 original JS expression-await checkpoint (19 October 2026)

The independent JS parser now lowers awaited values within bounded *eager* expressions, including binary/unary operators, positional function and method-call arguments, arrays, sequences, computed property keys, simple assignments, conditional tests and constructor arguments. Pre-await operands and getters are captured in evaluation order. A compiler-only `CallWithReceiver` emits the native receiver-preserving VM call opcode, not writable `function.call`. Explicit GC and HTML -> native paint tests pass. This is NOT a full paused-stack VM: awaited conditional branches, logical RHS, loops, try/finally, and certain object/assignment patterns still reject. Five-site repeat remains Google **2**, YouTube **4**, Pikabu **11**, Reddit **1**, DeviantArt **3** initial JS failures, with Reddit blank and YouTube textless. Next: semantics-correct suspend/resume through arbitrary try/loop control flow plus visible-site script/layout fixes.

Updated 2026-10-16. This file contains **decisions, priorities, acceptance gates and current status only**, not a running implementation diary. Completed M0-M4.35 milestone narratives remain recoverable from Git history and are tracked in [DEV_LOG.md](DEV_LOG.md). Measured test history is in [COMPATIBILITY.md](COMPATIBILITY.md).

## Product goal and constraints

Independent lightweight Windows browser with its own Rust HTML/CSS/layout/paint/JavaScript stack. No embedded Chromium, Gecko, WebKit, V8 or other browser/JavaScript engine. Ship readable, scrollable, interactive pages, not a growing list of partially implemented Web APIs.

A green handpicked test fixture is **not** evidence of general website compatibility. Regressions must be reproducible and committed with their source manifest.

## Active priority order (replaces JS EventTarget-first roadmap)

| Priority | Workstream | Current reality | Next deliverable and exit gate |
| --- | --- | --- | --- |
| **P0-1 NOW** | **Modern web rendering and JS integration** | Live-network baseline: 20 services, zero verified fully functional pages; blank SPAs, JS errors, malformed rendering and HTTP blocks separated. | Repair first paint, prioritize actual JS/DOM blockers and visual layout differences, rerun the same public URLs and screenshots. See [REAL_WEB_BASELINE.md](REAL_WEB_BASELINE.md). |
| **P0-2 NOW** | **Layout, scrolling and on-demand profiler** | Bounded nested scrolling and original Win32 paint exist, but modern Flex/Grid/forms are incomplete; GC has synthetic metrics but no interactive CPU/wall phase profiler. | Restore real-site layout/scrolling; add opt-in phase tracing for load, JS, DOM, style, layout, paint and GC during interactive browsing. |
| **P0-GUARD** | **Original JS VM GC correctness/performance** | Two 30-minute synthetic stress runs passed safety; native DOM arena bounded, Private Commit near a plateau, but rare 448-ms wall GC pause remains unexplained. | Maintain GC correctness gates; investigate pause outliers on real browsing traces rather than blocking all rendering work. |
| **P1-C** | **Flexbox with multiple lines** | **R2a–R2c partial DONE:** row wrapping/gap, proportional grow/shrink, flex basis/shorthand and six `justify-content` values, measured in original GDI pixels. | **R2d partial:** cross-axis alignment and wrapped line distribution; next baseline, flex column direction and full min-content sizing, followed by explicit real-page visual comparison; current subset is not full Flexbox. |
| **P1-D** | **CSS Grid foundation** | Table grid track sizing exists; it is **not** CSS Grid Layout. | R3: explicit/auto tracks, fraction units, item placement and basic gap, then implicit tracks and minmax. Screenshot+geometry tests. |
| **P1-E** | **Backgrounds and typography** | URL image tiling for blocks/tables and GDI font measurement exist, but broad backgrounds, web fonts and modern shaping/fallback do not. | R4: repeat/size/position and clipping for image backgrounds; then DirectWrite shaping/fallback and real @font-face loading with origin/security controls. |
| **P1-F** | **Forms and editing** | Some native/text/checkbox and selector subsets; not a usable complete form implementation. | R5: input/edit focus, keyboard text, caret/selection, submission semantics, accessibility names and persistent state; real click+typing integration. |
| **P2** | **More JS syntax, WebIDL and broad Events conformance** | Original VM has Promise/partial fetch/EventTarget; many modern APIs missing. | Resume **after** R1 and GC safe reachability work. Fix only JS/DOM blockers needed for real sites until then. |

**Priority override 2026-10-13:** finish safe, reclaiming original JavaScript GC before resuming renderer/Flexbox/Grid/forms/API development. Existing rendering improvements remain frozen except for required GC regressions and integration fixes. Do not claim GC completion without live heap plateau and identity-safety proof.

**G3 ownership update:** EventTarget-owned lifecycle/AbortSignal handlers are marked through reachable receivers, not unconditional side-map roots. Orphan signal/closure cycles can be reclaimed; live callbacks survive. The DOM/fetch host-root audit and 30-minute memory gate remain outstanding.

**G3 timeout update:** orphan AbortSignal.timeout deadlines are weak and pruned after a validated sweep. Pending fetch/AbortSignal.any roots and abort observers preserve live timeout signals; the fixed 64-entry timeout queue can be reused after orphan reclamation.

**G3 detached-DOM update:** disconnected node wrappers/listeners/native caches can be reclaimed; five tests cover identity, caller roots and 40 create/remove cycles. Still pending: external host lifetime audit, fetch/Promise races, allocation budgets and long-run process-memory proof.

**G3 follow-up (2026-10-14):** GC purges native descendants without JS wrappers; live static query results preserve backing ancestors. Five new tests include two fetch completion/cancellation races across GC. Full host-root audit and sustained native memory proof are still outstanding.

**G3 allocation-pressure update:** browser idle GC now observes remaining object/environment budget headroom (including free slots), so low configured limits and allocation bursts are reclaimed before the next task. Three tests pass; oversized single tasks and extended navigation/RSS profiling remain outstanding.

**G3 host boundary fix:** binding preserves actual connectivity and canonical subtree links; the 256-node staging quota now counts outstanding unbound nodes rather than all creations since page load. Native Document storage now sweeps orphan tree components and recycles generation-checked slots while preserving retained detached identity and pruning weak host caches.

**G3 measurement update:** each successful automatic collection now contributes to a fixed-size pause histogram (p50/p95/p99 upper bounds), including passes between CSV samples. The probe separates timer allocation churn from detached DOM/listener churn and reports authoritative native DOM arena slots. Native sweeping follows validated JS roots, including static queries/views/callbacks and native ancestors/descendants; parser-owned handles defer sweeping until parsing completes. The 30-minute Windows gate, pause outliers and broader navigation/fetch audit remain open.

**G3 synthetic 30-minute Windows gate (2026-10-14): PASS for Release DOM workload only.** 1,800 per-second CSV samples, 80,939 JS/native sweeps with zero errors, 323,854 nodes reclaimed, 21 reserved native slots at finish; Working Set shows no sustained increase but was trimmed by the OS. The p99 JS pause bucket is <=525 us; one 273,375 us wall-time outlier needs diagnosis. Full browsing/host-memory acceptance remains open.

**G3 pause attribution and fetch audit (2026-10-15):** The 273 ms historical outlier cannot be retrospectively assigned to a GC phase. The new probe captures worst-pass mark/metadata/sweep wall times and counts >=16/50 ms. A composite AbortSignal owning a pending fetch remains alive over 16 explicit sweeps, cancels correctly and discards stale completion. Reproduce a long-session outlier and profile thread scheduling, then broaden real-network/navigation and committed-memory gates.

**G3 full host checkpoint and navigation isolation (2026-10-15):** Added per-page timing for the entire callback-bound GC checkpoint through weak-resource cleanup, plus >=16/50 ms outlier counts. A regression verifies that a delayed old-generation response cannot fulfill a same-ID fetch in the new document; a matching current-generation result can. Longer phase-aware profiling, repeated real HTTP navigation, committed/private bytes and multi-tab memory remain open.

**G3 private memory and loopback HTTP update (2026-10-15):** Added extended Windows per-process private-commit samples and an offline CSV validator that distinguishes PrivateUsage from OS-trimmable working set. A true localhost HTTP test navigates away while a fetch is in flight, then verifies the delayed previous response cannot corrupt the next page even under a reused request ID. Broad real-site/multi-tab workloads, GC CPU-time attribution and leak gates remain open.

**P0 real-web priority update (2026-10-15; supersedes the 2026-10-13 GC-first freeze):**
The original GC passes extended synthetic correctness and private-memory
plateau checks, although rare 448ms wall-time stalls remain under watch.
Modern website functionality is now the first product gate: the 20 real
public URLs in [REAL_WEB_BASELINE.md](REAL_WEB_BASELINE.md) gave 10
JS-error partial pages, 2 skeletons, 3 blank viewports, 3 403/429 blocks,
1 malformed/unverified render and 1 timeout. Prioritize JS/DOM blockers
and practical CSS/layout/paint improvements that measurably change those
screenshots. Integrate an on-demand interactive CPU/wall-time profiler
for GC/performance diagnosis during real browsing; do not resume
synthetic-only micro-optimization without an observed failure.

## Real-site development gates (15 October 2026)

The next compatibility iteration is measured on **Google search, YouTube,
Pikabu, Reddit and DeviantArt**, with the other fifteen public URLs retained
as a regression/control cohort. Each run records real native pixels,
first-page navigation outcome, bounded initial JS failure categories,
skipped-script causes and runtime/GC failures. A changed screenshot is
not automatically an improvement: compare the screenshot and actual visible
content, then separately verify navigation, input and scrolling.

1. **Immediate (JS blocker audit):** name the top syntax/runtime failure causes
   from actual public pages rather than relying on the failure count alone.
   Implement conforming language primitives with focused VM tests.
2. **First visible milestone:** make at least two of the five priority pages
   display a coherent, substantially correct first viewport (navigation
   and primary content), not just isolated text or skeletons; record
   explicit evidence and remaining unsupported features, with no baseline
   regressions hidden by a changed URL or missing network response.
3. **Functional milestone:** interact with a real page (click, scroll, text
   entry where applicable), not simply finish a headless screenshot.
4. **Profiling gate:** gather on-demand CPU-time vs elapsed-time traces
   of navigation, script, DOM, layout, paint and GC inside the running browser;
   pursue the old 448-ms GC wall-time spike only if reproduced or independently
   explained. Synthetic-only microbenchmark improvement is not the product goal.
5. **Integrity:** do not add Chromium/other JS engines, counterfeit web
   responses, auth/captcha workarounds or unconditional caps increases just
   to manipulate compatibility results. The public-site suite is opt-in;
   offline CI and GC safety tests must remain green.

**P0 performance timing follow-up (2026-10-15):** The original page VM
now provides a browser-owned `window.performance` object with monotonic
`now()` and Unix-epoch `timeOrigin`. It rejects illegal method receivers
and construction. The updated real DeviantArt run still reports four
failed scripts, including unsupported backtick syntax and null/undefined
access; the former missing-`performance` error did not recur. No visual
improvement is certified. Full Performance APIs and interactive profiling
remain open.

**P0 modern-JS syntax follow-up (2026-10-15):** Implemented original
untagged JavaScript template literals: multiline cooked strings,
`${expression}` substitutions, nested templates, escapes and ordered
concatenation. Four focused regressions and full workspace verification
pass. The five public priority URLs were rechecked with the same
manifest: DeviantArt's original unsupported backtick changed into a
later `expected expression` blocker, but the page still has four JS
failures; YouTube and Reddit remain skeleton/blank, and Google/Pikabu
still have JS errors. No visually correct first viewport is certified.
Tagged templates, full Unicode surrogate handling, arrow functions,
and the opt-in interactive profiler remain pending.

**P0 arrow-function follow-up (2026-10-15):** The original JS
lexer/parser/bytecode/VM now support ordinary `x => expr`,
`(x, y) => expr` and block-bodied arrow functions. Arrow calls
capture lexical `this` and `arguments`, preserve closures across
GC and cannot be constructed with `new`; there is no own
`prototype`. Async arrows, default/rest/destructured parameters,
and full ECMAScript validation remain open. On a repeat five-site
live pass, YouTube script failures dropped 12 -> 11 and Pikabu
14 -> 12 compared with the immediately preceding template-only
run; Google/Reddit/DeviantArt remain at 2/1/4. No modern site is
now visibly functional, and live content can change between runs.

**P0 JS delete operator (16 October 2026):** The original classic-script
parser/compiler/VM now recognizes `delete`, preserves computed-member
evaluation and deletes ordinary object/array fields without changing array
length. Bound identifiers remain protected; host and descriptor edge cases
are partial. On live YouTube the missing-`delete` error disappeared,
6 scripts executed (previously 5) and 10 failed (previously 11), but
**zero text** is still painted. Pikabu has 12 failures. The new settle
window was 1300ms, versus 1000ms before, so this is diagnostic only.

**P0 Image constructor (16 October 2026):** `new Image()` and
`Image()` now produce browser-owned detached `img` nodes, reflecting
`src`/`alt`/`width`/`height`. Script attachment paints actual PNG
pixels in an engine integration regression. Real YouTube advances to
**7 executed / 9 failed** scripts (previously 6/10) and its prior
missing-`Image` diagnostic disappears, but it still paints **zero
text**. Pikabu remains **12 failed**; neither page passes visual
acceptance. Detached image network load/error events, natural dimensions,
absolute URL reflection and full HTMLImageElement remain open.

**P0 read-only page Location (16 October 2026):** Loaded HTTP(S) URL now reaches a shared `window.location` / `document.location` object and `document.URL`, `documentURI`, `baseURI`. URL component reads work; navigation setters explicitly reject. VM and parser-DOM integration tests pass. Pikabu's `location is not defined` diagnostic becomes a later `value is not callable` failure; Pikabu still has **12 failed** scripts, malformed layout. YouTube remains **9 failed / zero text**. Next: actual JS syntax blockers, dynamic script loading and visual layout, not a cosmetic error-count pass.

**P0 original modern JavaScript (16 October 2026):** Bounded lazy `??` coalescing and a synchronous `for...of` subset now execute through the original lexer/parser/bytecode/VM. Arrays, Unicode strings and selected DOM collections are supported with per-iteration `let`/`const` scopes, `break`/`continue` and a 4,096-item cap. Custom iterator protocols, destructuring, `for...in`, mutation-sensitive array iteration and general ECMAScript parity remain open. Both real 5-site checks still report 2/9/12/1/4 JS failures (Google/YouTube/Pikabu/Reddit/DeviantArt); YouTube paints no text and Reddit is blank. Further improvements must target observed failures, not widen budgets blindly.

**P0 real-site JS triage and for-in (16 October 2026):** Added explicit opt-in syntax-context diagnostics (`OPBROWSER_JS_ERROR_CONTEXT=1`), bounded to a small printable UTF-8-safe excerpt and disabled by default. Native YouTube diagnostics identified actual `for(k in a[0])`, five regex-literal parse failures, a labeled statement and later Web API errors; Reddit's first inline script uses `async function`. Original JS now runs a bounded own-key `for...in` subset for identifiers and single `var`/`let`/`const` bindings. On native YouTube the former `expected ';' after for initializer` is replaced by a later `Type: cannot read properties of null or undefined` failure; still 7 scripts executed / 9 failed, zero painted text. Next: RegExp literal lexing and JS regex behavior, callback/async semantics, host APIs, and actual pixels. Own-key order, inherited keys, descriptors and full ECMAScript for-in remain incomplete.

**P0 RegExp and expression-grammar follow-up (16 October 2026):** Added native original JS lexer distinction between regex literals and division, `RegExp` objects with bounded `test/exec`, and String `replace/match/split`. A small finite-automata `regex` dependency performs matching, not HTML/DOM or JavaScript execution. Added `+=`/`-=` assignments with receiver-once evaluation and the sequence/comma operator without merging function arguments. UTF-16 RegExp offsets and literal string splitting have tests. Measured live YouTube at **8 executed / 8 failed / zero text**, compared to 7/9 earlier. `get`/`set` object accessors, labeled statements, async functions, dynamic scripts and many Web APIs remain. Regex support is a documented subset: unsupported backreferences/lookaround, missing constructor/protocol features and a conservative slash lexical heuristic. Do not treat zero syntax failures as guaranteed visual progress.

**P0 accessor follow-up (16 October 2026):** Original JS now executes
getter/setter object fields and concise methods through GC-traced
function descriptors, with receiver-binding and closure tests.
Five-site 1300 ms run: Google 2, YouTube 8, Pikabu 11, Reddit 1,
DeviantArt 3 JS failures. YouTube still has **zero painted text**,
Reddit remains blank. Next blockers: remaining syntax (including
labels/async functions), dynamic scripts, DOM and visible layout,
plus on-demand interactive profiling. Failure counts alone are not
visual compatibility.

**P0 labeled-control flow (16 October 2026):** Independent JS parser,
bytecode and VM now support contextual statement labels, named
break/continue, nested loops and finally-safe named exits through
nested try/catch/finally. Invalid labels are rejected. A real
HTML-to-DOM-to-paint regression and VM tests pass. Five 1300ms
real-site probes still report failed JS Google **2**, YouTube
**8**, Pikabu **11**, Reddit **1**, DeviantArt **3**. YouTube remains
**zero-text** and Reddit blank. YouTube's formerly rejected labeled
jump now advances to another `expected expression` error. NEXT:
investigate its `expected ')' after for-of iterable` and remaining
actual runtime failures, async functions, script loading and visible
layout. This change is a language-semantic fix, not a full-site pass.

**P0 modern JS syntax unblocking (16 October 2026):** The original
parser now handles a comma-expression RHS in `for...in`, observed
directly in live YouTube code, without broadening `for...of`.
Native `*=`/`/=`/`%=`, shifts `<<`/`>>`/`>>>`, their compound
assignments, 32-bit signed/unsigned semantics and correct operator
precedence are implemented. Parser/VM plus HTML-to-native-paint
regressions pass. In a 1300 ms live five-site run, failed JS:
Google **2**, YouTube **8**, Pikabu **11**, Reddit **1**,
DeviantArt **3**. YouTube's three syntax errors now proceed to
`RegExp` and `Math` missing-global ReferenceErrors; it
still paints **zero text**, Reddit is blank. NEXT: original
`Math` and `RegExp` globals with standards-based tests,
async function parsing/runtime, script scheduling, and real layout.
Do not treat error transitions as successful website rendering.

**P0 original Math/RegExp globals (16 October 2026):**
`Math` includes 17 intrinsic methods, standard constants and
non-cryptographic random; `RegExp()` and `new RegExp()` reuse
the bounded literal regex implementation, now supporting
`instanceof RegExp`. The VM and HTML-to-native-paint tests pass.
Five real site measurements remain **2/8/11/1/3** failed JS
(Google/YouTube/Pikabu/Reddit/DeviantArt). YouTube still has
zero text; Reddit is blank. The two missing globals progress to
`navigator`/`Symbol` and TypeErrors. Next: real feature detection,
symbols, async functions, dynamic scripts and visible rendering.

**P0 navigator and UTF-16 String search (17 October 2026):**
Original document-bound navigator now honestly exposes
OPBrowser identity, provisional language fallback,
`cookieEnabled=false` and bounded hardware concurrency.
Undefined host capabilities remain absent. Native VM supports
`String.indexOf/includes` with UTF-16 positions and strict
builtin receivers via `Function.prototype.call`, retaining
sloppy global-this behavior for user functions. VM and native
DOM-to-paint regressions pass. Five public-site checks still
show failed scripts **2/8/11/1/3** (Google/YouTube/Pikabu/
Reddit/DeviantArt). The earlier YouTube `navigator` missing
global advances to a TypeError. YouTube remains zero-text
and Reddit blank. NEXT: real Symbol primitives and well-known
properties, async function syntax, dynamic scripts and
actual viewport rendering. These cannot be replaced by
optimistic fake globals.

**P0 original Symbol semantics (17 October 2026):**
`JsValue::Symbol` adds identity-bearing symbols;
`Symbol()`, `Symbol.for`, `keyFor`, selected well-known names,
symbol-keyed object maps and GC tracing now work in the
original VM. `in`, property read/write/delete/update,
prototype lookup and JSON/for-in omission have regressions,
as do invalid numeric coercions and HTML-to-native-paint.
Five public-site JS failures remain **2/8/11/1/3**
(Google/YouTube/Pikabu/Reddit/DeviantArt); the native YouTube
Symbol ReferenceError advances to a later TypeError. YouTube
still has zero text and Reddit is blank. NEXT: diagnose
non-callable global/WebIDL methods, real async functions,
dynamic scripts, DOM APIs and layout. Full symbol reflection,
computed object-literal symbol keys and custom iterators
remain unsupported and must not be silently faked.

**P0 measured YouTube JS progress (17 October 2026):**
Opt-in capped callsite diagnostics identify attempted
non-callable method names. Original `Array.shift/unshift`
handles sparse arrays and bounds sizes; `Object.create`
supports object/null prototypes; basic
`Object.getOwnPropertyDescriptor` handles own
data/accessor values, with missing descriptor attributes
explicitly documented. VM and native HTML-to-paint tests
pass. New real-site JS failures **2/5/11/1/3**
(Google/YouTube/Pikabu/Reddit/DeviantArt),
compared with previous **2/8/11/1/3**.
YouTube still renders no text, Reddit remains blank.
NEXT: original Object.defineProperty with true
descriptor semantics, verified namespace-aware
`document.createElementNS`, async JS, script scheduling,
and real visible layout. Do not call this a site pass.

**P0 descriptor semantics (17 October 2026):**
Original `Object.defineProperty` and sparse per-object
attribute flags now control `writable`, `enumerable`,
`configurable`, delete, assignment, `for...in`, JSON and
`Object.getOwnPropertyDescriptor`. Basic data/accessor
descriptors, invalid redefinition and GC are covered in
VM and HTML-to-native-paint tests. Live failed script
counts **2/4/11/1/3** (Google/YouTube/Pikabu/Reddit/
DeviantArt), versus YouTube **5** before this change and
**8** at start of turn. Still no text on YouTube and
blank Reddit; 19 YouTube scripts are skipped by count limit.
NEXT: original namespace-aware `createElementNS`,
null/undefined errors, missing async functions, dynamic JS,
Web APIs and actual viewport rendering. Full descriptors
and WebIDL semantics remain incomplete.

**P0 namespace-aware DOM creation (17 October 2026):**
Original JS `document.createElementNS` validates XML-qualified names
and selected reserved namespace/prefix combinations. `op_dom` now
stores each element namespace and supports native namespace-aware
allocation. The host replays dedicated CreateElementNS operations and
preserves metadata across synthetic/native identity binding,
document reset and GC. Cross-script HTML-to-DOM-to-native-paint and
VM/DOM tests pass, along with full workspace tests. Real YouTube
no longer fails at createElementNS, but still reports **4**
JS errors and zero painted text. Opt-in null-property diagnostics
now reveal `set`, `responseStart`, `prototype` x2.
NEXT: identify the missing receiver origins, improve native
Performance Timing/JS object support without fabricated browser
state, address async scripts/DOM, and actual modern layout.
SVG drawing and foreign-content parser namespaces are NOT done.

**P0 bounded async-functions checkpoint (19 October 2026):** The original parser, compiler and VM now support declared/anonymous `async function` forms **without `await`**. Calls return original self-hosted Promises with result adoption and rejection for throws/runtime errors; async functions cannot be constructed. Real `await` suspension, async arrows and complete JS scheduling remain unsupported (explicit syntax rejection). New parser/VM tests pass. The 1300ms five-site native rerun retains JS failures **2/4/11/1/3** (Google/YouTube/Pikabu/Reddit/DeviantArt). Reddit advances to unsupported `await` but remains blank; YouTube paints zero text. NEXT: compliant `await` and script scheduling plus visibly usable first viewport.

**P0 sequential await and async arrow checkpoint (19 October 2026):** Original JavaScript now supports contextual async arrows and **sequential direct** `await` variable initializers, standalone statements and returns. Awaited Promises resume through the original microtask queue, including pending network replies after GC, with lexical this/arguments and rejections preserved. Multiple-await VM regressions and a native HTML-to-painted-text integration pass. This is NOT arbitrary-expression/loop/try await or a general paused-stack VM. Five live sites still have JS failures **2/4/11/1/3** (Google/YouTube/Pikabu/Reddit/DeviantArt), Reddit blank and YouTube zero text. Reddit now reaches an explicitly unsupported complex-await placement after parsing its async arrow. NEXT: general continuation semantics and visible-page blockers.

## Engineering gates

1. **Visible behavior:** every rendering change must prove pixels and/or actual native input behavior, not only CSS parser acceptance. Scroll tests include nested containers, clipping of backgrounds/text, scroll offsets, click targets after scrolling, and restoration after resize.
2. **Long-session stability:** use M4.35 `JsRuntime::heap_usage()` counters, process working set, and repeated navigation/DOM churn; count unreachable-but-retained allocations honestly. After G2/G3 require plateau under bounded workloads and no stale ObjectId or closure references.
3. **Security/correctness:** preserve bounded allocations, original same-origin rules, event error isolation, and default-deny unsupported operations.
4. **Independent comparisons:** never silently mutate a frozen WPT/Test262 manifest. Add new, explicitly named test versions and record PASS/FAIL/SKIP. A new category needs an honest initial baseline, even if it is poor.
5. **Release checks:** Rustfmt, strict Clippy, full workspace tests, Win32 smoke, code intelligence, compatibility regressions, clean public main and Wiki.

## Measured baseline (separate, non-comparable selections)

| Suite | Latest recorded measurement | What it does **not** prove |
| --- | --- | --- |
| Pinned WPT Static v1 | **194/200 exact after R2a** (197/200 before); three extra FAIL in modern `margin-trim` flex reftests now that `gap` is painted | Only 200 selected reftests; current flex lacks logical margin-trim and cannot claim broad CSS readiness |
| Pinned WPT Positioning v1 | 54/100 exact (R1.1) | Substantial positioned-layout gaps remain |
| Pinned Test262 Parser v1 | 523/1,983 attempted | Parser subset, not whole ECMAScript |
| Pinned Test262 Runtime v2 | 78/179 attempted; 110 explicitly SKIP | Handpicked language/runtime families, not overall JS compatibility |
| Pinned WPT DOM/Events v8 (M4.35) | 21/21 attempted files PASS, 0 FAIL, 3 SKIP; 24 selected | Manually selected synchronous files, not the official full WPT harness |
| Real-world visual/site smoke | **No representative published baseline** | Cannot yet claim production-site readiness |
| Long-session GC/memory plateau | **G2b automatic idle GC, no 30-minute process-memory measurement** | Callback/host roots and working-set plateau not fully verified |

## Immediate implementation sequence

- G2b partial DONE: browser-owned automatic mark/sweep after scripts, DOM clicks and network/timer tasks, triggered by live allocation pressure. Weak metadata no longer retains dead Headers/boxed/DOM collection objects. VM and engine tests cover stale IDs, callback closures and reuse between scripts. NEXT GC ONLY: host/fetch/abort roots, error diagnostics, working-set plateau and pause distribution.
- R1.0–R1.1 DONE: block clipping and vertical JS/native scrolling with original GDI pixel and hit-target checks; retain pinned WPT baselines.
- R1.2a–R1.2c DONE (bounded vertical); R1.2d partial ancestor clips; R1.2e partial: one-value overflow-x/y longhands and cascade, bounded horizontal child extents and offsets, Shift/horizontal wheel, native track clicks and GDI. Next: JS scrollLeft, thumb dragging, positioned clips and real-page comparisons.
- R2a–R2c partial DONE alongside P0: multiline row/gap, proportional growth/shrink, basis/shorthand and justification, each with native pixel or CSS regression. R2d next: cross-axis alignment/direction/order, independent visual pages. Horizontal overflow and GC still pending.

## Documentation ownership

- `PROJECT_PLAN.md`: this active roadmap, kept below ~200 lines. No per-commit DONE narrative.
- `DEV_LOG.md`: chronological engineering diary and milestone history.
- `COMPATIBILITY.md`: sourced metric definitions, exact pinned revisions, failures and SKIPs.
- `GC_IMPLEMENTATION.md`: tracing/collection design, hazards and acceptance criteria.
- `CODE_GRAPH.md`, `CODE_SLICES.md` and generated reports: actual source structure.
- `wiki/Current-Status.md` and `wiki/Roadmap.md`: public, updated when milestones ship.

Historical details removed from this plan are **not deleted from project history**: they remain in Git and the detailed DEV_LOG. Do not paste future release notes into this active plan.
