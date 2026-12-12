# Current Project Status

## Tabbed browser and forms on 12 December 2026

[Navigation and shortcuts](Navigation.md) covers the local start page, search, separate tab histories, reopening, bookmarks, in-page find and document scrolling. The [offline example](../examples/forms/choices.html) combines required controls and a live dropdown. The static and positioning suites reached 197/200 and 56/100 exact. The [public site report](../docs/REAL_WEB_BASELINE.md) tracks ongoing script failures, YouTube placeholders and the Reddit response.

## Forms and HTTP/3 on 12 December 2026

[Named disclosures and forms](Navigation.md) work in the loopback PHP demo. The [protocol probe](Document-Source-Loading.md) observed HTTP/3 on Cloudflare, Google, YouTube and MDN and HTTP/2 on Habr and Pikabu. The [public site report](../docs/REAL_WEB_BASELINE.md) records incomplete rendering, script failures and a 403 from Reddit. Two HTML builds matched the same 194/200 static and 39/100 positioning references.

## JavaScript selections on 12 December 2026

The [three pinned selections](Compatibility-Strategy.md) passed 2,000/2,000, 91/91 and 289/289 without skips. The first measures syntax. The other two check execution and expected failures with the original harness. [JavaScript Engine](JavaScript-Engine.md) lists the limits.

## JavaScript and real-site retest (12 December 2026)

Try the [interactive departures board](JavaScript-Engine.md). The engine now parses all five captured MDN modules. Four finished on the public page. The fifth hit the 50,000-instruction limit. YouTube ran 16 scripts without a recorded failure, skipped 27 and still showed placeholders. Pikabu displayed an article image. Habr displayed the article listing with seven script failures. Reddit returned HTTP 403 before parsing.

The pinned Test262 selections reached 1,652 of 1,983 parser expectations, 91 of 91 small runtime cases and 178 of 179 attempted extended cases. The extended harness skipped another 110. These are sample counts. See the [comparison and remaining failures](../docs/REAL_WEB_BASELINE.md).

## Earlier article and script baseline (12 December 2026)

Pikabu showed the first post image on three of four loads. [Image priority and WebP](Image-Loading.md) help with fetching and decoding. [SVG sizing](CSS-Box-Model.md) keeps the image container open. The tall Habr capture showed an author avatar and article artwork. Some images and scripts still fail.

The [module example](../examples/js/modules/index.html) runs three module bodies. MDN's five module entries still fail to parse. YouTube reached 15 executed scripts with one WeakMap error and 27 skipped scripts. The screen still shows placeholders. Reddit returned HTTP 403. See the [comparison](../docs/REAL_WEB_BASELINE.md) and [JavaScript support](JavaScript-Engine.md).

## Search icons, menus and public feeds (12 December 2026)

The [field index](../examples/css/declarative-controls.html) demonstrates [scoped controls](CSS-Syntax-Foundation.md) and a focus-driven panel. The MDN header shows a search icon on compact and desktop layouts. The HTML menu fits on screen and Tab reaches its first link. The search dialog still requires unsupported scripts.

The [latest comparison](../docs/REAL_WEB_BASELINE.md) covers Pikabu, Habr, Reddit and YouTube. Both article feeds have visible content. Reddit returned HTTP 403. [Document response timing](JavaScript-Engine.md) removed one YouTube script failure, but the viewport still contains only placeholders.

## Article feeds (12 December 2026)

[Flex items and floats](CSS-Box-Model.md) keep the Pikabu article column inside the visible page. [Later stylesheets](Stylesheet-Loading.md) provide the Habr theme. Hidden filters stay clipped when a flex item moves. The [live report](../docs/REAL_WEB_BASELINE.md) records remaining problems and the cost of processing additional rules.

## Responsive grid navigation (12 December 2026)

[Block grid layout](CSS-Box-Model.md) supports explicit columns and automatic rows. The [MDN comparison](../docs/REAL_WEB_BASELINE.md) shows the logo and desktop links on the same line and a compact menu button clear of the breadcrumbs on narrower screens. Local tests verify SVG and text link activation, including nested flex links after resizing. Explicit row tracks and arbitrary placement remain open.

## Navigation icons (12 December 2026)

[Static SVG paths](Image-Loading.md) draw inline icons and [generated alpha masks](CSS-Syntax-Foundation.md) draw separators and link decorations. The [Release comparison](../docs/REAL_WEB_BASELINE.md) found eight external-link arrows on MDN and the GitHub logo and feed icons. SVG transforms and dynamic SVG updates remain open.

## Main menu layout and hidden content (12 December 2026)

[Automatic navigation widths](CSS-Box-Model.md) include nested padding and inter-item gaps. [Hidden elements and calculated offsets](CSS-Syntax-Foundation.md) keep session notices and offscreen links out of the initial view. GitHub Explore and MDN had distinct main menu labels in the navigation comparison.

## CSS memory (12 December 2026)

[Shared variable maps](CSS-Syntax-Foundation.md) reduce allocation on pages with large inherited themes. The [Release comparison](../docs/REAL_WEB_BASELINE.md) measured 56.1 MiB peak working set for GitHub Explore and 39.6 MiB for MDN with the memory change alone. These observations apply to the tested responses.

## Responsive screen styles (12 December 2026)

The [media evaluator](CSS-Syntax-Foundation.md) supports range comparisons, initial font units, bounded calculations and a fixed desktop profile. Resizing applies cached conditional sheets and their profiles without a second CSS request. The [responsive navigation example](../examples/css/media-queries.html) switches at 768 CSS pixels. The [loader](Stylesheet-Loading.md) can try 48 distinct sheets within the existing 2 MiB text budget. In the [live comparison](../docs/REAL_WEB_BASELINE.md) GitHub Explore now shows its feed and sidebar. Navigation spacing is still wrong on GitHub and MDN.

## Flexbox in horizontal writing mode (12 December 2026)

Rows and columns support both directions, stable item order, wrapping and reverse wrapping. Items share space through growth, shrinkage, automatic margins and alignment. The layout engine resolves percentage gaps against the corresponding content dimension. Minimum and maximum heights affect flex sizing and alignment.

Row items can also share the first or last text baseline. The [box model guide](CSS-Box-Model.md) links to offline examples. CSS, geometry and native Windows pixel tests cover the supported subset. Non-scrollable flex items now protect a measured minimum along their main axis. Complex intrinsic sizing and vertical writing modes remain open. The [four-site comparison](../docs/REAL_WEB_BASELINE.md) found no confirmed improvement in live rendering.

The performance clock for loaded documents starts before document loading, so fetch time is included. This does not yet provide `performance.timing.responseStart` or complete Navigation Timing.


Native stable Array.prototype.sort is implemented for bounded first-party arrays, with sparse slots and comparator dispatch. Its impact on live sites has not been measured; the earlier YouTube result below remains historical.


## Array callback progression on YouTube (30 October 2026)

First-party bounded Array.prototype.map and Array.prototype.filter are implemented and tested. Native contextual Release on YouTube progressed from the original non-callable map to filter, then sort after both implementations. Initial scripts remain 13 executed/3 failed/27 skipped and the output has zero text primitives. Other blockers still include performance.timing.responseStart and a missing prototype. This is measured blocker progression, not a compatibility/visual pass. Next engineering work: real Array.sort, navigation timing and further DOM/script execution diagnostics.

## Original Canvas 2D pixel path, live-site findings (26 October 2026)

First-party Canvas 2D implements real, bounded BGRA pixel drawing for fillRect/clearRect and intrinsic dimensions in original JS/DOM runtime; the images pass through the original op_image -> op_layout -> op_paint path, with native repaint on timer-only changes. Pixel and timer integration regressions pass. This remains a small Canvas 2D subset, not spec-complete rendering or image/video support. In the focused native Release YouTube retest the former getContext error advanced to a member map call error; YouTube remains no_text_rendered at 13 executed / 3 failed / 27 skipped initial scripts. Reddit stays blank with 0 body-text characters.

Full 20-site Release after Canvas: 3 rendered_unverified, 8 with JS errors, 9 empty/no-text/navigation/timeout. Pikabu could not be evaluated because original WinHTTP page navigation timed out after about 12 seconds (OS 12002), independently reproduced in one-site retry, whereas it had rendered in the prior sweep. Do not label a network timeout a JS/paint regression or a site pass. Previous source-of-truth counts 3/9/8 before globalThis/console, 4/8/8 after them and the Element/CustomEvent fixes; the earlier 3/10/7 and 4/9/7 totals were mistaken.

## YouTube DOM interface progression, Reddit blank response (26 October 2026)

Original anonymous YouTube and Reddit diagnostic with opt-in sanitized member context showed YouTube nullish property errors involving `performance.timing.responseStart`, `Element.prototype`, and `CustomEvent.prototype`, and Reddit with zero parsed body text and a single initial JS script. The original VM now exposes Event/Element/CustomEvent constructor-prototype chains; real DOM elements inherit from Element and custom events retain dispatchable Event behavior, options/detail and canceled semantics. A native VM regression passes. New YouTube Release now encounters unsupported `canvas.getContext` plus other bootstrap failures; still no visible text. Reddit remains blank. The complete 20-site regression retained all broad outcome categories (4 rendered_unverified, 8 with JS errors, 8 blank/textless/nav failures/timeout). Treat this as corrected API coverage, not a usable YouTube/Reddit implementation.

## 20-site original native Release recheck: globalThis and console (26 October 2026)

Original 20-site release baseline before and after first-party globalThis/console fixes is at ignored `artifacts/live_web/all-regression-next-2026-10-26/` and `artifacts/live_web/all-console-global-after-2026-10-26/`. Notion fell from 6 to 5 initial JS failures; MDN's missing-console failure cleared and moved to rendered_unverified. Across the 20 sites, the diagnostic counts changed from 3 to 4 rendered_unverified and from 9 to 8 rendered_with_js_errors; 8 blank/textless/navigation-failed/timeout categories were unchanged. Pikabu stayed 16 executed/0 failed/18 skipped. Rust workspace, Clippy, fmt and Win32 smoke pass. None is certified visually accurate, fully interactive, or standards-complete.

## Pikabu initial-script zero-error checkpoint, native XHR and message events (26 October 2026)

Measured real original Release Pikabu: **16 executed, 0 JS failed, 18 skipped** after fixing missing XMLHttpRequest, `window.s` bare identifier resolution, real DOM parentElement and queued one-argument postMessage. It is classified rendered_unverified, not a verified usable page. Standalone Windows native HTTP 404/XHR integration test confirms GET status, response header and response body reach the painted document. Full Rust tests, strict Clippy, native smoke pass. Additional compatibility work: same-origin-only external scripts, 11 scripts skipped by count cap, unsupported module types, visual text/layout, XHR non-GET and cross-window messaging. Canary cap=24 produced 17/7 executed/failed due to external script URL rejections, so original cap=16 remains.

## Date and concat site-driven correction (26 October 2026)

Implemented own bounded Date builtins and strict ISO UTC calendar, Date milliseconds setter, Array.prototype.concat and String.prototype.concat. Native Pikabu went from first missing Date to missing setMilliseconds, then concat, now XMLHttpRequest, while retaining 10 executed/6 failed JS initial scripts. Five undefined s references persist and the page remains visually unverified. Five-site rerun Google/YouTube/Reddit/Pikabu/DeviantArt unchanged in broad failure classification; full Rust workspace, Clippy, native Win32 smoke pass. Date locale/timezone behavior and XHR remain incomplete; no Chromium/WebView.

## Native real DOM head/append and script cookie follow-up (26 October 2026)

Original native Release Pikabu improved from 8 executed / 8 failed initial scripts to 9/7 after binding real document.head, then to 10/6 after Element.append(Node | string, ...). The remaining indexOf-on-null error was eliminated by exposing standards-shaped empty document.cookie plus bounded in-memory same-document string writes; no real HTTP cookie jar exists. Next missing global is Date and five downstream undefined s references remain; despite error progression, Pikabu remains rendered_with_js_errors. Focused real DOM/parser tests cover head identity, ordered append of mixed text and elements, and cookie read/write. Full visual/site compatibility is still open.

## Pikabu execution frontier after original JavaScript follow-up (26 October 2026)

Actual Release Pikabu initial JS counters: 7 scripts executed / 9 failed before; 8 executed / 8 failed after real object spread and identifier-array destructuring syntax support. Further first-party window.self, Function.prototype.bind and Array.prototype.forEach changes move the next diagnostic to null/undefined indexOf access but do not reduce the 8 failures. YouTube textless and Reddit blank statuses persist in five-site rerun; no site is certified visually usable. Original JS default call depth now 32 for Windows recursion stack safety; full tests and native smoke must remain green.

## 20-site original-engine compatibility sweep (26 October 2026)

All 20 anonymous manifest sites were rechecked in native Release. None is verified fully functional; YouTube and Twitch paint no text, Reddit/TikTok/X remain blank, Discord timed out, some public sites refused navigation, and other sites have JS errors or unverified layout. Directly reproed Pikabu failed parser defaults and a missing array includes method; original Rust JS work reduced its failed initial scripts 11 to 9 and raised executed scripts 5 to 7 in a new Release sample, without establishing visual acceptance. Remaining JS parsing, DOM access, script scheduling, renderer fidelity and site-response limitations continue to block modern compatibility.

## Textarea native wheel and clickable scrollbar track (24 October 2026)

Win32 wheel over an unfocused or focused textarea now scrolls measured visual rows without altering the DOM caret or selection; input at a boundary chains to the existing nested/page scroll path. An original PaintCommand overlay draws a proportional track and thumb only for overflowing fields, and clicking the track changes the viewport without dispatching a DOM click. Native per-control scroll positions survive blur, and the wheel-scrolled focused view remains until editing resumes. Layout/engine and Win32 smoke tests pass. Thumb dragging/touch, wrapped Up/Down keyboard navigation, exact CSS padding and IME/BiDi/grapheme handling remain incomplete.

## Native textarea shared soft-wrap visual rows (24 October 2026)

Original Rust op_layout and native op_engine now share a bounded measured Unicode visual-line map. Textarea wraps at available CSS content width (preferring spaces) and its caret follows the scrolled visual row; clicks/drag, Unicode text insertion and highlighted selections use those same visual boundaries. JavaScript values and UTF-16 selections retain the complete text. Unit/integration tests, workspace, strict Clippy and Win32 startup smoke pass. Text rendering remains incomplete for full CSS line breaking, bidi/graphemes, horizontal scrolling of nonwrapping text, IME, vertical wheel/scrollbar affordances, font weight and exact CSS padding/partial-glyph clipping. No public website compatibility result was remeasured.

## Atomic textarea box and explicit-row caret scrolling (24 October 2026)

The first-party Rust layout now treats textarea as one sized inline atomic control with bounded HTML cols/rows and author CSS sizing, rather than pushing synthetic glyph runs into surrounding page flow. A focused textarea can follow caret movement vertically across explicit newline rows while keeping a fixed hit box; clicks in the scrolled viewport, native selection/paint and Unicode text insertion map back to the complete DOM value. Layout and JS integration regressions cover these paths. Long individual lines are clipped at scalar boundaries, not soft-wrapped. Wheel scrolling, proper scrollbars, visual line wrapping, IME, bidi/grapheme shaping and exact CSS padding alignment remain unsupported; no real website rendering-score change is claimed.

## Native single-line input horizontal caret reveal (24 October 2026)

Focused first-party HTML inputs now scroll the displayed Unicode text horizontally when the caret reaches the content-box edge. The original Rust layout paints the visible suffix, while native caret, selection and mouse position map through the same scalar-aligned offset. Home/End, JavaScript selection positions and normal Unicode editing preserve the full DOM value. Native/JS tests, full workspace, strict Clippy and Windows startup smoke pass. The remaining gaps include partial glyph clipping, CSS padding alignment, grapheme/bidi/IME behavior and atomic textarea scroll/wrap. No new modern website compatibility score is claimed.

## Atomic HTML input sizing and whole-field hit regions (24 October 2026)

Supported first-party single-line HTML inputs are now real sized inline atoms instead of artificially padded text. CSS width/height/min/max and box-sizing plus bounded HTML size control geometry; blank and long-value fields keep stable whole-field click targets and long text displays only the Unicode-safe portion that fits. Existing native editing and JS DOM full value are preserved. A targeted CSS fragment vertical-size fix allows authored borders/backgrounds to follow the actual control height. `textarea` retains provisional multi-row rendering; horizontal scrolling, shaped glyph clipping, exact selection/padding alignment and full browser form conformance remain incomplete. Modern public-site visual readiness is not newly measured.

## Native Unicode form undo and redo (24 October 2026)

The original OPBrowser input/textarea editor supports Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z with a bounded 32-step undo/redo history of Unicode-safe value and caret/selection snapshots, restoring UTF-16 DOM selections before input handlers. Canceled keydown/beforeinput prevents defaults, while script-changed values invalidate stale native history. Pending WM_CHAR suppression is cleared on new document installation. Existing clipboard and original rendering path are preserved, with no Windows EDIT/WebView dependency. This does not include typing coalescing, persistent per-field history across focus swaps, correct InputEvent.inputType, IME or standards-complete control geometry. Modern public sites remain partially or not rendered.

## HTML form entry through original Rust browser (20 October 2026)

Native page text input now supports an initial bounded `input`/`textarea` edit path: Windows Unicode WM_CHAR including Cyrillic and surrogate pairs, Backspace/Delete, caret arrows/Home/End, Shift selection and Ctrl+A, textarea Enter, readonly checks, basic password masking, original JS `.value` reflection and cancelable `beforeinput` / bubbling `input` events. Original layout/paint show values, control bounds and a caret. Try `examples/forms/index.html`. Whole Rust workspace and Clippy/Win32 smoke pass. Still **not full HTML forms**: standard control box geometry, visual selection highlighting, mouse click-to-caret, clipboard, IME composition, JS selection APIs, form submission and browser-grade multiline editing remain incomplete. Google/Pikabu/DeviantArt partial, YouTube textless, Reddit blank.

## Script-driven DOM focus() and blur() (20 October 2026)

The original JavaScript VM supports `element.focus()` and `element.blur()` for connected, supported HTML focus targets, synchronizing `document.activeElement` immediately and emitting focus/blur/focusin/focusout events in the original DOM listener system. Host rendering synchronizes `:focus` CSS even without text mutations, including script focus initiated inside native click handlers. Repeated focus/blur calls avoid duplicate dispatch; disabled basic controls are skipped. Full Rust workspace, Win32 startup/link/image smoke and Clippy pass. The modern ECMAScript engine remains incomplete; 30–35% is only an engineering readiness estimate, **not** a new full Test262 score. YouTube remains textless, Reddit blank.

## Browser DOM activeElement, native keydown/keyup and cancelable Tab/Enter (20 October 2026)

The original OPBrowser JS DOM now tracks document.activeElement (body initially; focused element following native Tab/mouse). Mouse-triggered focus/blur/focusin/focusout events run before the click, with listener DOM mutations retained. Win32 page keydown/keyup events reach the original JS dispatcher with key/code/shiftKey/ctrlKey/repeat metadata and normal event propagation. JavaScript preventDefault in keydown blocks Tab movement and Enter link activation, while non-canceled defaults still work. Address-field Enter, Ctrl+L and F5 are preserved. Full Rust, Win32, Clippy and native smoke tests pass. Public rendering remains partial Google/Pikabu/DeviantArt, textless YouTube, blank Reddit. Pending: real form editing/IME, script focus()/blur(), relatedTarget and removal of focused nodes, full browser keyboard standards.

## Tab reveals offscreen focus; JS blur/focus transitions (20 October 2026)

Original Rust DOM focus now scrolls nested CSS overflow containers and the native Windows root viewport to show the keyboard-selected element, including reverse Tab to earlier content. Separate pre-clip `focus_regions` prevent hidden elements becoming clickable by accident. Tab focus transitions now deliver trusted `blur`, `focusout`, `focus`, `focusin` JavaScript events with capture/target/bubble behavior and retained DOM mutations. Dedicated Win32, engine and JS event tests pass, as do full workspace/Clippy/native smoke tests. Remaining keyboard/browser gaps: keydown/keyup, mouse-induced focus event parity, relatedTarget, document.activeElement, form controls and autofocus. YouTube textless; Reddit blank. Pikabu partially rendered in the latest Release sample.

## Win32 Tab, focus-visible and Enter default activation (20 October 2026)

Original OPBrowser now supports page Tab and Shift+Tab focus traversal in DOM/tabindex order, skipping hidden/disabled/negative-tabindex nodes. Keyboard focus activates the original CSS `:focus`, `:focus-visible` and `:focus-within` author cascade and gets a native 2px blue indicator for elements with hit geometry. Enter dispatches cancelable trusted JavaScript click before a focused link navigates; a canceled click retains the current page, and successful navigation refreshes address/history. The native URL field's Enter is unaffected; page clicks transfer Windows focus to the page. Full workspace/Win32 tests and native startup/link smoke pass. Auto-scroll-to-focused, complete control hit rectangles, focus/blur key events and browser-grade accessibility remain missing. YouTube still textless and Reddit blank. A fresh Pikabu run succeeded ~18.4s after previous 23s/45s timeouts; cause unresolved.

## Browser link navigation now respects DOM preventDefault (20 October 2026)

Normal native links now dispatch original JavaScript click handlers before executing their default navigation. `preventDefault`, legacy `returnValue=false` and an `onclick` property returning `false` can cancel the page load; passive handlers and ordinary listener return values cannot. Rust workspace, 261 JS unit tests, Win32 startup and hyperlink/image smoke all pass. Public site probe statuses remain incomplete; **Pikabu timed out repeatedly at 23s and even at 45s**, an unresolved performance/compatibility diagnostic rather than a verified stable-baseline result. YouTube still paints no text and Reddit a blank viewport.

## CSS pointer transparency and link click protection (20 October 2026)

Normal HTML `pointer-events:none` now makes upper DOM elements transparent to pointer targeting, preserving inherited overrides. Valid painted text links and image links are verified through original DOM hit order before navigation; a covered link no longer navigates through the covering element, and the covering element's JavaScript click handler runs instead. Native inline image source identity was added for image-link hit regions. Tests and native Win32 link/image smoke all pass; public site compatibility statuses remain unchanged (YouTube textless; Reddit blank). Script preventDefault on link default actions, precise native cursor occlusion, keyboard Tab/focus-visible and full painted fragment hit semantics remain P0.

## Paint-order-aware native pointer target (20 October 2026)

Rendered overlapping elements now use the original paint-group/stacking-context hierarchy to determine the target under a pointer, rather than the smallest intersecting rectangle. Positioned inline and block hit regions carry a paint key; parent contexts prevent high-z children escaping a low-z parent; ordinary DOM-order ties and negative contexts follow the current native painter. The actual JS click handler on the frontmost of two overlapping elements was tested successfully. Workspace, Windows startup, native link smoke and Release site checks pass. YouTube remains textless and Reddit blank. Full CSS hit-testing, pointer-events rules, replaced elements and keyboard focus remain open work.

## Native inline hover, ID-less targets and mouse :active (19 October 2026)

Now functional in the original Win32/Rust browser: normal blocks without `id` and inline text/link hover, source-node glyph hit regions, viewport clipping and scroll translations, mouse `:active` press/release/cancel, capture-loss cleanup, and ordered worker press/click events alongside coalesced hover. Real Windows and full workspace tests pass; browser and link smoke pass. Real pages retain previous partial/blank classifications (YouTube textless, Reddit blank). Full painted z-index hit testing, all replaced/atomic inline elements, JS event synchronization and keyboard focus-visible remain pending.

## Original native hover/focus event integration (19 October 2026)

The original Rust browser now responds to pointer hover and mouse focus on the current ID-bearing block hit-region subset. DOM generation-safe state drives CSS `:hover`, `:focus` and `:focus-within` through nested selector and ancestor matching. Window leave clears hover; movement repeats do not trigger layout, and queued motion coalesces. Full Rust, Windows UI, Clippy and native smoke checks pass. The five noninteractive live-site classifications and JS/CSS failure counts remain unchanged: YouTube textless, Reddit blank, Google/Pikabu/DeviantArt partial. Full browser-level hover support awaits complete hit-testing and keyboard state.


## CSS media queries and static UI state selectors (19 October 2026)

Native screen `@media` conditions now follow actual viewport dimensions and refresh on resize; common form/state pseudo-classes parse and participate in static initial matching. Real YouTube CSS errors fall **35→22**, Pikabu **532→114**, DeviantArt **676→170**. These measure parser coverage, not verified visual quality: YouTube still paints zero text, Reddit is blank, and Pikabu/DeviantArt native text counts changed considerably. Dynamic focus/hover, complex media, `@font-face`, `@container`, scripts and layout remain important P0 work. CSS diagnostics emit only fixed error classes.


## Blank-page DOM census and real-site bottlenecks (19 October 2026)

On-demand structural diagnostics now distinguish absent connected body content from CSS-suppressed text, including JS-driven native DOM changes. Reddit executes one initial script with no failure, but its connected body contains **no nonwhitespace text** (one form, four inputs, no external script tags): no feed can be painted yet. YouTube has 13 hidden body text nodes, 35 CSS errors and 4 JS errors. A measured doubling of the original script quota harmed performance and errors, so it was reverted. Modern-site readiness is unchanged; screenshots still do not pass.


## Live Reddit JS startup unblocked, no rendered content (19 October 2026)

New original JS await lowering covers if conditions, terminating if branches, throw expressions, template literals and multi-declarator variable initializers. Full native Rust tests, GC and DOM-to-paint checks pass. The same public five-site Release probe reports initial script failures Google **2**, YouTube **4**, Pikabu **11**, Reddit **0**, DeviantArt **3**. Reddit now executes its one startup script without error but has **zero DOM mutations and a white screen**; YouTube has zero painted text. There is still **no certified functional modern site**.


## Branch-aware returning awaits (19 October 2026)

Original JS now supports a direct await on one side of a returning ternary, and short-circuit `&&`, `||`, `??` awaits as return operands. The other branch returns without waiting and is not evaluated. The full Rust suite, strict lint, startup smoke and native pixels pass. Live five-site repeat remains 2/4/11/1/3 initial script failures (Google/YouTube/Pikabu/Reddit/DeviantArt), with YouTube textless and Reddit blank. No modern-site compatibility is claimed.


## Object and two-arm conditional await update (19 October 2026)

Original JS now resumes awaited ordinary object properties and chooses one direct-await ternary branch without running the other. GC, VM and original native-paint regressions pass. Five public-site checks still show 2/4/11/1/3 initial JS failures (Google/YouTube/Pikabu/Reddit/DeviantArt); YouTube lacks painted text and Reddit is blank. This is not a full suspended VM or modern-site compatibility pass.


## Expression-await compiler update (19 October 2026)

The original JavaScript engine now resumes eager subexpressions containing `await` via Promise jobs, including arithmetic, arrays, assignments and awaited arguments. Evaluation-order capture and a native `CallWithReceiver` opcode preserve original method receivers even when `.call` is overwritten. Explicit GC and native rendered-pixel tests pass. Try/finally, loops and conditionally skipped `await` still require a general suspended-frame interpreter. Five live pages have initial script failures 2/4/11/1/3 (Google/YouTube/Pikabu/Reddit/DeviantArt), with Reddit blank and YouTube textless. No page-level compatibility pass is claimed.

Last reviewed: **16 October 2026**. The [published GitHub Wiki](https://github.com/Gerbesh/OPBrowser/wiki) tracks the main repository's `wiki/` sources. This is a development snapshot, not a
claim that OPBrowser is ready for everyday browsing.

## Sequential await and async arrows (19 October 2026)

OPBrowser's independent JS engine resumes sequential direct awaits via real Promise microtasks, including pending network replies through GC. Async arrows now support ordinary parameters, block bodies, lexical this/arguments and direct awaits. The native HTML -> DOM -> paint regression passes after two awaits. Complex nested/conditional await is still unsupported. Five-site live JS failures remain 2/4/11/1/3 (Google/YouTube/Pikabu/Reddit/DeviantArt), with Reddit blank and YouTube textless. This is an engine milestone, not proof of functional websites.

## Bounded async function checkpoint (19 October 2026)

Original Rust JS handles `async function` declarations and expressions when no `await` occurs. Calls settle browser-owned Promises, including returned-promise adoption and error rejection. Actual `await` suspension remains unsupported and rejects at parse time. Native five-site checks record JS errors 2/4/11/1/3 (Google/YouTube/Pikabu/Reddit/DeviantArt); Reddit is still blank and YouTube still paints zero text. This is a syntax/semantics checkpoint, not a successful website rendering.

## Modern-web readiness snapshot (16 October 2026)

The 20-service live-network baseline has **zero verified functional
sites**. Original Rust JS now supports partial arrows, templates,
bitwise operations and the `delete` operator. In a new real YouTube
test the former `delete is not defined` error disappears, but the
page still paints **no text**. Pikabu remains visually malformed.
The 30-minute synthetic GC safety and private-memory checks passed,
while rare long wall-time GC pauses still need investigation.

## RegExp and expression compatibility (16 October 2026)

The independent JS lexer/compiler/VM now handles a bounded RegExp
literal subset, including `test`/`exec`, String
`replace/match/split`, UTF-16 match indices and correctly literal
string delimiters. It uses a small finite-automata matcher, not an
existing JS engine. Compound `+=`/`-=` assignments and the comma
sequence operator also execute in native HTML/DOM regression tests.
A native YouTube rerun advances to **8 executed / 8 failed** scripts,
but still **zero text primitives**. Object accessors, labeled syntax,
modern APIs and rendering remain incomplete. No modern site has passed
the fully usable acceptance gate.

## Live-site syntax evidence and for-in (16 October 2026)

User-enabled local-only JS syntax excerpts pinpointed YouTube's
`for(k in object)` and several `/.../` regex literals. The
independent parser/compiler/VM now executes a bounded own-key
`for...in` subset and passes HTML-to-DOM tests. The exact YouTube
initializer syntax error disappeared, but a later runtime error took
its place: **9 scripts still fail; zero text is painted**. Reddit's
first inline script needs `async function` handling. Regex literals,
labelled statements, complete enumerability and async callbacks remain
open. No site has passed modern usability acceptance.

## Modern JavaScript compatibility checkpoint (16 October 2026)

Original JS now understands lazy `??` and a bounded `for...of` subset
for arrays, strings and DOM collections. New tests exercise nested
loops, closures and browser parser-to-DOM mutations; incomplete
`Symbol.iterator` support and snapshot iteration are documented.
Five public sites were rerun with native screenshots. None gained
a confirmed functional first viewport: YouTube remains skeleton-only
with 9 script failures, Reddit blank, Pikabu malformed with 12.

## Page location URL checkpoint (16 October 2026)

Real loaded HTTP(S) URLs now reach the independent JavaScript VM as
`window.location` / `document.location` and document URL fields.
This partial read-only Location implementation rejects fake navigation.
Pikabu's missing-location error disappeared, but 12 scripts still fail
and its layout is incorrect. YouTube remains 9 JS failures and paints no
text. Two focused tests cover the binding and HTML-to-DOM behavior.

## Script-created images (16 October 2026)

The original JS runtime now exposes a bounded `Image()` constructor
that creates genuine detached DOM `img` nodes, reflects basic source
and dimension properties, and paints actual image pixels when inserted
into a page. The recorded YouTube `Image is not defined` failure
disappeared; YouTube still renders no text (9 remaining JS failures).
Image loading events and a full HTMLImageElement implementation remain
outstanding. No modern website is yet verified usable.

## Native DOM reclamation (14 October 2026)

Native Document now collects orphan node components and reuses slots with
generation-checked identities. Live detached nodes, views, queries and pending
callbacks preserve their native ancestors/descendants. Sweeps wait for parser
completion and validated JS idle checkpoints; weak image/stylesheet/scroll
cache keys are removed, and native allocation headroom can trigger collection.
Native pauses and arena live/reserved counters are measured separately.
The 30-minute Windows and broad navigation/network stability gates remain open.
See [GC stress results](../docs/GC_STRESS_RESULTS.md).

## GC measurement update (14 October 2026)

Native DOM binding now preserves detachment instead of re-rooting orphan
wrappers. Element/text creation recovers its bounded staging quota after
commit or collection; synthetic IDs are never reused. Native subtree links
are canonical after binding, so retained detached children remain editable.

GC pause distribution now counts every successful automatic pass, with bounded
p50/p95/p99 estimates. The stress probe separates JS timer allocation churn
from native DOM creation/removal and tracks native document arena slots.
Authoritative removed DOM nodes are still retained; safe native reclamation
and the 30-minute Windows memory gate remain outstanding.
See [GC stress results](../docs/GC_STRESS_RESULTS.md).

## Working today

- Native Windows 11 browser window with address field, navigation, back/forward,
  reload, scrolling and retained page reflow.
- Independent HTML tokenizer/tree builder, DOM, CSS tokenizer/cascade, text
  layout, display-list painter and native GDI presentation.
- Local/file/data and bounded HTTP(S) document loading; author stylesheets,
  images, basic SVG text, CSS backgrounds, relative/absolute/fixed layout,
  floats, basic flex/table formatting, selected compositing/filter effects.
- Windows WIC-backed raster decoding and ICC color conversion.
- Independent JavaScript lexer/parser/bytecode VM now executes bounded
  classic inline **and same-origin external** scripts in document order,
  supporting `document.getElementById` and textContent updates before
  CSS/layout. Native block clicks execute `addEventListener` or
  `onclick` handlers across capture/target/bubble phases and support
  `removeEventListener`, `stopPropagation` and `preventDefault`
  event state. Classic scripts run during tree construction at script
  closing tags, with retained DOM snapshots refreshed as markup arrives.
  Bounded external classic defer/async now fetch concurrently; defer runs
  in document order after parsing; async runs at parser/load polling
  points. An independent event loop, document.write, native default-action
  cancellation and broad Web APIs remain absent. document.readyState now
  tracks loading/interactive/complete, with DOMContentLoaded after defer
  and window load after initial async completion.
- Network request filtering foundation; full adblock UI/subscription pipeline
  is **not** implemented.

## Verified compatibility snapshot

| Metric | Result | Meaning |
| --- | --- | --- |
| WPT Static v1 strict | **197/200 (98.5%)** | Fixed subset, exact RGB comparison |
| WPT Static v1 WPT-authored fuzzy | **198/200 (99%)** | Separate opt-in report |
| WPT Positioning v1 strict | **53/100 (53%)** | Fixed 100 reftests |
| Test262 Parser v1 | **523/1983 (26.37%)** | Parse-only sample, not JS runtime coverage |

The two outstanding Rec.2020 cases have documented **known
legacy-reference divergence** status and remain counted as failures.
See [Known Test Divergences](Known-Test-Divergences.md).

## Biggest gaps

Complete page-script lifecycle, broad DOM/Web API bindings, events, modern JavaScript runtime
coverage, modern layout modes, complete CSS painting/stacking, browser tabs,
tab freezing, browser task manager, settings and full content blocker remain
major workstreams. The 98.5% metric measures only **200 selected static tests**.

See [Project Overview](Project-Overview.md), [Architecture](Architecture.md),
[Code Graph](Code-Graph.md), [Code Slicer](Code-Slicer.md), and
[Development Workflow](Development-Workflow.md).

## M4.8: lifecycle timing

Initial document.readyState and DOMContentLoaded/load sequencing is
available with bounded document/window listeners; this does not yet
imply a full browser event loop or resource-aware load timing.

## M4.9: timeouts and a page worker task pump

OPBrowser now keeps a bounded setTimeout/clearTimeout task queue on the
page's retained JS VM and wakes the browser worker when one-shot
callbacks are due. Callback DOM changes can repaint the page without
native input. Script tasks are still single-threaded within the page.
No setInterval, Promise microtasks or general browser task loop yet.

## M4.10: intervals and queued microtasks

setInterval/clearInterval are available in the window/global scope,
using the same handles as setTimeout/clearTimeout. An interval may
cancel itself. queueMicrotask(function) runs callbacks in FIFO order
after the current script/event/timer task, before the next timer.
Recursive enqueuing is bounded and cannot monopolize the worker
indefinitely. Promise and async network event jobs remain unsupported.

## M4.11: post-presentation text completion tasks

The browser now has a small experimental opFetchText(url, callback)
host API. Network IO is performed on bounded background workers while
the page's own JS thread handles completion callbacks and DOM updates.
Same-origin filtering, size and MIME limits apply to text resources.
Callbacks cannot leak into newly navigated pages. This is not standard
fetch/Promise/Response, and network tasks do not yet support aborting,
CORS, streaming or credentials.

## M4.12–M4.13: Promise reactions and real fetch response metadata

The original JS VM implements a bounded self-hosted Promise subset,
queueMicrotask reaction checkpoints and a same-origin GET fetch().
Real HTTP status, statusText, final URL, redirected flag and filtered
Headers.get/has are available on Response. HTTP 404/500 fulfill with
ok=false, and response.text() remains one-use and Promise-returning.
Set-Cookie is hidden from JS. Navigation generation and request/size
policies still apply; this is not full Fetch/CORS or ECMAScript
Promise conformance.

## M4.14: bounded Request, Headers and per-hop redirect protection

A browser page can now create Headers, call get/has/set/append/delete,
create Request(url, init), and pass Request into fetch. Whitelisted
custom GET headers reach WinHTTP and local test servers. Text/fetch
redirects are checked *before* visiting each new address, preventing
cross-origin intermediate hops. redirect:error is supported. No general
CORS, body upload, credentials, caching, streams or abort support yet.

## M4.15: strict JSON and Promise combinators

Native JSON.parse/stringify, Response.json and Promise.all/race/
allSettled/any now work in the original VM. A network-loaded JSON
object is verified to repaint native text pixels through Promise
microtask callbacks. This does not imply full Fetch/ECMAScript support.

Overall readiness toward a production-quality independent modern
browser is approximately 10-15% as a qualitative engineering opinion,
not a measured compatibility score. Pinned external subsets remain
WPT Static 197/200, Positioning 53/100, Test262 Parser 523/1983.

## M4.16: executable Test262 baseline

A separate pinned runtime suite now executes original VM scripts
instead of merely parsing them. The narrow arithmetic/equality
classic-script manifest passes 59/91 cases (64.84%), with 32 failed
and zero skipped in that sample. The original JS interpreter gained
callable Boolean/Number/String/Object/Array, isNaN/isFinite, Number
constants and numeric radix conversions.

This result covers only those 91 files. Full JS Runtime Test262
conformance, strict/module semantics, boxing and core Web APIs remain
unmeasured or incomplete. See docs/COMPATIBILITY.md for scope.

## M4.17: boxed primitives, conversion and operators

new Boolean/Number/String now create real objects, and custom
valueOf/toString are invoked during binary operand conversion.
instanceof, void and sloppy undeclared-variable assignment
also work. The same pinned 91 upstream Test262 classic runtime
fixtures improved from 59/91 to 82/91 (90.11%) without skips.
This is a narrow legacy arithmetic/equality sample, not overall
JS conformance. Eval, Date and Symbol are still missing.

## M4.18: broader pinned runtime compatibility sample

Beyond the narrow legacy arithmetic/equality 82/91 runtime score,
the new 25-family Test262 Runtime v2 samples 289 cases. 179 can be
attempted by the currently limited harness, 110 are explicitly
skipped, and 65/179 (36.31%) pass. On this fixed selection the previous
baseline was 39/179 (21.79%). This is a more useful view of modern
JavaScript gaps, but still not a comprehensive conformity score.

Native typeof, ternary expressions, Array.isArray/of, Number.isNaN/
isFinite and Object.is now work and are tested through native page
rendering. Modern application compatibility remains substantially
behind the narrow static CSS metrics.

## M4.19: more standard JavaScript primitives

Native String.charAt and bounded Array.push/pop now work, and JSON.parse
errors have proper SyntaxError inheritance. Locked Test262 Runtime v2
rose from 65/179 to 78/179 (43.58%) with 110 unchanged SKIPs and
101 FAIL. Narrow Runtime v1 remains 82/91. Full modern JS support and
real dynamic DOM node insertion are still unfinished.

## M4.20: genuine dynamic DOM nodes and click-driven repaint

OPBrowser can now create an element in its own JS VM with
document.createElement, assign id/textContent, append it to a real
document.body/element and paint the result. Repeated lookups
preserve JS object identity; dynamically added click listeners and
timer mutations work after host replay. The authoritative op_dom
prevents parent/ancestor cycles. The v1/v2 Test262 runtime baseline
is unchanged at 82/91 and 78/179 attempted (110 v2 SKIPs).
General DOM removal, new Text nodes, attributes and style mutation
are still missing.

## M4.21: real DOM Text/removal/attributes

The native VM now creates Text nodes, moves and removes real
elements, changes attributes and recascades styles after callbacks.
Nine end-to-end page tests pass, including same-script nested
ID lookup on detach/reinsert. Test262 Runtime v1 82/91, v2
78/179 attempted (110 skipped), unchanged and limited in scope.

## M4.22: live DOM collections and CSS interfaces

DOM Elements/Text now have limited live parentNode/childNodes/
firstChild/lastChild semantics; classList and element.style
update real author attributes and native CSS. replaceChild
and remove can reorder/retire real nodes. Nine new
script-to-native-pixels scenarios are covered, including
timer callbacks and synthetic-to-physical node identity.
Full DOM/CSSOM/WPT compatibility is still unmeasured and partial.

## M4.23: first pinned upstream WPT DOM smoke

Live Node sibling/connectivity properties and Element.contains
work in the original JS/DOM pipeline. classList supports atomic
multi-token add/remove; style parsing protects quoted semicolons
and balanced functions. Three new native DOM rendering tests pass.

A limited adapter executes unchanged assertions from the pinned
upstream WPT Node-childNodes-cache.html fixture: one attempted/pass,
three manually chosen fixtures explicitly unsupported/skipped.
No representative DOM WPT conformance percentage exists yet.

## M4.24: seven original WPT DOM fixtures and live Element.children

Manual pinned WPT DOM v2 selection has seven attempted/passing
original source files and three explicit unsupported SKIPs.
Native Element.children now exposes a live HTMLCollection with
basic indices/item/namedItem and physical node identity.
No official WPT DOM conformance score is claimed.

## M4.25: ten original WPT DOM fixtures and live tag lookup

Live Document/Element.getElementsByTagName and hasAttribute(s)
now operate on the authoritative original DOM; added native
script/timer repaint regressions. The manually selected WPT DOM
smoke v3 attempts/passes ten original pinned HTML fixtures,
eleven test() callbacks in total, with three explicit skips.
Failure status cannot be erased by later tests. Broader WPT
conformance and async harness are still incomplete.

## M4.26: scoped selectors, native programmatic clicks and WPT v4

Original JS now supports a bounded in operator, simple DOM
querySelector/querySelectorAll with static result lists, and
element.click routed through native capture/target/bubble event
handlers. Five new native rendering integrations pass, including
deferred mutations and saved object identity. Pinned manually
selected original DOM WPT smoke v4: 11/11 attempted files PASS,
3 SKIP; a narrow sample, not overall WPT conformance.

## R2c: original Flexbox shrink, basis and shorthand

Row-direction flex items now support nonnegative flex-shrink,
flex-basis:auto/length/percentage and common flex shorthand forms:
flex:1, flex:auto, flex:none and numeric growth/shrink/basis values.
The CSS cascade resolves shorthand versus individual longhands
by actual priority. The layout reduces overlapping widths when
the row is too narrow, distributes deficit by shrink weight,
respects configured min-width constraints, and recalculates child
text/decoration using the final width.

Native GDI pixel tests, cascade tests and the offline demo at
examples/css/flex-sizing.html verify the bounded feature.
At this milestone automatic min-content, flex-basis:content,
column direction, align-items, ordering and CSS Grid were still open.
Frozen WPT Static stays 194/200 and Positioning 54/100.

## R2b: proportional flex growth and justify-content

The original OPBrowser row Flexbox now distributes extra space
among children with nonnegative flex-grow factors. Unlike merely
stretching a colored rectangle, child text/paint is laid out again
at the assigned width. CSS justify-content supports flex-start,
flex-end, center, space-between, space-around and space-evenly.
The layout keeps independent calculations for each wrap line.
CSS cascade and genuine Win32 GDI RGB tests pass.

Open examples/css/flex-distribution.html for a manual demonstration.
This is not full Flexbox: flex-shrink, flex-basis/shorthand,
flex-direction, vertical align-items, ordering and precise
intrinsic constraints are incomplete. Frozen WPT remains 194/200
Static and 54/100 Positioning, not proof of website compatibility.

## R2a: multi-line Flexbox rows and gaps

The original CSS engine now recognizes flex-wrap:wrap, nowrap and
the non-negative length-based gap shorthand on flex containers.
The original layout engine wraps intrinsic-sized items into multiple
rows, applies independent row/column gaps, and reserves correct
vertical space for following content. The same commands go to our
GDI painter; regression tests inspect real native RGB pixels.

Try examples/css/flex-wrap-cards.html on OPBrowser. This is not
complete Flexbox: flex-grow/shrink, flex-direction, justification,
cross-axis alignment, item ordering and min-content sizing are still
not implemented, and modern websites remain visually incomplete.
The unchanged pinned WPT Static v1 now reports 194/200 (previously
197/200): three extra failures involve unsupported flex margin-trim,
whose references now render gap. They are real missing CSS cases,
not tests to ignore. Positioning v1 remains 54/100.


## R1.2c: native scrollbar thumb dragging

The original GDI-painted vertical scrollbar thumb can now be dragged
with real Win32 pointer capture, even beyond the track. Releasing the
button, capture loss or document navigation cancels the gesture.
Nested thumbs target their own scroll container; pages without a
JavaScript runtime also work. The layout clamps scrollTop and dragging
never dispatches a DOM click to the element under the thumb.
Queued pointer moves are coalesced while layout is busy.
Native window input and page-engine tests verify these behaviors.
Horizontal overflow-x/y and complex positioned clipping remain open.


## R1.2b: visible native vertical scrollbars

Overflow:auto/scroll boxes now paint original GDI track/thumb
overlays linked to their real vertical scroll ranges. auto draws
a track only with overflow; scroll retains one even when empty;
hidden draws none. Native track clicks scroll without triggering
links or DOM handlers underneath. Win32 pixels and HTML engine
click interactions are tested. See the offline fixture:
examples/css/overflow-scrollbars.html.

The track overlays content: no reserved gutter, horizontal axes
or complete nested/positioned clipping. Thumb drag arrives in R1.2c.


## R1.2a: layout-clamped scrollTop after rendering

After each render/reflow, the original layout engine reports each
normal-flow vertical scroll container's maximum offset back to its
JS runtime. Oversized requests read back as actual bounded offsets;
DOM CSS height changes and native no-JS page offsets are reconciled
as well. VM and full page-engine tests cover these transitions.

This synchronization occurs at layout checkpoints, not during
parser-time JS before initial layout. Horizontal overflow-x/y and
fully synchronous pre-layout readback remain unimplemented.


## G1.0: conservative original VM heap tracing

The original Rust JS VM can now trace retained ObjectId and
EnvironmentId references at an idle page checkpoint. Roots
include globals/prototypes, closures, DOM/listener caches,
AbortSignal graphs, timer/microtask/fetch callbacks and host
side maps. Reachability counts, including orphaned cyclic
objects, are exposed on the page engine as a **read-only**
snapshot. Three VM tests and a real-page host test pass.

**This does not free memory.** Both arenas remain append-only,
interpreter activation values still need explicit GC roots,
and generation-safe handles/sweep plus long-session plateau
testing remain mandatory before calling OPBrowser GC-equipped.

## R1.1: original nested vertical scrolling on Windows

Native overflow:auto/scroll content is now clipped to its
container and translated by a page-owned scroll offset without
changing block flow height. JavaScript element.scrollTop updates
rendered pixels, scroll hit-test targets and timer-driven repaint.
Win32 wheel input routes into the renderer for the innermost
movable container; at the edge it chains to the parent, then
falls back to existing document scrolling. HTML pages with no
JavaScript VM still scroll. Native bitmap/hit-test, nested-wheel,
and delayed JS regressions pass.

Unchanged WPT Static v1 exact: 197/200; unchanged WPT Positioning
v1: 54/100, up from 53/100; no render errors. Remaining gaps:
visible scrollbars, horizontal/overflow-x/y, accurate JS
scrollTop maximum-range reporting, advanced inline/positioned
clipping and real-world website benchmarks. Original JS GC
remains unimplemented.

## R1.0: bounded CSS overflow clipping reaches native pixels

Real `overflow:hidden/clip` is now implemented for normal-flow
block descendant rendering and hit testing. Layout intersects
nested padding-box clipping ranges, the paint display list carries
them across stacking-context ordering, and the Win32 painter
clips background/text/image pixels and link bounds. Tests verify
visible versus clipped GDI pixels, nested scopes, CSS cascade
and actual mouse-click suppression outside the clipped region.

The original frozen WPT Static v1 remains 197/200 (exact) and
Positioning v1 53/100 without render errors. These are not
broad web-compatibility scores. **Still missing:** scrollTop,
per-container scroll offsets, wheel input for nested containers,
scrollbars, overflow-x/y longhands, and certain positioned/inline
fragment cases. overflow:scroll/auto deliberately stays visibly
unclipped until scrolling is implemented. No GC yet.

## M4.35: original WPT v8 and roadmap correction

The pinned original-source WPT DOM/Events v8 smoke selects
24 manually chosen HTML files: **21 attempted PASS, 0 FAIL,
3 explicit SKIP**. New fixtures test redispatch, event stop
flags set before dispatch, and omitted capture options.
Host document.documentElement and Event phase constants now work
through original DOM and paint, and dispatch respects pre-stopped
events. This sample does not measure broad web compatibility.

**P0 changed to working rendering/overflow scrolling and
a real original JS garbage collector.** Previously, too much
work went to narrowly passing EventTarget semantics while
visible CSS and long-session memory were incomplete. Current
object/environment arenas are append-only and have no GC.
M4.35 adds heap_usage() diagnostics, not reclamation.

The [active project plan](https://github.com/Gerbesh/OPBrowser/blob/main/docs/PROJECT_PLAN.md)
has been reduced from 1618 lines to a short priority roadmap;
historical details remain in the development log and Git.

## M4.34: measured original WPT Events progress

Verified upstream commit 97fe10c5d0e12e4a9d90f77b8db0602c64f3ad2d. Old v5 still passes 12/12 attempted, 3 SKIP. New frozen v7 selects 19 original HTML fixtures: **16 attempted PASS, 0 FAIL, 3 SKIP**, 39 untouched synchronous WPT callbacks. The four added upstream Events sources cover defaultPrevented, returnValue, post-dispatch srcElement and cancelBubble.

Original VM fixes: Function.prototype.call, Event.srcElement and propagation flag resets. The narrow WPT shim supports test context/step_func and sticky first failures. Not the official WPT harness or a global compliance score.

## M4.33a-b: EventTarget objects and EventListener.handleEvent

new EventTarget() now creates an original JS event emitter with
addEventListener/removeEventListener/dispatchEvent and correct
EventTarget.prototype ancestry; window/document/Elements/
AbortSignal also inherit from that prototype. Standalone targets
dispatch synchronously on a one-element path, with capture and
bubble listeners, cancellation and existing once/passive/signal
options. No external JS engine or browser runtime is embedded.

Listeners can be functions or objects with handleEvent(event).
An object listener sees its own object as this; handleEvent is
looked up when called, so replacement works without re-registering.
Object identity is used for remove/dedup; null/undefined callbacks
are no-ops. Bad handleEvent methods are reported without preventing
other callbacks. Ten VM and two native paint integrations pass.
EventTarget WebIDL/prototype descriptors, complete callback
coercion, Event subclasses and broad original WPT Events
conformance remain incomplete. Upstream WPT scores unchanged.

## M4.32b: trusted native clicks and Event.composed flags

Original native hit-tested clicks now produce events with
isTrusted=true, while programmatic Element.click() produces
isTrusted=false on the same original capture/target/bubble code
path. Both clicks are composed in the existing light DOM.
new Event(type,{composed:true}) retains that flag, with false by
default. Host document/window lifecycle and AbortSignal abort
events expose trusted host state and composed=false; legacy/new
scripted Event objects remain untrusted.

Original JS assignment can no longer forge the common read-only
event type/target/phase/trust/cancelation flags. Four VM and two
native integrations pass, including a click from Engine's actual
hit-tested layout region. No Shadow DOM, complete default
activation, full WebIDL descriptors or broad WPT conformance.
Pinned original WPT/Test262 scores are unchanged.

## M4.32a: Event.composedPath and cancelBubble

Original new Event(), document.createEvent() and native host events
now expose Event.composedPath(): an Array of the target-first
propagation route while dispatching and an empty Array outside
dispatch. Connected Element paths include all real HTML ancestors,
document and window. Document/window/AbortSignal targets get their
own bounded paths. Per-event state is cleared after dispatch
before queued microtasks execute.

Legacy event.cancelBubble now reads/writes the original propagation
stop state; false cannot undo a previously set stop. Native click
events also honor the legacy returnValue cancellation alias.
Five VM and two original page-to-pixel tests pass. Shadow DOM
retargeting, composed options across encapsulation, complete
Event WebIDL and broad WPT Events conformance remain unsupported.
The frozen upstream WPT baseline is unchanged.

## M4.31: stable EventTarget listener identity and handler ordering

Original Element, document, window and AbortSignal listeners now
carry registration identity tokens. Removing and re-adding the same
JS callback during a dispatch no longer accidentally fires the new
registration from an earlier event snapshot. The IDs carry across
JS-created Element virtual-to-native DOM binding and interact with
once/passive/AbortSignal listener options.

onclick callbacks now share registration-time ordering with Element
listeners; document.onreadystatechange, window.onload and
AbortSignal.onabort similarly use the target-phase listener order,
rather than always executing last. Removing/replacing properties
honors event snapshots. Eleven new JS VM tests and four native
DOM-paint integrations pass. Shadow DOM, full WebIDL, callback
listener objects, default activation and broad original upstream
WPT Events conformance remain unsupported. Previous WPT scores
are unchanged.

## M4.30b-d: DOMException, AbortSignal.any/timeout, fetch abort

OPBrowser now has original VM DOMException objects with readable
AbortError/TimeoutError reasons, legacy codes and toString().
AbortSignal.timeout (bounded to 60 seconds) runs through the
page-owned scheduler. AbortSignal.any composes up to 64 array-like
inputs and propagates the first abort reason through dependent
signals, cleaning up listener registrations.

The self-hosted Request and Promise-based fetch support RequestInit
signal. Aborting rejects the Promise with the same reason, deletes
queued work and discards late HTTP completions. A WinHTTP worker
already running is not forcibly interrupted and may continue until
completion. Five signal/exception VM tests, five fetch VM tests,
three cross-feature VM tests and one real delayed HTTP/DOM paint
integration pass. Existing WPT/Test262 baselines were not rerun.
Missing: complete iterable support, non-GET/CORS/streaming fetch,
physically interrupted network I/O and broad standards conformance.

## M4.30a: AbortController/AbortSignal and signal listener options

Original JavaScript now supports new AbortController(), the persistent
controller.signal with read-only aborted/reason state, abort(reason),
AbortSignal.abort(reason) and signal.throwIfAborted(). AbortSignal is
a bounded EventTarget supporting 'abort' listeners and onabort.
Element, Document and Window addEventListener accept {signal};
aborted signals suppress new registrations and abort() synchronously
removes existing signal-bound callbacks, even during active dispatch.
Seven VM and two real DOM/native paint tests pass, including
post-load timer cancellation. Limitations: default reason is a
string rather than DOMException; AbortSignal.timeout()/any(), fetch
cancellation, and complete WPT Events compatibility are pending.
Frozen original upstream compatibility metrics remain unchanged.

## M4.29b: connected Element events reach Document and Window

Original Element.dispatchEvent, Element.click and native hit-tested
clicks now travel through window capture, document capture, ancestor
capture, target, ancestor bubble, document bubble and window bubble.
Global capture runs even for nonbubbling events. Event.bubbles,
stopPropagation and stopImmediatePropagation retain their restrictions.
Detached and removed nodes do not deliver to document/window. Native
hit testing recognizes document/window-only click listeners and
replays resulting JavaScript DOM changes into the original native
layout and paint engine. Five VM and two native integration tests
cover these scenarios. No new dependency or third-party web engine.
AbortSignal, Shadow DOM, default actions and broad WPT conformance
remain unsupported; frozen original WPT counts are unchanged.

## M4.29a: document/window EventTarget

Document and window accept event listener option dictionaries with
capture, once and passive. Original lifecycle readystatechange,
DOMContentLoaded and load callbacks honor one-shot removal,
immediate propagation stops and isolated callback exceptions.
Both targets now expose dispatchEvent(new Event(...)) for custom
events; document dispatch performs window capture, document target
and optional window bubble. The original runtime retains bounded
recursion, cleanup and cancellation behavior. VM and native
DOM-paint integrations pass. Element-originating event paths do not
yet include window/document; AbortSignal and official asynchronous
WPT support remain pending. The frozen original WPT v5 numbers
were not changed.

## M4.28b: once/passive listeners and isolated event errors

Original Element.addEventListener accepts an options dictionary with
capture, once and passive, and removeEventListener accepts capture
matching. once callbacks are removed before nested dispatches; passive
listeners cannot cancel using preventDefault or legacy returnValue.
Normal callback exceptions are recorded in a bounded diagnostic
accessible through Engine.active_event_listener_errors, without
interrupting later listeners. Execution budgets still stop runaway
JavaScript. Original JS -> DOM -> native paint integration tests cover
timers and dynamically created nodes. The frozen original WPT DOM
smoke v5 sample and its counts are unchanged. Document/window
listener options and AbortSignal remain outside this milestone.

## M4.28a: stopImmediatePropagation

Native clicks and custom/legacy Event objects support stopImmediatePropagation(), which skips remaining callbacks on the same target and halts further propagation. Custom events reset this flag before each new dispatch. VM and native DOM/paint tests pass. once/passive options and exception isolation remain incomplete; the frozen WPT DOM/Events v5 sample is unchanged.

## M4.27: bounded compound selectors and dispatchEvent

Original Document/Element selectors now match descendant
and direct-child chains plus compound tag/class/id
and comma groups. Element.matches/closest share the
same bounded grammar. Event() / Element.dispatchEvent
support custom event types, capture/target/bubble,
preventDefault, stopPropagation and return-value semantics,
with legacy createEvent/initEvent. Seven new native page
integration tests pass.

Original pinned WPT DOM/Events smoke v5: 12 attempted
original HTML files passing, 3 explicit unsupported SKIP.
This remains manually scoped, not an overall DOM score.
