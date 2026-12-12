# OPBrowser Development Log

This file is append-only project history.

## 2026-10-05 - Project definition

- Defined OPBrowser as an independent Windows 11 browser with an original engine.
- Chose Rust as the primary implementation language.
- Explicitly prohibited Chromium/Blink, WebKit, Gecko, WebView2/CEF and ready-made
  JavaScript engines as page execution/rendering dependencies.
- Defined HTML5test, WPT, and Test262 as conformance targets.
- Defined privacy, task-manager, tab lifecycle, content blocking, security, and
  performance requirements.

## 2026-10-05 - Development environment

- Installed Rustup and stable Rust 1.99.0 for x86_64-pc-windows-msvc.
- Installed rustfmt, Clippy, and rust-src.
- Installed Visual Studio Build Tools 2022 with C++ workload and Windows SDK.
- Installed CMake 4.4.3 and Ninja 1.13.2.
- Reused existing Git 2.54.0 and Python 3.12.10.
- Added docs/DEVELOPMENT.md with verified toolchain and build commands.

## 2026-10-05 - M0 foundation

- Created a Cargo workspace with op_browser, op_engine, op_dom, op_html, op_css,
  op_js, op_net, and op_platform_win.
- Created a native Win32 window using windows-sys bindings only.
- Added the browser message loop and an engine lifecycle skeleton.
- Added --smoke-test for non-interactive native-window startup verification.
- Initialized the root Git repository and removed nested Cargo-created repositories.
- Verified formatting, Clippy, workspace tests, smoke startup, debug build, and
  release build.
- Produced target/release/op_browser.exe.

## 2026-10-05 - First engine primitives

- Replaced op_dom placeholder code with an arena-style DOM model using stable NodeId
  values, parent links, and child lists.
- Added safe node move behavior between parents and regression coverage.
- Replaced op_html placeholder code with an original HTML tokenizer state machine.
- Initial tokenizer handles text, start/end tags, tag-name normalization,
  quoted/unquoted/boolean attributes, duplicate attributes, and self-closing syntax.
- Added tokenizer regression tests.
- Replaced CSS/JS/network sample arithmetic placeholders with subsystem skeletons.

## 2026-10-05 - Project traceability policy

- Added AGENTS.md so documentation/verification/commit rules live in the repository.
- Added a maintained project plan.
- Added a maintained code graph and vertical code-slice inventory.
- Added a repository-local wiki source.
- Defined every coherent engineering update to end in tests, a Git commit, and a push
  to the public remote once configured.

## 2026-10-05 - Public repository and CI

- Created public GitHub repository: https://github.com/Gerbesh/OPBrowser
- Renamed the default local branch to main and configured origin/main tracking.
- Pushed the complete foundation as the first public commit.
- Added Windows GitHub Actions CI for rustfmt, Clippy, tests, Win32 smoke startup,
  and release build.
- Enabled the GitHub Wiki feature.
- Kept wiki/ in the main repository as the canonical wiki source; GitHub creates the
  separate wiki Git repository only after the first wiki page exists.

## 2026-10-05 - HTML tree builder

- Added element attributes to the DOM model.
- Added op_html -> op_dom dependency for tree construction.
- Added parse_document(), which converts tokenizer output into op_dom::Document.
- Added an open-elements stack, current-parent selection, text coalescing, void
  element handling, and initial mismatched-end-tag recovery.
- Added regression tests for nested DOM construction, attributes, void elements, and
  malformed nesting.
- Verified rustfmt, Clippy, and all workspace tests.

## 2026-10-05 - First visible rendering pipeline

- Added op_layout and op_paint crates.
- Added initial layout tree/text-box model with heading/paragraph defaults and
  approximate word wrapping.
- Added platform-neutral display-list commands for background fills and text.
- Added Engine::render_html() to orchestrate HTML -> DOM -> layout -> paint.
- Extended op_platform_win with a WM_PAINT GDI backend consuming the display list.
- Kept GDI isolated as a temporary OS drawing backend rather than a web engine.
- Added an in-memory OPBrowser start page rendered entirely by the new pipeline.
- Added synchronous UpdateWindow startup painting.
- Strengthened --smoke-test so it fails unless WM_PAINT actually executed.
- Verified rustfmt, Clippy, all workspace tests, paint smoke, and release build.

## 2026-10-05 - GitHub Actions external blocker

- Confirmed the CI workflow is discovered on every public push.
- Inspected the failed GitHub check-run annotation directly.
- GitHub reports: "The job was not started because your account is locked due to a billing issue."
- No workflow steps execute, so these red runs are not code/test failures.
- Local rustfmt, Clippy, workspace tests, real WM_PAINT smoke test, and release build
  all pass for commit 20b9eea.
- Kept CI configured so remote execution can resume once the GitHub account billing
  lock is cleared.

## 2026-10-05 - Local and data document source loading

- Replaced the op_net placeholder with NetworkContext, LoadedDocument, SourceKind and
  typed LoadError handling.
- Added direct/relative filesystem path loading and Windows drive-path recognition.
- Added file: URL parsing with percent decoding.
- Added UTF-8 BOM stripping and strict UTF-8 validation.
- Added data:text/html loading with percent-encoded and base64 payload support.
- Explicitly reject HTTP(S) until the network-navigation slice is implemented.
- Added Engine::render_source() to connect source loading to the existing renderer.
- Added startup CLI source selection and source-derived window titles.
- Added examples/hello.html as a repository smoke fixture.
- Verified unit tests, Clippy, normal paint smoke, local-file paint smoke, and data-URL
  paint smoke.

## 2026-10-05 - Navigation history core

- Added NavigationEntry and NavigationState to the engine.
- Added navigate(), go_back(), go_forward() and reload() APIs.
- Navigation commits history only after successful loading/rendering.
- Back/forward reload historical requests without creating duplicate entries.
- Reload keeps history length and current index unchanged.
- New navigation after Back truncates the obsolete forward branch.
- Failed navigation leaves the previous history byte-for-byte unchanged.
- Startup external sources now enter navigation through Engine::navigate().
- Added regression coverage for all navigation invariants and no-target operations.

## 2026-10-05 - External HTTP(S) sites and native address navigation

- Completed the address-driven static-page slice so a user can open an external
  site such as https://example.com from the window or a startup URL.
- Added an owned HTTP URL subset parser and a private WinHTTP transport module in
  op_net. Reused windows-sys bindings; added no new third-party package or engine.
- Added system proxy and certificate-validated HTTPS, bounded redirects with
  HTTPS downgrade rejection, gzip/deflate and HTTP framing through the OS API.
- Added response status/MIME/charset validation, a 2 MiB decoded-body limit,
  operation timeouts and between-read elapsed checks. Cookies and automatic
  authentication are disabled; limits are documented rather than claiming full
  URL/encoding/web compatibility.
- Connected native address Enter/Go, Back/Forward/Reload, Ctrl+L and F5 to a
  worker-owned Engine over command/result channels. UI polling runs only while
  loading, and errors preserve the last displayed page and history.
- Added display-list replacement, native repaint, status feedback, mouse-wheel
  scrolling and structural-container block traversal for real static site markup.
- Added loopback transport and engine/history tests plus native button/Enter /
  repaint/scroll tests. Added --navigation-smoke-test for the asynchronous input-to-
  pixels path and included its offline data-URL form in CI.
- Verified external https://example.com through native Enter input, the navigation
  worker, own HTML/DOM/layout/paint pipeline and real WM_PAINT.
- Final verification passed: rustfmt check, warning-free workspace Clippy, all 35
  workspace tests, startup/local-file/offline navigation smoke tests, external HTTP
  navigation smoke, release build and release external HTTPS navigation smoke.
- Produced target/release/op_browser.exe (283,648 bytes on this build).

## 2026-10-05 - Clickable text hyperlinks and relative navigation

- Preserved href byte ranges through nested inline labels, whitespace normalization
  and line wrapping. Normalized text in place to avoid another character buffer.
- Added platform-neutral LinkSpan metadata and default blue/underlined presentation.
  GDI measures actual label bounds for hand-cursor and scroll-aware click hit testing;
  ordinary text and toolbar areas do not activate links, and page replacement clears
  obsolete hit regions.
- Added FollowLink input and Engine::follow_link through the existing worker and
  commit-after-success history path. Effective document bases follow successful
  redirects on navigate/back/forward/reload without rewriting history requests.
- Added owned relative HTTP(S) reference resolution, dot-segment handling and relative
  local-file paths. Unsupported link schemes fail visibly without external launches.
  Fragment scrolling, HTML base/target/download behavior and character-reference
  decoding remain explicit limitations of this iteration.
- Added an external link on the start page and two local navigation example pages.
- Added --link-smoke-test and offline CI coverage for click -> relative URL -> worker
  -> destination pixels. Extended native tests with actual measured hit bounds,
  scrolling and stale-region removal, and loopback engine tests with initial/reload
  redirects and subsequent relative links.
- Verified external hyperlink navigation to https://example.com through a native
  click and the original engine.
- Final verification passed: rustfmt check, warning-free Clippy, all 39 workspace
  tests, startup/offline address/offline hyperlink smoke tests, release build and
  release hyperlink navigation to external HTTPS. Release EXE: 307,200 bytes,
  an increase of 23,552 bytes; no dependency packages were added.

## 2026-10-05 - Legacy document encodings and HTML character references

- Addressed the reported UnsupportedCharset windows-1251 failure with an owned,
  shared source decoder for UTF-8, UTF-16LE/BE, Windows-1251 and Windows-1252.
- Added compact WHATWG single-byte tables and charset label aliases without adding
  dependency packages. HTTP/file/data sources now share decoding before tokenization.
- Added BOM -> transport -> bounded early-meta selection, including Content-Type
  http-equiv declarations, comment/quoted-attribute skipping and strict Unicode errors.
  Kept the UTF-8 default and documented remaining sniffing/encoding limitations.
- Added original tokenizer consumption of common named/numeric references in text
  and attribute values, so escaped markup remains text and &amp; query separators
  in hrefs become the actual navigation address.
- Added initial raw-text/RCDATA context so script/style source remains literal and
  title/textarea text follows character-reference context rules.
- Added a Windows-1251 example, exact Cyrillic/paint/link regression tests, HTTP
  header/meta/BOM fixtures and native CI smoke coverage for legacy document loading.
- Fixed a discovered Windows fixture race: accepted loopback sockets explicitly
  return to blocking mode before reads instead of inheriting listener nonblocking state.
- Final verification passed: rustfmt check, warning-free Clippy, all 50 workspace
  tests, startup/offline address/offline hyperlink smoke tests, Windows-1251 native
  loading and hyperlink smoke tests, release build and release legacy hyperlink test.
  Release EXE: 317,440 bytes, an increase of 10,240 bytes; no dependency packages
  were added. The reported site's URL was not supplied; verification used controlled
  HTTP fixtures and the checked-in Cyrillic example.

## 2026-10-05 - Complete HTML named character references

- Replaced the common-name subset with all 2125 WHATWG names and 106 legacy
  spellings, so real pages decode accented letters, Greek/Cyrillic, arrows and math.
- Added one-/two-scalar results throughout text, RCDATA and all attribute-value
  states. Decoded markup remains literal and raw script/style source stays intact.
- Implemented original bounded prefix-range lookup with longest-match selection,
  legacy fallback and historical attribute ambiguity, without lookup allocation.
- Packed names/deduplicated UTF-8 results and eight-byte entries occupy 35,378 static
  bytes; lookup examines at most 31 input characters. No crate dependencies were added.
- Pinned normalized WHATWG source data with original SHA-256 and BSD-3-Clause notice;
  added an offline Python standard-library generator and CI freshness verification.
- Added exhaustive tests against all 2231 source spellings in text/attributes/RCDATA,
  an independent prefix oracle, and an example covering Unicode paint text/link spans
  and decoded query navigation, including a native hyperlink smoke check in CI.
- Final verification passed: rustfmt check, generated-table freshness check,
  warning-free workspace Clippy, all 56 workspace tests, startup/address smoke,
  full-table and Windows-1251 native hyperlink smoke tests, release build and
  release full-table hyperlink smoke. Release EXE: 353,280 bytes, an increase of
  35,840 bytes from 317,440; dependency packages are unchanged.

## 2026-10-05 - First raster image subresource pipeline

- Added original img resource orchestration and bounded HTTP/file/data binary loads
  using the effective post-redirect document address. Network pages cannot read
  local image files; HTTPS image downgrades are blocked and cookies/auth stay disabled.
- Added op_image with targeted Windows WIC/COM bindings for explicit Microsoft
  PNG/JPEG/GIF/BMP codecs, first-frame decoding and preallocation size/budget checks.
  The OS codec does not replace any HTML/DOM/CSS/layout/painting/JavaScript subsystem.
- Added page-local success/failure caching and shared immutable Arc BGRA pixels.
  Limits cover image nodes, source attempts, accepted encoded bytes and decoded
  buffers. Serial loads/decode run on the navigation worker before page publication.
- Added initial separate-line ImageBox placement, intrinsic/width/height dimensions,
  viewport fitting, alt fallback and inherited image-link metadata without failing
  document navigation/history when an image fails.
- Added visible-raster GDI AlphaBlend with transient DIB/DC cleanup and existing
  scroll-aware cursor/click regions, including replacement cleanup.
- Added generated local color/alpha/oversize/budget fixtures, image paint/link CI
  smokes and codec, HTTP redirect/cache/failure, budget, dimension and GDI pixel tests.
- Added 14 Windows binding/support/procedural-macro packages; no third-party codec
  or browser/JavaScript engine. Full inline image formatting, progressive results,
  animation and additional formats remain explicitly planned.
- Final verification passed: rustfmt check, named-table freshness check,
  warning-free workspace Clippy, all 68 workspace tests, startup/address/image
  paint/image-link/Windows-1251 smokes, release build and release image paint/link
  smokes. Release EXE: 389,120 bytes, an increase of 35,840 from 353,280 bytes.
  The page's owned decoded buffers are capped at 32 MiB; this is not a total-process
  or OS-codec working-memory cap.

## 2026-10-05 - Measured mixed text and image lines

- Replaced separate-line image placement with original mixed inline line building,
  baseline alignment, atomic image wrapping and line heights that contain tall images.
- Added TextMeasurer/TextMetrics and a worker-local Windows GDI font/DC cache using
  the same Segoe UI settings as painting. Portable helpers and GDI errors retain an
  approximate fallback. Existing windows-sys is reused; no package dependencies added.
- Split layout into flow grouping and inline line construction. Adjacent inline
  siblings share anonymous groups around block children; HTML spaces collapse,
  NBSP stays intact, repeated br produces blank lines and alt labels stay inline.
- Preserved UTF-8 href ranges through wrapping and added LayoutTree::order so text
  and image paint commands follow placement/source order. Emergency long-word
  splitting probes bounded prefixes instead of repeatedly measuring giant suffixes.
- Added deterministic geometry/whitespace/Unicode/long-word tests, real GDI extent
  and cache tests, a mixed-line example and native image paint/link CI smokes.
- Full CSS inline formatting, shaping/bidi/grapheme breaking and resize reflow
  remain planned; the new formatting behavior is explicitly an initial M1 subset.
- Final verification passed: rustfmt check, generated-table freshness check,
  warning-free workspace Clippy, all 77 workspace tests, startup/address/mixed-image
  paint/mixed-image-link/existing-image-link/Windows-1251-link native smokes,
  release build and release mixed-image paint/link smokes. Release EXE: 398,848
  bytes, an increase of 9,728 from 389,120; dependency packages are unchanged.

## 2026-10-05 - Retained-page resize reflow

- Added a single active PreparedDocument with DOM, effective address/MIME and shared
  image resources. Reflow rebuilds layout/paint without fetching, decoding or
  changing history. Successful navigation/back/forward/reload replaces the snapshot;
  failed loading preserves it. The startup page retains DOM without a history entry.
- Added WM_SIZE debounce, worker reflow commands and viewport-tagged results.
  Stale-width geometry is discarded and the latest size is requested after busy
  work. Reflow presentation preserves address edits, clamps scroll and rebuilds
  measured text/image hit regions; navigation still resets scroll normally.
- Added a resize example and bounded offline native smoke that changes width during
  an older in-flight reflow, checks final wrapping/raster paint and clicks an image
  link. Added source-deletion/Arc-reuse/history tests and extended native tests for
  resize debounce, scroll preservation/clamping and stale hit regions.
- Parallel checks exposed transient implausible GDI widths for short words on this
  installation. A shared per-operation GDI font gate removes the observed fault;
  OS cause is not established. A 128-render concurrent regression checks stability.
- The current DOM now remains alive beyond loading; image pixels stay Arc-shared.
  This is not a history page cache, incremental layout or semantic scroll anchoring.
  No dependency packages were added; op_browser adds an internal op_paint dependency
  for smoke geometry assertions.
- Final verification passed: rustfmt check, warning-free workspace Clippy, all 80
  workspace tests, generated-table freshness, startup/address/resize/mixed-image
  paint/mixed-image-link/Windows-1251-link native smokes, release build and release
  resize/image paint smokes. Release EXE: 417,792 bytes, an increase of 18,944 from
  398,848; dependency packages are unchanged. The new resize smoke also verifies
  an actual hyperlink destination after the geometry update.

## 2026-10-06 - CSS syntax and core stylesheet model

- Replaced the op_css placeholder with an original tokenizer and parser implemented
  without new dependency packages or a ready-made CSS engine.
- Added positioned tokens for identifiers, hashes, strings/escapes, numbers,
  percentages, dimensions, functions and CSS punctuation; comments are consumed and
  malformed comments/strings produce recoverable errors.
- Added Stylesheet, StyleRule, Declaration, Selector, CompoundSelector, SimpleSelector
  and Specificity data models. The initial selector parser supports type/universal,
  class/ID, selector lists and descendant/child combinators.
- Added declaration-list parsing for future style attributes, case normalization for
  ordinary property names, custom-property case preservation and !important extraction.
- Unsupported at-rules/selectors are explicit initial limitations and do not poison
  following valid rules. CSS is intentionally not wired to layout in this update.
- Added eight focused CSS tests. Final verification passed workspace rustfmt,
  warning-free workspace Clippy, all 88 workspace tests and the native browser
  startup/paint smoke.

## 2026-10-06 - Author style collection and selector matching

- Added op_css -> op_dom ownership for the style-resolution boundary and op_html only as
  an op_css test dependency; no third-party package was added.
- Added right-to-left selector matching for the existing type/universal/class/ID,
  compound, descendant and child subset.
- Added collection of CSS style elements and inline style attributes into a per-NodeId
  StyleMap. MatchedDeclaration retains specificity, source order, !important and
  stylesheet-vs-inline source for the upcoming cascade instead of choosing winners early.
- Selector-list declarations are stored once with the highest specificity among matching
  selectors. CSS parse errors retain their source NodeId; non-CSS style types are skipped.
- PreparedDocument now retains StyleCollection beside DOM/images. Engine exposes the
  active style map/errors for diagnostics and resize reflow keeps the same collection.
- Added five op_css matching/collection tests and one engine retention/reflow test.
  CSS still does not affect layout or pixels; cascade/computed values are the next step.
- Final verification passed workspace rustfmt, warning-free workspace Clippy, all 94
  workspace tests and the native browser startup/paint smoke.

## 2026-10-06 - Initial cascade, inheritance and computed styles

- Added ComputedStyleMap and ComputedStyle for the first resolved property subset:
  display, color, font-size and font-weight.
- Added author cascade precedence across !important, inline-vs-stylesheet source,
  specificity and source order. Invalid/unsupported values for a supported property are
  filtered before winner selection so lower-priority valid declarations remain usable.
- Added inheritance for color/font-size/font-weight and global inherit/initial/unset
  handling; display remains non-inherited unless explicitly set to inherit.
- Added initial value parsing for inline/block/none, bounded px font sizes,
  normal/bold/400/700 weights, a small named-color set and #RGB(A)/#RRGGBB(AA).
- Refined CSS hash tokenization so digit-leading values such as #123456 are accepted
  for hexadecimal colors while an ID-type flag keeps non-identifier hashes such as #123
  from being accepted as ID selectors.
- Added temporary UA defaults matching current M1 block/hidden behavior and heading
  typography so the next layout integration can preserve pages without author CSS.
- PreparedDocument now retains ComputedStyleMap beside DOM/images/author styles and
  resize reflow reuses it without reparsing, rematching or recascading CSS.
- Added six focused computed-style tests, two hash/selector conformance regressions and
  extended the engine retention test. CSS still does not change pixels until layout/paint
  consume ComputedStyleMap.
- Final verification passed workspace rustfmt, warning-free workspace Clippy, all 102
  workspace tests and the native browser startup/paint smoke.

## 2026-10-06 - Computed CSS reaches layout and native paint

- Connected the retained ComputedStyleMap to op_layout and op_paint so author CSS now
  changes native Win32 pixels instead of stopping after style resolution.
- display:none skips element subtrees, display:block creates a flow boundary, and
  display:inline remains in the surrounding inline flow.
- Reworked inline line construction to preserve per-run computed font size, weight and
  RGBA text color. Differently sized runs share one measured baseline with images.
- TextBox now carries color; op_paint composites alpha text colors over the current white
  page background and emits the resulting native text color.
- Preserved the existing LinkSpan/hit-testing path and native default blue for hyperlink
  glyphs/underlines; author link color remains an explicit temporary limitation.
- Added an end-to-end engine regression proving CSS size/weight/color/display reach paint,
  plus a paint regression for alpha compositing. Workspace total is now 104 tests.
- Added `examples/css/index.html` and styled the built-in start page so the supported CSS
  subset is visible immediately in a normal release launch.
- Updated project plan, code graph/slices, README, development workflow and CSS/rendering/
  inline-layout wiki pages for the new end-to-end rendering path.
- Final verification passed rustfmt, warning-free workspace Clippy, all 104 workspace
  tests, normal startup smoke and a CSS-demo smoke producing 13 paint commands.
- Rebuilt `target/release/op_browser.exe`; this build is 495,616 bytes.

## 2026-10-06 - External author stylesheet loading

- Added bounded `<link rel="stylesheet">` discovery during page preparation and connected
  loaded external CSS to the existing author cascade at each link node's DOM source order.
- Added local/file/data/HTTP(S) stylesheet loading in op_net with a dedicated Stylesheet
  resource kind, CSS Accept header, MIME validation, redirect/source policy and byte errors.
- Added CSS text decoding with BOM -> transport/data charset -> initial `@charset` -> UTF-8
  selection using the owned UTF-8/UTF-16/Windows-1251/Windows-1252 decoder.
- External stylesheet failures are nonfatal; duplicate resolved sources reuse fetched CSS.
  Current document bounds are 32 link nodes, 8 requests, 1 MiB per stylesheet, 2 MiB
  decoded CSS total and a 10 second stylesheet-discovery guard.
- The initial link activation subset accepts normal stylesheet rels for empty/all/screen
  media, skips alternate/disabled/print and rejects non-CSS type attributes.
- Added local and loopback-HTTP end-to-end regressions proving external CSS reaches native
  paint, later embedded rules override linked CSS, and resize reflow retains styles after
  the original local HTML/CSS files have been deleted.
- Updated `examples/css/index.html` to load the new `examples/css/theme.css` fixture and
  demonstrate source-order override behavior; the start page now advertises external CSS.
- Added `wiki/Stylesheet-Loading.md` and updated project plan, code graph/slices, README,
  development instructions, CSS foundation, rendering pipeline and wiki navigation.
- Deliberate limits remain: no `@import`, general media queries, `<base>` stylesheet URL
  semantics, CSS `url(...)` resources, integrity/CORS/CSP handling or cross-document cache.
- Final verification passed rustfmt, warning-free workspace Clippy, all 112 workspace tests,
  normal startup smoke and the external-CSS demo smoke with 14 paint commands.
- Rebuilt `target/release/op_browser.exe`; this build is 518,144 bytes.

## 2026-10-06 - Initial CSS block box model

- Extended ComputedStyle with non-inherited background-color, margin/padding edges and a
  uniform initial border value while preserving the existing text/display inheritance path.
- Added `margin` and `padding` shorthands with 1-4 nonnegative px/zero values, plus
  `background-color`, `border: none`, and `<px> solid <color>` parsing/cascade support.
- Moved temporary h1-h6 and paragraph/list vertical spacing into computed UA margins so
  author margins and browser defaults now enter the same block geometry path.
- Reworked op_layout block flow to compute margin -> border -> padding -> content geometry,
  propagate the reduced content width to nested blocks/inline lines/images, and emit
  BoxDecoration records for visible block backgrounds and solid borders.
- op_paint now expands BoxDecoration into a background FillRect and four solid-border side
  FillRects before text/images; Win32 remains a native drawing backend rather than CSS logic.
- Added deterministic computed-style, layout, paint and engine regressions for shorthand
  expansion/global keywords, UA-margin override, nested content coordinates and final paint.
- Updated the built-in start page and external CSS demo with visible nested box-model panels;
  the CSS demo smoke now produces 26 paint commands.
- Added `wiki/CSS-Box-Model.md` and updated project plan, code graph/slices, README,
  development instructions, CSS/rendering/inline-layout wiki pages and wiki navigation.
- Current limits are explicit: ordinary non-replaced block boxes only, no margin collapsing,
  side longhands, width/height, auto/percent/em sizing, negative margins, inline box
  fragments/decorations, replaced-element box decoration, radii/shadows or full stacking.
- Final verification passed rustfmt, warning-free workspace Clippy, all 117 workspace tests,
  normal startup smoke, the 26-command CSS box demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 528,384 bytes.

## 2026-10-06 - Expanded CSS block sizing and margin collapse

- Replaced the initial px-only uniform box representation with owned CSS used-value types
  for length/percentage, auto margins, independent margin/padding edges, independent border
  edges and content-box/border-box sizing.
- Added margin/padding side longhands, border side shorthands, border-width/style/color and
  all corresponding side longhands. Shorthand and longhand candidates compete through the
  normal cascade key instead of a fixed application order.
- Added width/height, min/max width/height and box-sizing values. Used block width now handles
  percentages, auto horizontal margins, min/max constraints, negative margins and centered
  fixed/percentage-width blocks.
- Expanded length parsing to px, percent, em/rem and CSS absolute units (in/cm/mm/Q/pt/pc),
  plus font-size percentage/absolute/relative keywords. Current rem uses the initial root
  baseline; percentage heights remain auto-like without a definite containing height.
- Added border width keywords thin/medium/thick, currentColor, per-side widths/colors and
  side-specific display-list FillRect painting. Border styles currently support none/solid.
- Added adjacent sibling vertical margin collapsing with CSS positive/negative arithmetic.
  Whitespace-only text between block siblings no longer creates an anonymous line that would
  break collapse. Parent/child and empty-block collapsing remain explicit later work.
- Added deterministic CSS, layout, paint and engine regressions for cascade competition,
  unit conversion, percent/min/max width, auto centering, border-box height, per-side paint,
  negative margins and sibling margin collapse.
- Updated the built-in start page and CSS demo with centered percentage boxes, min/max width,
  percent/em padding, box-sizing, independent border sides and a visible margin-collapse case.
  The CSS demo smoke now produces 35 paint commands.
- Updated project plan, code graph/slices, README, development docs and CSS/rendering/layout
  wiki pages to describe the expanded behavior and remaining limits precisely.
- Final verification passed rustfmt, warning-free workspace Clippy, all 123 workspace tests,
  normal startup smoke, the 35-command expanded CSS demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 548,352 bytes.

## 2026-10-06 - Expanded CSS selector matching

- Extended the selector AST with attribute selectors, attribute match operators and explicit
  ASCII case flags, plus adjacent/general sibling combinators and initial pseudo-class nodes.
- Added `[attr]`, `=`, `~=`, `|=`, `^=`, `$=`, `*=` matching with `i`/`s` flags. Attribute
  names follow HTML ASCII-insensitive lookup while values remain case-sensitive unless `i`.
- Added `+` and `~` right-to-left matching over element siblings, correctly ignoring text
  nodes between elements instead of treating DOM indentation as a CSS sibling.
- Added `:root`, `:first-child`, `:last-child`, `:only-child`, `:empty` and `:link` matching.
  Attributes and pseudo-classes contribute class-column specificity.
- Added parser/matcher regressions for every attribute operator, flags, sibling relations,
  structural pseudos, :empty whitespace semantics and specificity, plus an engine regression
  proving the expanded selectors reach native display-list text/background output.
- Updated the CSS demo with attribute + adjacent sibling, general sibling + suffix matching
  and a visible :empty block; the demo smoke now produces 44 paint commands.
- Updated the start page, project plan, code graph/slices, README and CSS syntax wiki with the
  expanded selector surface and explicit remaining functional-pseudo/pseudo-element limits.
- Final verification passed rustfmt, warning-free workspace Clippy, all 127 workspace tests,
  normal startup smoke, the 44-command selector demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 564,224 bytes.

## 2026-10-06 - Functional CSS colors

- Reworked supported color parsing through one shared CssColor value path used by text,
  backgrounds and border color/shorthand parsing instead of property-specific color logic.
- Added legacy comma and modern space/slash `rgb()`/`rgba()` syntax with numeric or percentage
  channels, number/percentage alpha and CSS-style output clamping.
- Added legacy/modern `hsl()`/`hsla()` with percentage saturation/lightness, alpha and hue in
  unitless degrees, deg, grad, rad or turn; HSL is converted to sRGB computed channels.
- Expanded named colors to the CSS basic set plus aliases and `rebeccapurple`; transparent
  and existing #RGB(A)/#RRGGBB(AA) remain supported.
- Updated border component splitting so functional colors remain one top-level value inside
  `border`, per-side border shorthands and one-to-four `border-color` lists.
- Added computed-style regressions covering legacy/modern functional syntax, clamping,
  functional border shorthands/lists, alpha and multiple hue units, plus a full engine test
  proving rgb/hsl reach text/background/border native display-list output.
- Updated the built-in start page and CSS demo with visible rgb/rgba/hsl functional colors;
  the CSS demo smoke now produces 52 paint commands.
- Updated project plan, code slices/graph, README and CSS syntax wiki with the shared functional
  color path and remaining advanced Color 4 / layered alpha limitations.
- Final verification passed rustfmt, warning-free workspace Clippy, all 129 workspace tests,
  normal startup smoke, the 52-command functional-color demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 571,904 bytes.

## 2026-10-06 - Text alignment and line-height geometry

- Added inherited `text-align` values start/end/left/right/center to ComputedStyle and
  carried alignment into the inline formatter instead of treating it as paint-only metadata.
- Each completed wrapped/explicit-break line now computes its remaining content-box width and
  applies the requested horizontal alignment before TextBox/ImageBox placement.
- Added inherited `line-height` support for normal, unitless multipliers, percentages and
  CSS length units. Unitless values remain multipliers across inheritance; percentages and
  lengths compute to px and now drive the actual line strut/ascent/descent geometry.
- Expanded font-weight parsing to numeric 1-1000 plus bolder/lighter. The current GDI text
  backend still exposes only normal/bold faces, so weights are deliberately mapped onto those
  two available rendering buckets until variable/multiweight font selection is implemented.
- Added deterministic computed-style and layout regressions plus an Engine display-list test
  proving center/right x coordinates and an exact 40px line-height survive to native paint.
- Updated the built-in start page and CSS demo with centered/right-aligned multi-line panels,
  unitless/fixed line-height and numeric font weights; the demo smoke now emits 66 commands.
- Updated project plan, code graph/slices, README and CSS/rendering/inline-layout wiki pages.
- Final verification passed rustfmt, warning-free workspace Clippy, all 132 workspace tests,
  normal startup smoke, the 66-command CSS demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 576,000 bytes.

## 2026-10-06 - Font style, text decoration and white-space modes

- Added inherited `font-style: normal|italic|oblique`; italic/oblique now select the same
  italic GDI face during both native measurement and paint, with worker font-cache keys
  extended by style so text geometry matches the rendered face.
- Added initial `text-decoration` / `text-decoration-line` handling for `none`, `underline`
  and `line-through` combinations. TextBox and PaintCommand now carry decoration flags;
  Win32 draws measured decoration segments for normal/link runs instead of keeping the state
  as parser-only metadata.
- Added `white-space: normal|nowrap|pre|pre-wrap|pre-line` to the owned line formatter.
  Newline preservation, ASCII-space collapsing/preservation and soft wrapping now depend on
  the computed mode; preserved tabs currently expand to four spaces.
- Added UA defaults for b/strong, i/em, u, s/strike/del and pre so common semantic HTML uses
  the same computed-style path without separate renderer special cases.
- Added deterministic computed-style/layout/Engine regressions covering inheritance, UA
  defaults, nowrap, preserved spaces/newlines, italic and decoration display-list flags.
  Native Windows tests continue to pass with italic font creation and decoration painting.
- Updated the built-in start page and CSS demo with italic, underline/line-through, pre-wrap
  and nowrap examples; the CSS demo smoke now emits 85 paint commands.
- Updated project plan, code slices/graph, README and CSS/rendering/inline-layout wiki pages.
- Deliberate limits remain: oblique maps to italic, decoration color/style/thickness are not
  implemented, decoration propagation is simplified, tab-size is fixed, inline replaced
  elements do not fully honor nowrap, and full Unicode/grapheme/bidi breaking remains later.
- Final verification passed rustfmt, warning-free workspace Clippy, all 135 workspace tests,
  native Windows tests, normal startup smoke, the 85-command CSS demo smoke and release build.
- Rebuilt `target/release/op_browser.exe`; this build is 583,680 bytes.

## 2026-10-06 - Text transform and character/word spacing

- Added inherited `letter-spacing` and `word-spacing` computed values with normal/global
  keywords plus signed CSS lengths; word-spacing also accepts percentages against the
  current computed font size in this initial subset.
- Added inherited `text-transform: none|uppercase|lowercase|capitalize`. Transform runs
  before measurement and final TextBox/link-span construction, so Unicode expansions such
  as `ß -> SS` produce valid transformed UTF-8 link byte ranges instead of stale offsets.
- Inline layout now includes letter/word spacing in measured run widths, wrapping, text-align
  offsets and final TextBox geometry. Positive and negative spacing therefore affect real
  line breaking rather than only painter metadata.
- PaintCommand carries the same spacing values. Win32 draws nonzero-spaced text per Unicode
  scalar while keeping returned segment/link widths anchored to whole-run GDI measurement
  plus the CSS spacing adjustment; decoration widths follow the spaced segment bounds.
- Added computed/layout/Engine regressions for inheritance, em/%/negative spacing,
  uppercase/lowercase/capitalize, transformed Unicode text and link byte-range preservation.
- Updated the built-in start page and CSS demo with uppercase/capitalize plus positive and
  negative spacing examples; the CSS demo smoke now emits 99 paint commands.
- Updated project plan, code graph/slices, README and CSS/rendering/inline-layout wiki pages.
- Deliberate limits remain: capitalize uses whitespace word starts instead of full locale/
  context-sensitive CSS rules, word spacing targets processed ASCII spaces, and per-scalar
  GDI paint can differ slightly from whole-run kerning used as the layout width baseline.
- Final verification passed rustfmt, warning-free workspace Clippy, all 138 workspace tests,
  native Windows tests, normal startup smoke, the 99-command CSS demo smoke and release build.
- Rebuilt `target/release/op_browser.exe`; this build is 596,992 bytes.

## 2026-10-06 - Inline box fragments

- Added initial inline fragment geometry for non-replaced inline elements with computed
  `background-color`, padding and solid per-side borders. Horizontal padding/borders now
  participate in fitting, wrapping and text-align instead of painting over neighboring text.
- Wrapped decorated spans emit independent per-line BoxDecoration records through the same
  platform-neutral block decoration path, so op_paint/Win32 did not need a second bespoke
  inline painting backend.
- Vertical padding/borders enlarge the safe line box in this initial implementation to avoid
  fragment paint overlapping adjacent lines; text glyph baselines remain aligned normally.
- Inline box identity includes the source NodeId, so adjacent elements with identical CSS stay
  separate. Undecorated nested inline text such as b/em/a keeps the outer active decoration.
- Added deterministic layout regressions for wrapping fragments, exact left border+padding
  geometry, nested bold continuity and distinct adjacent equal-style spans, plus an Engine
  regression proving background/border FillRects and text offsets reach the display list.
- Updated the built-in start page and CSS demo with padded bordered inline chips; the CSS demo
  smoke now emits 119 paint commands.
- Updated project plan, README, code graph/slices and CSS/rendering/inline-layout wiki pages.
- Deliberate limits remain: only one decorated inline ancestor is represented at once, a nested
  decorated inline replaces the outer decoration for that nested run, inline images do not yet
  inherit fragment decoration, and wrapped fragments currently clone horizontal edges rather
  than implementing `box-decoration-break: slice` semantics.
- Final verification passed rustfmt, warning-free workspace Clippy, all 141 workspace tests,
  normal startup smoke, the 119-command CSS demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 607,232 bytes.

## 2026-10-06 - Functional pseudo-classes and background shorthand

- Added recursive functional selector AST/matching for `:is()`/`:where()`/`:not()` using the
  existing right-to-left Selector engine instead of a separate special-case matcher.
- Implemented specificity rules for the new functions: `:is()` and `:not()` contribute the
  maximum specificity of their selector arguments, while `:where()` contributes zero.
- Added `:nth-child(An+B)` parsing/matching for integers, odd/even, `n`, signed coefficients
  and offsets such as `2n+1` and `-n+4`; matching counts element siblings only.
- Fixed selector-list comma splitting so commas nested inside functional pseudos no longer
  split the outer author selector list.
- Added a color-only `background` shorthand subset supporting CSS colors, `transparent`,
  `none` and global keywords. It competes with `background-color` through the normal cascade
  key instead of declaration-type application order.
- Added parser, specificity, matcher, computed-cascade and Engine regressions. The Engine test
  combines `:is + :not + :nth-child + :where` with `background:#eef2ff` and proves selected
  inline fragments reach native display-list text/background commands.
- Updated the built-in start page and CSS demo with functional-selector/background shorthand
  examples; the CSS demo smoke now emits 133 paint commands.
- Updated README, project plan, code graph/slices and CSS/rendering wiki pages.
- Deliberate limits remain: functional selector lists are currently strict rather than
  forgiving, `:nth-child(... of selector)` is not parsed, pseudo-elements are not implemented,
  and `background` currently accepts only a color/none/global value rather than image/position/
  repeat/size/layer syntax.
- Final verification passed rustfmt, warning-free workspace Clippy, all 145 workspace tests,
  normal startup smoke, the 133-command CSS demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 615,936 bytes.

## 2026-10-06 - Generated ::before / ::after content

- Added terminal `::before` and `::after` pseudo-element selector targets. They contribute
  type-level specificity and must terminate the selector instead of masquerading as DOM nodes.
- Split author style storage into host NodeId buckets and `(NodeId, PseudoElement)` buckets, so
  mixed rules such as `.note, .note::before` cascade independently for the real element and
  generated pseudo target.
- Added `ComputedPseudoStyle { style, content }`. Generated pseudos inherit host text properties,
  then apply their own author declarations through the normal importance/specificity/source-order
  cascade.
- Added the first `content` value subset: one or more quoted strings concatenate into generated
  text; `none`/`normal` suppress generation. Invalid unsupported values do not hide a lower valid
  declaration.
- Routed generated text through the existing inline formatter before/after real DOM children.
  It therefore shares wrapping, line-height, transforms, spacing, colors and native text paint.
- Pseudo inline decoration uses `(NodeId, PseudoElement)` identity, so its background/padding/
  solid border stays separate from an identically styled host fragment while reusing the normal
  BoxDecoration -> FillRect paint path.
- Generated text inside a link inherits its href and the existing hit-test path. Initial
  `display:block` support forces a line boundary; full virtual block-box geometry is deferred.
- Tightened functional pseudo parsing so pseudo-elements inside `:is()`/`:where()`/`:not()` are
  explicitly rejected rather than silently matched as the host element in the current strict
  selector-list subset.
- Added parser, author-bucket, computed-style, layout-geometry and Engine display-list regressions,
  including exact generated ordering (`before < DOM text < after`) and pseudo padding/border paint.
- Updated the built-in start page and CSS demo with visible generated-content examples; the CSS
  demo smoke now emits 141 paint commands.
- Updated README, project plan, code graph/slices and CSS/rendering/inline-layout wiki pages.
- Deliberate limits remain: `content:attr()`/counters/quotes/images are not implemented, empty
  generated strings do not yet materialize a decorated box, replaced elements do not receive
  generated pseudos, and generated `display:block` is not yet a full virtual block formatting box.
- Final verification passed rustfmt, warning-free workspace Clippy, all 150 workspace tests,
  normal startup smoke, the 141-command CSS demo smoke and optimized release build.
- Rebuilt `target/release/op_browser.exe`; this build is 626,688 bytes.

## 2026-10-06 - CSS custom properties and var()

- Added inherited, case-sensitive CSS custom properties using the existing author cascade,
  including `!important`, specificity and source-order winner selection for `--name` values.
- Added per-element and per-pseudo `CustomPropertyMap` snapshots in `ComputedStyleMap` so
  computed custom values remain available for inheritance, diagnostics and resize reflow.
- Custom property values are resolved on the element where they are computed. An inherited
  value such as `--frozen:var(--accent)` therefore keeps the parent's resolved token value even
  when a descendant overrides `--accent`.
- Added recursive `var(--name, fallback)` substitution with nested fallbacks, arbitrary token
  payloads and simple dependency-cycle invalidation before supported normal-property parsing.
- `initial` removes a custom property; `inherit` and `unset` reuse the parent's computed custom
  value in this initial subset.
- `var()` now feeds the existing parsers for colors, lengths, shorthands, borders, padding,
  sizing, font properties and generated `content` instead of requiring property-specific hooks.
- Pseudo-elements inherit the host custom-property environment and may add/override their own
  custom properties before resolving `content` and normal pseudo styles.
- Added regressions for custom-property cascade/`!important`, resolved-value inheritance,
  nested fallbacks, simple cycles, pseudo inheritance/overrides and full Engine display-list
  propagation through text/background/border paint.
- Updated the built-in start page and `examples/css` with visible inherited-variable examples;
  the CSS demo smoke now emits 149 paint commands.
- Updated README, project plan, code graph/slices and CSS/rendering wiki documentation.
- Deliberate limits remain: unresolved `var()` declarations currently reuse OPBrowser's existing
  invalid-value filtering and may expose a lower valid candidate instead of full CSS
  invalid-at-computed-value-time behavior; complete dependency-graph cycle semantics are also
  deferred.
- Final verification passed rustfmt, warning-free workspace Clippy, all 154 workspace tests,
  normal startup smoke, the 149-command CSS demo smoke and optimized release build. The first
  release attempt was blocked only because an older `target/release/op_browser.exe` process was
  still running; that workspace process was stopped and the rebuild then passed.
- Rebuilt `target/release/op_browser.exe`; this build is 655,360 bytes.

## 2026-10-06 - Generated attr() and CSS counters

- Expanded generated `content` beyond quoted strings with `attr(name)`, `counter()` and
  `counters()` function parsing. Mixed strings/functions concatenate into one final pseudo text
  payload before layout.
- `attr()` reads the originating element's DOM attributes case-insensitively for HTML names;
  a missing attribute contributes an empty string in this initial subset.
- Added initial `counter-reset`, `counter-set` and `counter-increment` parsing after custom-property
  `var()` substitution. Counter properties use the existing author cascade winner order and accept
  explicit integer values with CSS-like reset/set/increment defaults.
- Added a scoped CounterContext with per-name value stacks. Resets created by an element remain
  visible to following siblings in that parent group, descendant-created scopes are truncated
  when leaving the group, while increments to existing outer counters remain visible.
- `::before` counter/content work now runs before child traversal and `::after` runs after completed
  child traversal, so after-content can observe counter increments performed by descendants.
- Added generated counter formatting for decimal, decimal-leading-zero, lower/upper alpha/latin and
  lower/upper roman styles. `counters(name, separator)` joins all active reset-stack values.
- Added CSS regressions for attribute content, sibling/nested counter scopes, `counter-set`,
  `counters()` and formatter edge cases plus an Engine display-list regression proving attr/counter
  text reaches native painting with pseudo colors/weight intact.
- Updated the built-in start page and `examples/css` with visible counter demos; the CSS demo smoke
  now emits 168 paint commands.
- Updated README, project plan, code graph/slices and CSS/inline/rendering wiki documentation.
- Deliberate limits remain: typed/fallback `attr()` syntax, custom `@counter-style`, quote keywords,
  generated `url()` images and the remaining counter-scope edge cases are deferred. Generated
  `display:block` is still an initial line-boundary approximation rather than a full pseudo block.
- Final verification passed rustfmt, warning-free workspace Clippy, all 158 workspace tests,
  normal startup smoke, the 168-command CSS demo smoke and optimized release build. The first
  release attempt was blocked only by a running `target/release/op_browser.exe`; that workspace
  process was stopped and the rebuild then passed.
- Rebuilt `target/release/op_browser.exe`; this build is 676,864 bytes.

## 2026-10-06 - CSS quotation marks and generated-state visibility

- Added retained ComputedQuotes host/pseudo values with inherited auto/none/string-pair
  cascade and var() substitution. Auto currently uses deterministic English Unicode pairs;
  language-specific selection is deferred.
- Added generated open-quote/close-quote/no-open-quote/no-close-quote commands, shared
  document-order nesting, deepest-pair repetition and safe unmatched closing behavior.
- Added UA before/after content for HTML q elements, overridable by author content/style.
- Content candidate validation is separate from quote emission, so losing or invalid
  declarations cannot change nesting. Pseudo counter operations now require emitted content.
- Hidden subtrees, hidden/absent pseudos and unsupported img/br pseudos no longer mutate
  generated quote/counter state that can affect later visible content.
- Added four CSS regressions for inheritance/overrides, var(), cascade, nesting, none,
  silent commands, underflow and hidden-state exclusion, plus an Engine regression proving
  exact Unicode order, generated link spans/colors and stable retained resize reflow.
- Added visible nested quotation examples to the startup page and external CSS demo;
  updated README, plan, code graph/slices and CSS/inline/rendering wiki pages.
- Final verification passed rustfmt, warning-free workspace Clippy, all 163 workspace tests,
  normal startup smoke, the 175-command CSS demo smoke and optimized workspace release build.

## 2026-10-06 - Real generated block geometry

- Replaced pseudo display:block line-boundary approximation with shared BlockContent handling
  for ordinary DOM children and retained generated text, without creating synthetic DOM nodes.
- Generated blocks honor dimensions/min/max, percentage widths, box-sizing, auto/negative
  margins, padding, independent solid borders, background and normal inline wrapping/alignment.
- Empty generated block strings now create real sized/decorated boxes without invented glyphs;
  empty inline decoration and generated image content remain later work.
- Corrected ordinary/generated definite block-height geometry: overflowing text no longer
  expands the prescribed flow/background/border height. Existing parent/child and empty-block
  margin collapsing and percentage-height limitations remain explicit.
- Added three layout regressions for precise geometry, empty min/max boxes, adjacent pseudo
  margin collapse and overflowing definite heights, plus an Engine regression for FillRect,
  pseudo link spans and stable retained resize reflow.
- Updated built-in start page, external CSS demo, README, plan, graph/slices and relevant wiki.
- Final verification passed rustfmt, warning-free workspace Clippy, all 167 workspace tests,
  startup/CSS demo native paint smokes and optimized workspace release build.

## 2026-10-06 - Custom-property dependency cycles and expansion budgets

- Added op_css::custom as the owned dependency/substitution module. A directed graph includes
  all var() references, including unused fallback branches; iterative Kosaraju SCC traversal
  invalidates exactly cyclic components before dependency-order value resolution.
- Self-referencing variables cannot rescue themselves using a fallback. Noncyclic consumers
  can still recover from an invalid dependency with their own fallback. Resolved inherited
  token streams remain frozen and do not create false descendant cycles.
- Removed recursive dependency resolution, allowing 10,001-variable chains without native
  stack growth. Fallback nesting remains separately bounded at 64 levels.
- Added pre-clone expansion limits: 16,384 tokens and 256 KiB token storage per value, with
  2 MiB retained resolved custom-value storage per element/pseudo. Over-budget values become
  invalid and consumer fallbacks remain usable. No infrastructure dependency was added.
- Accepted valid empty custom values (including important empty values), retained empty-token
  substitution semantics, and rejected reserved bare -- names / empty normal declarations.
- Added graph/cycle/inheritance/empty-value regressions, long-chain/exponential/payload/total
  storage/fallback-depth tests and an Engine paint/reflow regression for recovered values.
- Updated README, project plan, graph/slices and CSS/rendering wiki documentation.
- Normal-property invalid-at-computed-value-time winner behavior remains the next separate
  cascade correction; this update does not claim complete custom-property conformance.
- Final verification passed rustfmt, warning-free workspace Clippy, all 175 workspace tests,
  startup/CSS demo native paint smokes and optimized workspace release build.

## 2026-10-06 - Invalid computed var() values preserve cascade priority

- Computed MatchedDeclaration copies now retain value_from_var priority. Missing variables,
  empty substitutions, over-budget expansion and wrong property grammar become unset instead
  of exposing older declarations; inherited/non-inherited resolution reuses existing rules.
- Applied the rule to ordinary supported properties, margin/padding/border/background and
  text-decoration shorthand components, generated content, quotes and counter operations.
  Later component declarations still override earlier invalid shorthands by normal priority.
- Validated var() syntax before author cascade, including malformed unused fallback branches.
  Literal parse-time invalid values retain their existing lower-valid-value behavior.
- Added inheritance/initial-value, important/inline/source-order, empty-value, shorthand,
  pseudo-state and parser regressions. A table-driven check compares all 52 ordinary supported
  style property names against explicit unset for missing/wrong-type/empty substitutions.
- Added Engine paint/reflow coverage and a visible external CSS demo explaining recovered
  inherited color and initial transparent background. Updated plan, README, graph/slices/wiki.
- Broader custom-property grammar, registration/animation taint and unsupported CSS properties
  remain outside this milestone; no complete CSS conformance claim is made.
- Final verification passed rustfmt, warning-free workspace Clippy, all 181 workspace tests,
  startup/CSS demo native paint smokes and optimized workspace release build.

## 2026-10-06 - Forgiving selector lists and filtered nth sibling indexing

- Added NthSelector expression/of/from_end AST data and nth-last-child support. Optional strict
  of selector lists use the existing complex-selector matcher to filter inclusive element
  siblings before indexing, counting union matches only once and ignoring text nodes.
- Nth specificity adds one pseudo-class and the maximum filter argument specificity,
  independent of which branch matches. Negative/zero coefficients and reverse indexing work.
- Added forgiving is/where branch recovery, including unsupported/malformed/pseudo-element
  branches and empty/all-invalid lists that match nothing. Not/of/top-level lists stay strict.
- Replaced An+B whitespace concatenation with token-aware integer/n-ident/n-dimension grammar;
  malformed signs, separated coefficients, decimals, exponent forms and overflow are rejected.
- Bounded selector function nesting at 64 levels before recursive parsing/matching.
- Added parser, specificity, strict/forgiving recovery, An+B boundary and computed matching
  regressions plus Engine generated-text/native-paint/retained-reflow verification.
- Added a visible external CSS demo and updated README, plan, graph/slices and CSS/rendering wiki.
- Final verification passed rustfmt, warning-free workspace Clippy, all 186 workspace tests,
  startup smoke, the 195-command CSS demo smoke and optimized workspace release build.

## 2026-10-06 - Empty generated and ordinary inline decorations

- Added EmptyInline items to the original line formatter. Decorated empty pseudo strings and
  ordinary childless inline elements reserve horizontal padding/border edges, contribute
  font/vertical-edge line metrics, and emit BoxDecoration without fabricated TextBox glyphs.
- Empty boxes wrap as indivisible edge payloads, honor nowrap and participate in text-align.
  Their node/pseudo identities preserve separate before/after decorations.
- Undecorated empty pseudos do not introduce phantom line items; empty descendants inheriting
  an ancestor decoration do not duplicate that ancestor's edges. Whitespace-only decorated
  content and simultaneous nested decoration stacks remain later work.
- Added four layout regressions for exact edge positioning/alignment/line extents, wrapping/
  nowrap, standalone decorated lines and ordinary empty spans, plus Engine FillRect/reflow
  verification that no empty Text paint commands are introduced.
- Added a visible external CSS demo and updated README, plan, graph/slices and relevant wiki.
- Final verification passed rustfmt, warning-free workspace Clippy, all 191 workspace tests,
  startup smoke, the 213-command CSS demo smoke and optimized workspace release build.

## 2026-10-06 - Typed structural CSS selectors

- Added first-of-type, last-of-type and only-of-type matching over same-tag inclusive element
  siblings, excluding text and intervening other element types from typed positions.
- Added nth-of-type/nth-last-of-type through NthSelector same_type metadata, sharing the
  existing token-aware An+B parser, i64 indexing arithmetic and forward/reverse counting.
- All five contribute ordinary pseudo-class specificity. Typed nth functions reject of lists;
  namespace-aware matching remains outside the current HTML-only selector subset.
- Added parser/specificity/invalid-argument and mixed-sibling computed-style regressions plus
  Engine tests for pseudo text, color/weight and stable retained resize reflow.
- Added an external CSS demo and updated README, plan, graph/slices and CSS/rendering wiki.
- Final verification passed rustfmt, warning-free workspace Clippy, all 194 workspace tests,
  startup smoke, the 224-command CSS demo smoke and optimized workspace release build.

## 2026-10-06 - Computed hyperlink presentation

- Moved blue/underline link defaults into computed UA styling for anchors with href, before
  author cascade; anchors without href inherit ordinary text presentation.
- GDI now paints linked glyphs and decorations with the same computed color/flags as other
  text. LinkSpan and measured click regions retain their existing navigation behavior.
- Added UA/author/inheritance, generated/nested link text and retained reflow regressions;
  real GDI pixel tests verify red glyphs, optional underline and retained hit regions.
- Updated mixed image/link layout expectations for distinct presentation runs, preserving
  exact shared baselines, contiguous advances and linked failed-image alt text.
- Added a visible author-styled link/pseudo prefix to the CSS demo and updated documentation.
- Final verification passed rustfmt, warning-free workspace Clippy, all 197 workspace tests,
  startup/CSS demo smoke (225 paint commands), native styled-link navigation smoke and the
  optimized workspace release build.

## 2026-10-06 - CSS URL tokenization foundation

- Added owned Url/BadUrl tokens, separating unquoted URL syntax from quoted url()/String
  functions. URL payloads preserve address/data punctuation and decode CSS escapes.
- Added bounded recovery through unescaped closing parentheses, rejection of invalid URL
  characters/whitespace/newline escapes and EOF value retention with byte-offset diagnostics.
- BadUrl/BadString now invalidate complete declarations, including custom properties and
  unused var() fallbacks. URL payloads count toward existing custom-value storage limits.
- Added span/escape/data/empty/quoted/bad/EOF recovery and declaration/custom-budget tests.
  Updated syntax documentation, key-type graph, feature slice and project plan.
- Generated URL image loading and stylesheet-relative resource bases remain next steps.
- Final verification passed rustfmt, warning-free workspace Clippy, all 202 workspace tests,
  startup/CSS demo smoke (225 paint commands) and optimized workspace release build.

## 2026-10-06 - CSS resource source provenance

- MatchedDeclaration now retains the source style/link NodeId or inline-styled element;
  CollectedRule carries stylesheet provenance through normal and pseudo matching.
- External stylesheet discovery caches full LoadedStylesheet values and retains effective
  addresses after redirects per link NodeId beside text. PreparedDocument retains this map
  across reflow; Engine exposes active_stylesheet_address() for inspection/resource lookup.
- Added declaration-origin coverage across embedded/linked/inline and before/after buckets.
  A bounded loopback HTTP regression verifies redirected bases, duplicate-link reuse and
  stable resize reflow without new requests.
- Updated README, project plan, graph/slices and stylesheet/reflow wiki.
- Final verification passed rustfmt, warning-free workspace Clippy, all 204 workspace tests,
  startup/CSS demo smoke (225 paint commands) and optimized workspace release build.

## 2026-10-06 - Generated CSS URL image content

- Added ordered GeneratedContentItem Text/Image(url,style_node) lists beside pseudo textual
  inspection values. Quoted/unquoted URLs mix with strings, quotes, attrs and counters;
  invalid quoted URL grammar is excluded from cascade candidates.
- PageImages keeps DOM resources by NodeId and generated resources by host/pseudo/item index.
  One worker loader shares source policy, successful/failed cache and all candidate/request/
  encoded/pixel/time bounds. Computed display:none subtrees/pseudos do not load resources.
- CSS image bases use the consuming declaration's effective stylesheet address after
  redirects; embedded/inline sources use the document. var() URLs resolve at consumption.
- Generated images use intrinsic baseline/atomic wrapping/width fitting and block content,
  inherit anchor href for native clicks and preserve Arc pixels across reflow. Missing
  resources add no inline image while surrounding content remains.
- Added parser/computed ordering/provenance, layout geometry and source integration tests
  covering redirected CSS, local consumer bases, mixed DOM/generated cache/budgets, hidden/
  blocked/failed URLs, native image links and reflow after deleting source files.
- Added an original local CSS image fixture and updated plan, graph/slices, README and wiki.
  Full replaced sizing/CSS image sizing, gradients/modifiers and content alt syntax remain later.
- Final verification passed rustfmt, warning-free workspace Clippy, all 209 workspace tests,
  startup/CSS smoke (225 commands), generated-image smoke (20 commands), native generated
  image-only link navigation and optimized workspace release build.

## 2026-10-06 - Decorated DOM image inline boxes

- Image formatter items retain InlineStyle and their own DOM image InlineBoxStyle.
  Padding/solid border edges participate in atomic wrapping, text alignment and width fitting.
- Image border-box bottoms align to the text baseline; vertical edges expand safe line ascent.
  Precise background/border BoxDecorations paint before the raster with matching offsets.
- Image items now honor nowrap/pre soft-wrap suppression instead of always wrapping.
  Generated anonymous images retain intrinsic geometry without duplicating pseudo/ancestor boxes.
- Added exact edge/baseline/order/wrap/nowrap/fit regressions and an Engine paint/link/reflow
  test. Added a decorated image to the CSS fixture and updated plan, graph/slices, README/wiki.
- Native image click regions still cover raster pixels; generated replaced sizing/decorations,
  nested ancestor box stacks and CSS image dimensions remain next steps.
- Final verification passed rustfmt, warning-free workspace Clippy, all 212 workspace tests,
  startup smoke, decorated/generated image smoke (25 commands), native image-link navigation
  and optimized workspace release build.

## 2026-10-06 - Computed CSS DOM image sizing

- Moved bounded HTML image width/height attributes into computed pre-author hints. Author
  CSS, auto/global keywords and invalid computed var() winners override/reset those hints.
- DOM image content dimensions now resolve CSS percentage widths, font-relative lengths,
  definite heights and content-vs-border-box sizes before decorated inline placement.
- Added op_layout::replaced intrinsic/explicit/auto ratio sizing and min/max constraints.
  Compatible both-auto limits preserve ratio; conflicts/explicit sides can stretch. Minimum
  constraints win over smaller maxima. The existing viewport/4096-height fitting policy
  runs afterward and can shrink below CSS minima; percentage heights remain auto-like.
- Added source-cascade regressions, a 12-case actual-layout size table and pure geometry
  regressions for intrinsic/explicit/zero sizes and every min/max ratio conflict direction.
- Updated the Engine paint/link/reflow test to prove CSS border-box sizes override HTML hints.
  Updated the CSS image fixture, README, plan, module graph, slices and box/image/inline wiki.
- Final verification passed rustfmt, warning-free workspace Clippy, all 217 workspace tests,
  startup smoke, generated/decorated image smoke (25 commands), ordinary mixed-image smoke
  (19 commands), native generated image-link navigation and optimized workspace release build.

## 2026-10-06 - Sole-URL inline generated image replacement

- ComputedPseudoStyle.replaced_image marks exactly one parsed image URL before empty text/
  quote materialization. Empty-string/quote/image lists keep anonymous content-list semantics.
- Shared flow::resolve_image_size now resolves DOM images and inline image replacements:
  CSS sizes/min/max/box-sizing, intrinsic ratio constraints and viewport/draw-height fitting.
- Sole-image inline pseudos use their own host/pseudo box identity for padding/background/
  borders and atomic wrapping/baseline geometry without duplicating inherited decoration.
- Added replacement-classification, exact layout/decoration and Engine paint/link/reflow tests.
  Enlarged the image-only link fixture with CSS and updated README, plan, graph/slices/wiki.
- Block replaced geometry, unavailable replacement boxes and nested decorated stacks remain
  later work; mixed content images keep intrinsic sizing and native hit regions cover raster pixels.
- Final verification passed rustfmt, warning-free workspace Clippy, all 220 workspace tests,
  startup smoke, CSS-sized generated image smoke (30 commands), native image-only link
  navigation and optimized workspace release build.

## 2026-10-06 - Shared replaced block image geometry

- Added Context::block_image for DOM img and sole-URL generated block replacements.
  Auto width follows intrinsic raster size; CSS dimensions/min/max/box-sizing share sizing.
- Horizontal auto margins position the exact image border box. Percentage widths retain
  containing width as their basis while available-width fitting reserves specified margins.
- Padding/borders/background use exact block bounds; following flow advances by border-box
  height without anonymous text-line leading. Adjacent vertical margins use existing collapse.
- Added exact intrinsic/percentage/border-box/auto-margin/baseline-free block coordinates and
  generated block/link tests. Updated Engine paint/reflow coverage and the centered CSS fixture.
- Updated README, plan, graph/slices and image/inline wiki. Missing DOM block images retain
  alt-line fallback; unavailable replacement boxes and nested decorated stacks remain later.
- Final verification passed rustfmt, warning-free workspace Clippy, all 222 workspace tests,
  startup smoke, centered/decorated generated image smoke (30 commands), native image-only
  link navigation and optimized workspace release build.

## 2026-10-06 - Nested inline decoration stacks

- Replaced the single copied inline box style with Context-owned InlineBoxes parent-linked
  arena nodes. Characters carry one optional stack index; cumulative edges/depth are cached
  per owned box, avoiding copies of all ancestors per character.
- Text, images, empty DOM/pseudo boxes and generated text/image lists share iterative
  common-ancestor transitions. All ancestor edges contribute to wrapping, alignment and
  safe vertical extents; image own boxes remain atomic within continuous ancestor fragments.
- Image fitting reserves ancestor edges while CSS percentage sizes retain containing width
  as their basis. Outer fragment decorations are allocated before descendants and completed
  on close, preserving nested opaque background/border paint order.
- Added exact nested text/image/empty/pseudo geometry, repeated wrapped edges, percentage
  fitting, 128 decorated levels, Engine paint-order/link/reflow regressions and native demos.
- Updated README, plan, graph, slices and inline/box/image wiki. Fragment edges still clone;
  full CSS vertical positioning and sliced decoration behavior remain later work.
- Final verification passed rustfmt, warning-free workspace Clippy, all 229 workspace tests,
  startup smoke, nested/generated image smoke (56 commands), native image-only link navigation
  and optimized workspace release build.

## 2026-10-06 - Unavailable replacement and styled alt geometry

- Added private InlineImage used dimensions with optional Arc pixels. Missing sole-URL CSS
  replacements and DOM images with empty/absent alt use zero natural dimensions and shared
  inline/block box placement, without manufacturing raster buffers or image hit regions.
- Replaced sizing resolves axes independently when a natural dimension is zero. CSS size/
  min/max/box-sizing/padding/borders still apply; width/height fitting preserves zero axes.
  Atomic wrapping, nowrap, nested ancestor fragments, auto margins and exact block height
  work for transparent replacements through the same paths as decoded images.
- Nonempty DOM alt keeps its own inline box styling or uses BlockContent::ImageAlt normal
  block geometry. Mixed generated failures skip anonymous images while retaining text and
  empty pseudo decorations. Removed the fabricated [image] label for absent alt.
- Added zero-natural-axis sizing, exact missing inline/block/alt/empty/mixed coordinates,
  atomic wrap/nowrap, Engine no-raster paint/reflow regressions and failed/blocked HTTP cache
  assertions. Updated fixtures, README, plan, graph/slices and inline/box/image wiki.
- Consulted primary CSS Generated Content and HTML rendering rules. Full loading-state and
  quirks-mode HTML fallback semantics remain later work; native image hit regions require pixels.
- Final verification passed rustfmt, warning-free workspace Clippy, all 236 workspace tests,
  startup smoke, failed/styled/nested generated image smoke (79 commands), native image-link
  navigation and optimized workspace release build.

## 2026-10-06 - HWB computed colors and bounded hue conversion

- Added modern hwb() colors with hue units, percentage/number whiteness/blackness, optional
  alpha and none components resolved to zero for current used-color painting. W+B >= 100%
  normalizes to gray; components above 100% retain their relative contribution.
- Extracted unquantized HSL channels for shared conversion and rounds only final sRGB bytes.
  Hue unit normalization now uses wider intermediates and reduces turns before scaling,
  preventing overflow/NaN from large finite HSL/HWB angle values.
- Added primary CSS Color 4/WPT expected-color cases, malformed syntax/cascade recovery,
  custom-property substitution, text/background/border/pseudo display-list and retained
  reflow tests. Updated the CSS demo, README, plan, graph/slices and CSS syntax wiki.
- Missing-component interpolation/serialization, relative colors and color calc() remain
  later work. Current RGBA paint precision and white-page alpha composition are unchanged.
- Final verification passed rustfmt, warning-free workspace Clippy, all 239 workspace tests,
  native startup/CSS demo smoke (244 commands) and optimized workspace release build.

## 2026-10-06 - Complete compact CSS named-color table

- Replaced the basic named-color match with all 148 opaque CSS named colors and aliases,
  imported from the pinned 2026-09-30 W3C CSS Color 4 table. Import checks hexadecimal/
  decimal column agreement, 139 distinct RGB values, aliases and input SHA-256.
- Added op_css::named with packed names, six-byte offset/length/RGB records and allocation-
  free ASCII case-insensitive binary search. Static table storage is 2,210 bytes; unknown/
  oversized/non-ASCII names fail without lowercase-string allocation. Transparent and
  currentcolor remain special computed keywords outside the opaque table.
- Checked in named-colors.tsv and a Python standard-library offline generator/checker;
  normal Cargo builds require neither Python nor network access. Added generator check to CI.
- Exhaustive tests verify all names/case variants/source values and table storage. Added
  cascade/inheritance/var()/escaped-pseudo/currentcolor-border and Engine paint/reflow tests.
  Updated the CSS demo, README, plan, graph/slices and developer/CSS workflow documentation.
- Final verification passed rustfmt, offline generated-table check, warning-free workspace
  Clippy, all 243 workspace tests, native startup/CSS demo smoke (250 commands) and optimized
  workspace release build.

## 2026-10-06 - Predefined sRGB and linear-light color functions

- Added color(srgb ...) and color(srgb-linear ...) with number/percentage channels, slash
  alpha and used-value none components. Extracted shared modern component/alpha parsing
  from HWB; malformed argument counts, commas and unsupported spaces are rejected.
- Linear-light channels use the sRGB transfer curve with wider intermediates before final
  8-bit CssColor encoding. Initial channel clipping, white-page alpha painting and lack of
  retained color-space/missing-component metadata remain explicit limitations.
- Added independent reference/transfer-boundary colors, finite extreme/clipped channels,
  invalid-value cascade recovery, var() substitution and native text/background/border/
  generated paint plus retained reflow tests. Updated CSS demo, README, plan, graph/slices/wiki.
- Wide-gamut spaces, perceptual gamut mapping, higher-precision interpolation/serialization,
  calc() and relative colors remain later work; no runtime dependency or raster change added.
- Final verification passed rustfmt, warning-free workspace Clippy, all 246 workspace tests,
  named-color generator check, native startup/CSS demo smoke (256 commands) and optimized
  workspace release build.

## 2026-10-06 - Modern RGB/HSL components and strict legacy color grammar

- Modern RGB/HSL now share component/slash-alpha parsing with HWB/color(). Missing channels/
  alpha resolve to zero for current painting; modern RGB permits number/percentage mixing.
  Numeric HSL saturation/lightness uses the 0..100 percent reference scale and clamping.
- Legacy comma RGB now requires uniform numeric or percentage color channels. Comma HSL
  retains percentage-only saturation/lightness; legacy forms reject none and slash mixing.
- Added independent channel/alpha/number/clamping cases and cascade regressions proving
  invalid literal fallback versus invalid var() winner unset inheritance. Native display-list
  tests cover modern text/background/border/pseudo colors and retained reflow.
- Updated CSS demo, README, plan, graph/slices and syntax wiki. Missing-component metadata
  preservation and higher-precision interpolation/serialization remain later work.
- Final verification passed rustfmt, warning-free workspace Clippy, all 249 workspace tests,
  native startup/CSS demo smoke (262 commands) and optimized workspace release build.

## 2026-10-06 - Empty inline frames around invisible descendants

- Flow now synthesizes an own EmptyInline frame after collecting hidden/empty descendants
  or only collapsed whitespace. The old childless-only check dropped visible padding/borders
  around such hosts. Nested empty frames share arena ancestry without duplicate parent items.
- Added a block epoch guard so child/pseudo block boundaries, including zero-height blocks,
  do not create an extra synthetic inline line. Preformatted spaces remain real text.
- Added centered exact edge/height/position regressions, nested/no-duplicate geometry,
  block-boundary/preformatted cases and Engine background/hidden-text/reflow coverage.
- Updated plan, graph/slices, inline wiki and CSS demo. The added fixture exposed separately
  that HTML comments are currently rendered as literal text; declaration-token work follows.
- Final verification passed rustfmt, warning-free workspace Clippy, all 252 workspace tests,
  native startup/CSS demo smoke (268 commands) and optimized workspace release build.

## 2026-10-06 - Owned HTML comment states and invisible comment rendering

- Added an iterative private comment state machine and typed Comment tokens. Previously
  comments became literal visible text, including fixture descriptions. The tree builder
  now discards comment tokens without changing text buffering or open elements.
- Covered normal/abrupt/--!> closing, pending punctuation at EOF, nested markers, literal
  references/markup and NUL replacement; raw-text/RCDATA and attributes retain markers.
- Added DOM and Engine regressions comparing comment-free paint lists, CSS :empty geometry
  and retained reflow. Updated plan, graph/slices and HTML wiki. DOM comment storage,
  doctype/document modes and other declarations are explicit remaining parser work.
- Final verification passed rustfmt, warning-free workspace Clippy, all 257 workspace tests,
  native startup/CSS demo smoke (268 commands) and optimized workspace release build.

## 2026-10-06 - Typed doctype and bogus markup declarations

- Added an owned iterative doctype tokenizer carrying lowercase name, optional PUBLIC/
  SYSTEM identifiers and force_quirks. Missing/empty values remain distinct; malformed
  identifiers, trailing junk and EOF recover by the specified token-data states.
- Tree construction discards doctype tokens, removing previously visible doctype text.
  Unknown <! declarations/HTML CDATA-like declarations now produce invisible bogus
  comments with NUL replacement. Raw-text/RCDATA and attribute markers remain literal.
- Added token-value/recovery/context tests and Engine exact declaration-free rendering/
  retained-reflow comparisons. Updated plan, graph/slices and HTML wiki. Document-mode
  selection, doctype DOM nodes, processing instructions and foreign-content context remain
  later work; token force_quirks does not yet change layout.

## 2026-10-06 - DOM comment and DocumentType nodes

- Extended op_dom with Comment and DocumentType nodes plus DocumentTypeData retaining the
  tokenizer name, PUBLIC/SYSTEM identifiers and force_quirks value without coupling op_dom
  back to op_html.
- The tree builder now stores comments at their actual document position, flushing adjacent
  text around them without changing the open-element stack. It stores the first doctype
  before the document element and ignores later/in-element doctypes in this initial phase.
- CSS :empty and descendant-text extraction explicitly ignore comment/doctype payloads;
  layout emits no items for either node kind. Existing Engine tests still prove comments,
  doctypes and bogus declarations produce identical pixels and retained reflow.
- Added DOM/tree-builder coverage for node data, ordering, text splitting and late-doctype
  rejection. Updated project plan, code graph/slices and HTML wiki.
- Verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke and optimized workspace release build. One pre-existing
  loopback generated-image test transiently hit WSAEWOULDBLOCK on the first full run, then
  passed standalone and again in the complete suite.

## 2026-10-06 - WHATWG document mode selection

- Added op_dom::DocumentMode with NoQuirks, LimitedQuirks and Quirks state stored directly
  on each parsed Document. Manually constructed documents retain a no-quirks default while
  HTML parsing explicitly selects the mode during its initial insertion phase.
- Added an owned doctype classifier covering the full WHATWG legacy compatibility matrix:
  exact public/system identifiers, all 55 quirks public prefixes, HTML 4.01 system-ID
  distinctions and XHTML 1.0 limited-quirks prefixes, all with ASCII-insensitive matching.
- The initial tree-building phase now ignores leading ASCII whitespace, preserves comments,
  accepts one correctly placed doctype, selects quirks when the doctype is missing/malformed
  or appears too late, and ignores subsequent doctypes. The internal start page now carries
  <!doctype html> so it remains explicitly in no-quirks mode.
- Added exhaustive classifier tests plus parser-level coverage for no-quirks, limited-quirks,
  missing/late doctypes, malformed declarations, case-insensitive legacy identifiers and
  initial whitespace/comment ordering. Updated plan, graph/slices and HTML wiki.
- Document mode is parser/DOM state in this iteration; mode-specific legacy CSS/layout
  behavior remains explicit future work rather than silently changing rendering now.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace
  test suite, native startup smoke and optimized workspace release build.

## 2026-10-06 - HTML structural insertion modes

- Replaced the previous generic tree-builder pass with explicit Initial, BeforeHtml,
  BeforeHead, InHead, AfterHead, Text and InBody modes, following the first structural
  portion of WHATWG tree construction instead of treating HTML like permissive XML.
- Missing html/head/body elements are now synthesized and explicit elements retain their
  attributes. Duplicate html/body start tags merge only attributes not already present,
  using a new mutable element accessor in op_dom.
- Head processing now keeps base/link/meta and raw/RCDATA title/style/script/noframes
  content in the head, including permitted head-only tokens encountered after </head>.
  The dedicated Text mode fixes non-whitespace raw text previously escaping into body.
- Ordinary non-void HTML elements no longer close just because their start tag carries a
  self-closing slash; void elements still remain non-pushing.
- Updated tree-builder tests for the normalized html/head/body structure and added coverage
  for omitted structural tags, insertion-mode comment placement, misplaced head metadata,
  duplicate attribute merging and non-void self-closing recovery.
- The remaining table/template/frameset/after-body insertion modes, active formatting
  elements/adoption agency, foster parenting, foreign content and script escape states
  remain explicit follow-up work.

## 2026-10-06 - Scope-aware in-body HTML recovery

- Expanded InBody from generic stack insertion/removal to WHATWG-style normal, list-item
  and button scope checks plus shared implied-end-tag generation.
- Block-level starts now close an open paragraph in button scope. Repeated p, li, dd and dt
  structures recover into sibling DOM nodes instead of nesting indefinitely; stray </p>
  synthesizes and immediately closes the required empty paragraph.
- Heading starts close paragraphs and replace a current heading; heading end tags close the
  heading in scope even when the literal h1-h6 name is mismatched, matching HTML recovery.
- Nested button starts close the button already in scope. Generic end tags now stop at
  special-element boundaries instead of tunneling through unrelated structural elements.
- Added in-body recovery for </br> -> <br>, the legacy <image> -> <img> alias and U+0000
  character suppression. Supported head-only tokens encountered after body parsing begins
  are attached to the stored head while preserving the existing body open-element stack.
- Expanded tree-builder coverage from 10 to 17 tests for paragraphs, lists, description
  lists, headings, buttons, generic end-tag boundaries, misplaced head tokens and legacy
  recovery cases.
- Verified the exact rule families against the current WHATWG tree-construction sections.
  Active formatting elements/adoption agency and table/foster-parenting remain separate
  follow-up milestones.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace
  test suite, native startup smoke and optimized workspace release build.

## 2026-10-06 - After-body HTML insertion modes

- Added explicit AfterBody and AfterAfterBody tree-construction modes so document endings no
  longer fall through the generic end-tag path.
- Corrected </body> and </html> handling to switch insertion mode without popping the body/html
  recovery stack; </html> is reprocessed through after-body as required by tree construction.
- After-body comments now attach to the html element and after-after-body comments attach to
  Document. ASCII whitespace and html start tags delegate through in-body rules, while
  unexpected trailing content switches back to in-body and is reprocessed for recovery.
- Added two focused tree-builder regressions covering comment placement, duplicate html
  attribute merging, whitespace after body/html and trailing-content recovery. The
  tree-builder integration suite now has 19 tests.
- Updated the project plan, code graph, code slices and HTML parsing wiki. Active formatting
  elements/adoption agency and table/template/frameset/foster-parenting remain separate work.
- Final verification passed rustfmt, warning-free workspace Clippy, all 287 workspace tests,
  native startup smoke and optimized release build. The release executable is 802,304 bytes.
  One pre-existing generated-image loopback test transiently hit WSAEWOULDBLOCK on the first
  full run; it passed standalone immediately afterward and the complete workspace retry passed.

## 2026-10-06 - Active formatting elements and adoption agency

- Added a separate active-formatting list retaining element NodeId, tag name and original
  attributes for a/b/big/code/em/font/i/nobr/s/small/strike/strong/tt/u.
- Formatting entries now reconstruct when they have fallen off the open-element stack.
  Matching entries are bounded by the Noah's Ark three-entry rule, including an internal
  regression for the cap.
- Formatting end tags now run a bounded eight-pass adoption-agency algorithm. It handles the
  simple no-furthest-block path plus the furthest-block path with cloned formatting nodes,
  stack/list replacement and real DOM reparenting.
- Repeated a/nobr starts use formatting recovery. applet/marquee/object create marker
  boundaries and matching end tags clear formatting back to the marker.
- Added four tree-builder regressions for crossed b/i formatting, furthest-block paragraph
  adoption, duplicate anchors and object marker isolation. Added an Engine regression proving
  recovered b/i structure reaches native display-list bold/italic runs.
- Updated project plan, code graph/slices and the HTML parsing wiki. Table/template/frameset
  modes, foster parenting, foreign content and mode-specific quirks remain separate work.
- Final verification passed rustfmt, warning-free workspace Clippy, all 293 workspace tests,
  native startup smoke and optimized release build. The release executable is 813,056 bytes.
  The pre-existing generated-image loopback test again transiently hit WSAEWOULDBLOCK on the
  first full run; it passed standalone and the complete workspace retry passed.

## 2026-10-06 - HTML table tree construction and foster parenting

- Added explicit InTable, InTableText, InCaption, InColumnGroup, InTableBody, InRow and
  InCell insertion modes with table-scope stack cleanup and insertion-mode reset.
- Added implicit tbody and tr recovery so rows/cells in malformed table markup are placed in
  the DOM structure required by HTML tree construction; conflicting table tokens close rows,
  cells and sections through the corresponding table-scope rules.
- Added pending table-character buffering: all-whitespace runs remain in table context while
  non-whitespace runs are reprocessed with foster parenting.
- Added foster-parent insertion before the last open table for misnested table text/elements.
  op_dom::Document now exposes insert_before, preserving sibling order while reparenting nodes.
- Cell entry creates an active-formatting marker and cell closure clears back to that marker,
  preventing formatting from leaking into following row/table content.
- Generalized head-token routing so style/script-like text tokens encountered from table mode
  return to their original table insertion mode rather than incorrectly falling back to InBody.
- Added seven table tree-builder regressions, one DOM sibling-insertion regression and one
  Engine regression proving fostered text/cell text reach the display-list text stream in DOM
  order. The tree-builder integration suite now has 30 tests.
- Updated project plan, code graph/slices and the HTML parsing wiki. A real CSS table
  formatting/layout context, template/frameset modes and foreign-content parsing remain later.
- Final verification passed rustfmt, warning-free workspace Clippy, all 302 workspace tests,
  native startup smoke and optimized release build. The release executable is 824,832 bytes.
  The full verification passed without the pre-existing generated-image socket flake.

## 2026-10-06 - Initial CSS table formatting context

- Expanded computed display values with table, table-caption, table-column-group/table-column,
  table-header-group/table-row-group/table-footer-group, table-row and table-cell roles.
  Native HTML table elements receive those UA roles; table uses border-box sizing, caption is
  centered, td/th receive 1px UA padding and th is bold. Author display table-role keywords use
  the ordinary cascade.
- Added an initial dedicated table formatter in op_layout instead of routing table structure
  through generic vertical block flow. Rows are collected across direct rows and
  thead/tbody/tfoot groups into a TableGrid.
- The grid tracks occupied columns across rowspan, supports colspan up to the bounded HTML
  range, treats rowspan=0 as the remaining rows, and counts col/colgroup span declarations when
  establishing the column grid.
- Table columns currently share the used table content width evenly with the 2px UA spacing.
  Captions flow above the grid; cells in the same row share a row top and cell contents reuse
  the existing block/inline formatter inside their own content rectangles.
- Table and cell backgrounds/borders/padding now emit ordinary BoxDecoration geometry.
  Colspan combines multiple column tracks and internal spacing; rowspan decoration extends over
  multiple row heights. Existing text/image paint therefore consumes table geometry without a
  special platform drawing path.
- Added one computed-style regression, two deterministic layout regressions covering real
  row/column placement plus colspan/rowspan geometry, and one Engine regression proving table
  coordinates and th boldness reach the display list.
- This is intentionally the initial table formatting context, not full CSS Tables conformance.
  Content-driven intrinsic/min/max column sizing, the border-spacing property, border-collapse,
  col/colgroup sizing hints, vertical-align, anonymous table boxes and inline-table remain later.
- Updated project plan, code graph/slices and CSS/rendering/HTML wiki documentation.
- Final verification passed rustfmt, warning-free workspace Clippy, all 306 workspace tests,
  native startup smoke and optimized release build. The release executable is 837,120 bytes.
  The full verification passed without the generated-image socket flake.

## 2026-10-06 - Disable remote GitHub Actions CI

- Removed .github/workflows/ci.yml so pushes and pull requests no longer create GitHub Actions
  runs. The remote account billing state prevented the Windows runner from starting, so the
  workflow produced failure notifications without executing any project checks.
- Kept the project completion gate local: rustfmt, warning-free Clippy and the complete workspace
  test suite remain mandatory, with targeted native smoke/release checks when the changed area
  requires them.
- Updated the development-workflow wiki to remove statements that CI runs generated-data and
  image/navigation smoke checks; those checks are now documented as local developer commands.
- Repository verification after removing the workflow passed rustfmt, warning-free workspace
  Clippy and all 306 workspace tests.

## 2026-10-06 - Intrinsic table tracks, spacing and collapsed cell borders

- Added inherited computed border-spacing and border-collapse properties. border-spacing accepts
  one or two nonnegative supported lengths; border-collapse accepts separate/collapse. Native
  tables retain the 2px/2px separate-border UA default while CSS initial remains zero spacing.
- Replaced equal table-column splitting with bounded content-driven min/max track preferences.
  Cell text uses the active TextMeasurer plus transform/letter/word spacing; loaded images,
  fallback image widths, padding/borders, width/min/max constraints and box-sizing contribute
  to cell intrinsic widths.
- Single-column cells establish direct track preferences. Colspan cells distribute unmet min/max
  requirements across their occupied tracks, and col/colgroup width hints participate before
  final available-width distribution.
- Authored horizontal/vertical border-spacing now controls real column and row gaps. In collapsed
  mode spacing becomes zero.
- Added initial collapsed cell-border conflict resolution on per-grid-boundary segments. Adjacent
  cell sides compete by used width; one winning edge is assigned to one side of the shared
  boundary so ordinary BoxDecoration paint does not double internal borders. Table/row-group/
  row/column border precedence remains a later CSS Tables layer.
- Added CSS cascade/inheritance coverage, deterministic layout regressions for intrinsic track
  sizing, col hints, horizontal/vertical spacing and collapsed border conflicts, plus an Engine
  regression proving content-driven track widths and spacing reach FillRect display-list geometry.
- Updated project plan, code graph/slices and CSS/rendering/HTML/box-model wiki documentation.
- Final verification passed rustfmt, warning-free workspace Clippy, all 312 workspace tests,
  native startup smoke and optimized release build. The release executable is 858,624 bytes.

## 2026-10-06 - Table-cell vertical alignment

- Added computed vertical-align support for the table-relevant baseline/top/middle/bottom keywords.
  The property is non-inherited by default; explicit inherit still uses the parent value, while
  initial/unset return to baseline.
- Table cell layout now records the text/image/decoration ranges emitted by each cell. Once row and
  rowspan heights are known, top/middle/bottom alignment shifts the whole nested content together
  without moving the cell border box.
- Baseline-aligned cells measure their first laid-out text line (or first image/fallback content
  edge) and participate in per-row baseline geometry. Cells with different font sizes therefore
  share one row baseline instead of merely being pinned to the top.
- Vertical free space accounts for cell padding/borders and actual content height, including
  explicit cell height constraints and final row/span expansion.
- Added CSS cascade/non-inheritance coverage, deterministic layout tests for top/middle/bottom,
  nested-decoration movement and mixed-font baseline alignment, plus an Engine regression proving
  the resulting Y coordinates reach the display list.
- The current vertical-align slice intentionally does not implement inline sub/super/text-top/
  text-bottom or length/percentage offsets yet.
- Updated project plan, code graph/slices and CSS/rendering/HTML/box-model wiki documentation.
- Final verification passed rustfmt, warning-free workspace Clippy, all 316 workspace tests,
  native startup smoke and optimized release build. The release executable is 862,208 bytes.

## 2026-10-06 - Initial anonymous table child fixup

- Reworked the table grid input model so a cell source can be either a real DOM element or a
  layout-only anonymous cell containing one or more existing DOM nodes. Rows are likewise gathered
  as layout sources rather than requiring every row to correspond to a DOM tr/table-row node.
- Added the initial child-side CSS table fixup inside an existing table formatting context:
  consecutive improper table children become one anonymous row; non-row children of a row group
  become anonymous rows; consecutive non-cell children of a row become one anonymous cell.
- Whitespace-only HTML text, comments, doctypes and display:none children are ignored by fixup so
  normally indented HTML tables do not acquire phantom rows or cells.
- Anonymous cells inherit the containing table/row inline text presentation while non-inherited
  box properties start from their initial values. No synthetic nodes are inserted into op_dom.
- Intrinsic width measurement, images, block/inline content collection, row sizing, baseline/
  vertical alignment and final paint output now consume real and anonymous cell sources through
  the same table-grid path. Authored collapsed borders still come only from real cells.
- Added two layout regressions for missing row/cell wrappers and one Engine regression proving
  anonymous-cell inheritance plus repaired real-cell geometry reach the display list.
- Missing-parent fixup for orphan table-row/table-cell boxes outside a table formatting context,
  remaining anonymous table objects and true inline-table remain later work.
- Updated project plan, code graph/slices and CSS/rendering/box-model wiki documentation.
- Final verification passed rustfmt, warning-free workspace Clippy, all 319 workspace tests,
  native startup smoke and optimized release build. The release executable is 866,304 bytes.

## 2026-10-06 - Anonymous table missing-parent repair

- Generalized the table formatter so real display:table elements and layout-only anonymous table
  wrappers share one table_box path for outer geometry, captions, intrinsic tracks, row/column
  placement, spacing, collapsed borders and cell vertical alignment.
- Normal-flow child collection now recognizes consecutive orphan table-internal siblings and groups
  them under one anonymous block table instead of laying each table-row/table-cell as an unrelated
  ordinary block.
- Repair-transparent whitespace/comments/display:none nodes between orphan table-internal siblings
  do not split the run, while trailing whitespace before ordinary content remains available to the
  normal flow collector.
- Consecutive orphan table-cell siblings therefore receive one anonymous row, consecutive orphan
  table-row siblings become rows of one anonymous table, and ordinary children of an orphan row
  still receive the child-side anonymous-cell repair from the previous milestone.
- Anonymous wrappers preserve inherited text presentation and reuse the existing table grid without
  adding synthetic DOM nodes or creating a second reduced table-layout implementation.
- Added three layout regressions for orphan cells, orphan rows and nested anonymous-cell repair, plus
  an Engine regression proving the repaired sibling group reaches display-list geometry.
- The initial core row/cell anonymous-table fixup is now present in both directions. True
  inline-table and remaining anonymous column/caption edge cases remain later work.
- Updated project plan, code graph/slices and CSS/rendering/box-model wiki documentation.
- The first full verification exposed only a Clippy too-many-arguments warning in the new sibling
  collector; its containing geometry was folded into one pair and verification was rerun.
- Final verification passed rustfmt, warning-free workspace Clippy, all 323 workspace tests,
  native startup smoke and optimized release build. The release executable is 869,888 bytes.

## 2026-10-06 - Atomic inline-table formatting

- Added display:inline-table to computed CSS display parsing as a distinct inline table role rather
  than aliasing it to block display:table.
- Added inline::InlineAtomic, a reusable atomic inline formatting payload carrying width, height,
  baseline, nested decorations, text boxes, image boxes and retained paint order.
- Extended Lines so atomic objects participate in whitespace handling and wrapping as one unit,
  contribute ascent/descent through an explicit baseline, and translate/remap their nested output
  into the final parent line without flattening it into fake text or raster placeholders.
- Added flow::inline_table_atomic. It reuses the normal table_box/grid formatter in a local Context,
  preserving the existing captions, rows, cells, colspan/rowspan, intrinsic tracks, spacing,
  collapsed borders and cell vertical alignment inside the atomic object.
- Auto-width inline tables now use an initial shrink-to-fit calculation from table min/max intrinsic
  tracks instead of expanding to the full containing block. Authored padding, borders, box-sizing
  and margins contribute to the final atomic dimensions.
- table_box now reports its border-box size and first-row baseline. Inline tables use that first row
  baseline against surrounding text, falling back to the table bottom when no row baseline exists.
- Nested text/images and retained LayoutItem order survive the local table context. An outer anchor
  around an inline-table is propagated to nested text/images that do not already carry link identity.
- Extended anonymous table coverage beyond row/cell repair: orphan table-caption participates in the
  same repaired wrapper and orphan table-column width hints still influence repaired tracks.
- Added four inline-table layout regressions for inline placement/baseline, atomic wrapping/linkage,
  nested image transfer and shrink-to-fit auto width; added box-model/margin coverage, two orphan
  caption/column repair regressions, and one Engine display-list regression.
- Updated project plan, code graph/slices and CSS/rendering/box-model wiki documentation. Remaining
  work explicitly includes full CSS Tables percentage/fixed algorithms, non-cell collapsed-border
  precedence, deeper colgroup/caption-side repair and non-baseline atomic vertical-align behavior.
- The first full workspace run hit the known Windows loopback WSAEWOULDBLOCK (10035) transient in
  redirected_css_images_share_cache_and_skip_hidden_blocked_and_failed_sources. The exact test then
  passed alone and the full workspace suite passed on retry.
- Final verification passed rustfmt, warning-free workspace Clippy, all 331 workspace tests,
  native startup smoke and optimized release build. The release executable is 880,128 bytes.

## 2026-10-06 - Fixed/percentage table sizing and caption-side

- Added computed CSS support for table-layout:auto/fixed and inherited caption-side:top/bottom,
  including global-keyword behavior, public exports and invalid-value cascade coverage.
- Refactored table captions into wrapper flow: top captions are laid out before the table border box
  and bottom captions after it, so table backgrounds/borders no longer incorrectly contain caption
  geometry. Inline-table baseline metrics account for a preceding top caption.
- Extended auto table intrinsic tracks with percentage constraints sourced from col/colgroup and
  cell widths. Percentage tracks reserve their used-width share before remaining width is expanded
  into auto tracks, while measured content min/max constraints still participate.
- Added initial table-layout:fixed for explicit-width tables. Track widths are selected from
  col/colgroup hints first, then explicit first-row cell widths (including percentage widths and
  colspan distribution), then unresolved tracks share the remaining width. Later-row content does
  not renegotiate fixed track geometry.
- Kept fixed sizing bounded to the existing table content box and added deterministic overconstraint
  squeezing; full CSS Tables min-width/overflow/overconstraint edge behavior remains later work.
- Added four layout regressions for bottom captions, auto percentage columns, fixed col hints/late
  content independence and first-row percentage widths, plus one Engine display-list regression
  proving the new CSS properties survive cascade -> layout -> paint.
- Updated project plan, code graph/slices and CSS/rendering/box-model wiki documentation.
- Final verification passed rustfmt, warning-free workspace Clippy, all 337 workspace tests,
  native startup smoke and optimized release build. The release executable is 890,880 bytes.

## 2026-10-06 - Atomic inline-table vertical alignment

- Extended InlineAtomic plumbing so each atomic inline-table carries its computed VerticalAlign into
  line construction instead of being forced through baseline placement.
- Added baseline/top/middle/bottom atomic alignment in Lines. Baseline keeps the table first-row
  baseline behavior; top anchors the complete atom to the line top; bottom anchors it to the final
  line bottom; middle centers it around the parent text middle approximation.
- Top/bottom-aligned atomic boxes now participate in line-height growth. Tall inline tables expand
  the line rather than overflowing into neighboring line geometry while pretending they are zero
  ascent/descent objects.
- Atomic placement moves the retained table decorations, text boxes and image boxes together, so
  the internal table paint tree cannot separate from its aligned outer inline box.
- Added a layout regression comparing top/middle/bottom inline-table placement against surrounding
  large text. Existing baseline, wrapping, nested image/link and box-model inline-table regressions
  remain green.
- Updated project plan, code graph/slices and CSS/rendering/box-model wiki documentation. General
  inline vertical-align values sub/super/text-top/text-bottom/length/% remain later work.
- Final verification passed rustfmt, warning-free workspace Clippy, all 338 workspace tests,
  native startup smoke and optimized release build. The release executable is 891,392 bytes.


## 2026-10-06 - JavaScript, request filtering and browser lifecycle foundations

- Replaced the placeholder op_js crate with the first executable original ECMAScript slice:
  lexer, AST parser, bytecode compiler and stack interpreter. The current subset covers
  primitive literals, single let/const/var declarations, identifier assignment/load,
  unary/arithmetic/comparison/equality operators, string concatenation and persistent globals.
- Added typed JavaScript syntax/reference/type errors plus project-owned lexer/parser/compiler/
  runtime regressions. Page <script> discovery, DOM bindings, objects/functions, GC and the
  event loop remain future work.
- Added test262_probe, a deliberately parse-only external-suite probe that measures positive
  parse acceptance and negative parse-error expectations without presenting the result as
  runtime Test262 conformance.
- Added tools/compatibility.ps1 to run the project-owned HTML/CSS/layout/engine/JavaScript
  regression baseline and optionally invoke the Test262 parse probe. WPT automation remains
  NEXT and owned test counts are explicitly not reported as WPT percentages.
- Added op_net::RequestFilter and placed it before current document, stylesheet and image
  loads. The initial Adblock-style subset supports ||host^, wildcard patterns, @@ exceptions,
  resource-type options, per-site allowlisting and checked/allowed/blocked counters.
- Added an integration regression proving a blocked document is rejected before transport.
  Stylesheet/image blocks reuse the existing nonfatal subresource-failure path.
- Added op_browser_core with canonical TabId/TabManager state, active/background/throttled/
  frozen/discarded/restoring lifecycle states, protection flags, estimated-memory input,
  automatic discard-candidate selection and retained address/scroll restore metadata.
  Native tab UI, process memory-pressure signals and renderer termination/restoration remain
  integration work rather than being falsely marked complete.
- Accepted ADR-0002 for browser/renderer ownership and staged IPC/process isolation, with one
  renderer process per active tab as the first target. Accepted ADR-0003 allowing DirectWrite
  as Windows text-shaping/font infrastructure while OPBrowser continues to own CSS/layout/paint
  semantics.
- Reprioritized M2 around readable static sites: position/overflow/floats/flex/media/font-face/
  background images/radius/shadows now outrank additional edge-case value polish; grid follows
  the first usable flex slice.
- Updated README, project plan, code graph, code slices and wiki pages for JavaScript,
  request filtering, compatibility measurement, process ownership and text shaping.
- GitHub CI/workflows were intentionally not changed in this pass; the account billing/CI
  issue is being handled separately.
- Added the first positioned-layout value slice immediately before this checkpoint: computed
  `position: static|relative` and `top/right/bottom/left` insets now participate in cascade,
  global keywords and relative-unit/percentage parsing. Layout translation is not wired yet,
  so this is explicitly computed-style support rather than completed CSS positioning.
- Checkpoint verification: rustfmt passed, workspace Clippy passed with `-D warnings`, browser
  build and native `--smoke-test` passed, and the full workspace test suite passed on retry
  with 355 tests. One initial run hit the existing Windows localhost socket `10035 WouldBlock`
  flake in `http_linked_stylesheet_reaches_native_display_list`; the complete op_engine suite
  and then the complete workspace suite passed immediately afterward.

## 2026-10-06 - GitHub Actions CI restored

- Restored `.github/workflows/ci.yml` after the earlier billing-related disablement.
- CI now runs on pushes to `main`, pull requests targeting `main`, and manual dispatch, with
  read-only repository permissions, a 30-minute job timeout and concurrency cancellation for
  superseded runs.
- Restored the previous Windows verification coverage: rustfmt, generated HTML/CSS data checks,
  warning-free workspace Clippy, full workspace tests, native startup/navigation/link/image/resize
  smoke tests and the optimized release build.
- Added the current `tools/compatibility.ps1` project-owned regression baseline to CI so the HTML,
  CSS, layout, engine and JavaScript compatibility guardrail is visible in public runs. This is
  explicitly not a WPT or runtime Test262 percentage.
- Local verification passed rustfmt, warning-free workspace Clippy, all workspace tests, the
  compatibility baseline, native startup smoke and the optimized release build.
- GitHub Actions run `37527054337` then completed successfully on `windows-latest`; every restored
  CI step passed, confirming the previous account billing lock no longer blocks hosted runners.

## 2026-10-06 - Versioned WPT/Test262 compatibility metrics

- Added deterministic, committed compatibility manifests pinned to exact upstream revisions:
  2,000 Test262 language paths and 200 static WPT HTML/CSS reftests.
- Extended `test262_probe` with manifest input, robust module skipping, machine-readable JSON
  output and a versioned parser percentage. Initial executable result: 364/1983 (18.36%);
  17 module entries were skipped.
- Added `op_browser::wpt_probe` and `op_platform_win::render_display_list_to_bgra`. Reftests
  render through `Engine::render_source` and the same Win32 GDI `paint_command` path as the
  visible browser before exact BGR pixel comparison. Initial result: 86/200 (43.00%) with
  zero render/infrastructure errors.
- Added `tools/build_compat_manifests.py`, pinned revision metadata under `compat/`, JSON/
  Shields badge artifacts and a combined Markdown compatibility summary.
- Split hosted CI into the normal read-only Windows verification job, a read-only external
  compatibility job, and a write-enabled metrics publisher that runs only after successful
  main pushes. Public README badges consume the generated `metrics` branch.
- Preserved existing `cargo run -p op_browser` behavior by declaring the browser binary as
  Cargo's default run target after adding the WPT utility binary.
- Updated compatibility documentation, development workflow, project plan, code graph, code
  slices and wiki pages so future agents can optimize against measured failing suites instead
  of milestone percentages.
- Final local verification passed rustfmt, warning-free workspace Clippy, the complete workspace
  test suite, native startup smoke, optimized release build, deterministic manifest regeneration
  and both external subset runs; the WPT/Test262 scores repeated exactly.

## 2026-10-07 - CSS Color 4 measured WPT pass

- Used WPT Static v1 as the work queue instead of another milestone estimate; the dominant
  failing family was CSS Color 4 device-independent and predefined color spaces.
- Added `op_css::color` with D50/D65 adaptation, Lab/LCH and OKLab/OKLCH conversion plus
  sRGB, linear sRGB, Display P3/linear P3, A98 RGB, ProPhoto RGB, Rec.2020 and XYZ conversion
  into the existing 8-bit sRGB `CssColor` paint path.
- Extended computed color parsing with `lab()`, `lch()`, `oklab()`, `oklch()` and the broader
  `color()` predefined-space set, including percentage reference ranges and alpha/none handling.
- Added `currentColor` resolution for `color`, `background-color`/color-only `background` and
  the existing border color path, with computed-style regression tests based on WPT examples.
- Kept Rec.2020 on the current CSS Color 4 BT.1886 gamma-2.40 transfer rather than changing the
  engine to satisfy two pinned tests that still encode the older piecewise transfer expectation.
  Near-zero OKLab/OKLCH failures likewise remain queued for real gamut mapping instead of a
  threshold special case.
- WPT Static v1 improved on the unchanged 200-test manifest from 86/200 (43.00%) to 126/200
  (63.00%), with zero render/infrastructure errors.
- Final local verification passed rustfmt, warning-free workspace Clippy, the full workspace test
  suite, Win32 startup smoke, optimized release build, `git diff --check` and a repeated external
  compatibility run with the same 126/200 WPT result and unchanged 364/1983 Test262 parser result.

## 2026-10-07 - System colors and selector semantics WPT pass

- Added a deterministic browser-owned CSS system-color palette and the mandatory deprecated CSS2
  system-color aliases to their modern CSS Color 4 counterparts. Fixed values avoid leaking the
  host theme while making native/offscreen rendering deterministic.
- Added simple declaration-form `@supports (property: value)` evaluation. Supported conditions
  recurse into their nested rules; unsupported declarations skip the block without poisoning the
  following stylesheet. Boolean/composed supports conditions remain future work.
- Added Selectors 4 `:lang()` parsing and RFC 4647 extended filtering with inherited HTML language,
  ASCII case-insensitive matching, wildcard subtags, quoted/identifier ranges and lists.
- Added `:dir()` with inherited valid HTML `ltr`/`rtl` directionality, including invalid-value
  fallback to an ancestor. Full `dir=auto` bidi-content inference remains later work.
- Added initial `:required`, `:optional`, `:open` and `:visited` semantics. Link history is not
  exposed yet, so `:visited` is valid but intentionally never matches.
- Targeted WPT slices passed 14/14 for the pinned language/direction tests and 3/3 for the selected
  state pseudos. The unchanged WPT Static v1 manifest improved from 126/200 (63.00%) to 151/200
  (75.50%), with zero render/infrastructure errors.
- Final local verification passed rustfmt, warning-free workspace Clippy, the complete workspace
  test suite, Win32 startup smoke, optimized release build, `git diff --check` and the repeated
  external compatibility run. Test262 Parser v1 remained 364/1983 (18.36%).

## 2026-10-07 - Deferred color expressions and display contents WPT pass

- Added a private computed-color expression layer so non-`color` properties can retain a
  `currentColor` dependency through `inherit` and resolve the used RGBA against the receiving
  element instead of freezing the parent's pixels.
- Added the initial `color-mix()` implementation for two stops in sRGB or LCH, including percentage
  normalization, alpha reduction when the authored total is below 100%, deferred `currentColor`
  operands and the inverse sRGB -> D50 Lab path required for LCH interpolation.
- Added the pinned relative-color `from currentColor` slice for RGB/HSL/Lab/OKLab and predefined/XYZ
  identity channels plus literal HSL hue replacement. The safe no-history `:visited` policy remains
  unchanged, so the visited-specific color-mix WPT is intentionally still red.
- Added `Display::Contents`; the existing transparent child/generated-content collection path now
  suppresses the principal box for basic `display:contents` while preserving inherited content.
  Flex, table-internal and SVG-specific contents semantics remain future formatting-context work.
- Fixed Selectors 4 filtered nth grammar so the selector list may begin immediately after `of`;
  whitespace is required before `of`, not after it.
- Targeted color-expression WPT passed 10/11 (the remaining case requires visited history), the
  simple display-contents slice passed 5/5, and the no-space filtered-nth pair now passes.
- The unchanged WPT Static v1 manifest improved from 151/200 (75.50%) to 172/200 (86.00%), with
  zero render/infrastructure errors.
- Final local verification passed rustfmt, warning-free workspace Clippy, the full workspace test
  suite, Win32 startup smoke, optimized release build, `git diff --check` and the repeated external
  compatibility run. Test262 Parser v1 remained 364/1983 (18.36%).

## 2026-10-07 - Relational selectors and zero-geometry inline WPT pass

- Added Selectors 4 `:has()` parsing and matching with implicit descendant plus explicit child,
  adjacent-sibling and general-sibling relative selectors. Matching starts at the anchor and walks
  forward through the requested relations instead of reusing the ordinary right-to-left entry point.
- `:has()` specificity uses the most specific relative selector. Nested `:has()` and pseudo-elements
  inside it are rejected; regression tests cover descendant/child/sibling chains and `:not(:has())`.
- Added the empty-namespace attribute form `[|attr]` while preserving the syntax rule that whitespace
  is not allowed between the namespace separator and attribute name.
- Diagnosed the remaining filtered-nth WPT failures past computed style: selectors and cascade were
  already correct, but background-only empty inline elements were creating fake 24px lines and
  interrupting whitespace collapse. Empty inline DOM/pseudo fragments now require padding or border
  geometry before emitting `EmptyInline`; background-only zero-content boxes remain zero-area.
- The pinned `:has()` slice passes 7/7, the three selector diagnostic reftests pass 3/3, and the
  unchanged WPT Static v1 manifest improved from 172/200 (86.00%) to 179/200 (89.50%) with zero
  render/infrastructure errors.
- Final local verification passed rustfmt, warning-free workspace Clippy, the complete workspace
  suite after one transient Windows `WSAEWOULDBLOCK` in an existing local-socket fixture passed both
  focused retry and full rerun, Win32 startup smoke, optimized release build, `git diff --check` and
  repeated external compatibility. Test262 Parser v1 remained 364/1983 (18.36%).
- The current local release binary was rebuilt at `target/release/op_browser.exe`; no OPBrowser
  shortcuts were found in Desktop, Start Menu or pinned taskbar locations, so there is no separate
  installed copy to synchronize.
- Hosted run #69 reproduced WSAEWOULDBLOCK in a second local HTTP fixture. Three fixtures that used
  a non-blocking listener but left accepted Windows streams non-blocking now explicitly switch each
  accepted stream back to blocking mode before applying the finite read timeout, matching the
  already-stable image/navigation fixture pattern.

## 2026-10-07 - Structural display:contents table fixup pass

- Extended the existing anonymous table fixup so structural `display:contents` wrappers can expose
  table-internal descendants to the table/grid formatter without mutating the DOM. This covers
  contents wrappers around rows, row groups and cells, including the implicit `tbody` inserted by
  HTML tree construction.
- The first implementation recursively flattened every contents wrapper and reduced the complex
  table reftest from 6,548 differing pixels to 81, but diagnostics showed that direct text inside a
  non-structural contents node then lost the node's inherited text color. The final implementation
  expands a contents wrapper only when all exposed non-ignorable descendants are table-internal;
  ordinary text/inline contents remain transparent style carriers in the normal collection path.
- Added layout regressions for two `display:contents` row wrappers forming one anonymous row and for
  nested contents around a real row/cell structure.
- The two pinned table-contents reftests now pass 2/2. WPT Static v1 improved on the unchanged
  manifest from 179/200 (89.50%) to 181/200 (90.50%), with 19 failures and zero render errors.
- Diagnosed the remaining select/option display reftest: its 239 differing pixels are exactly raw
  text inside `<select>`. OPBrowser does not yet have a real form-control renderer, so the text was
  deliberately not hidden merely to increase the metric.
- `::first-letter` was selected as the next focused slice. The selector/style map can be extended,
  but computed pseudo handling is currently generated-content-specific and layout has no
  first-letter fragment machinery, so it remains a separate coherent implementation rather than a
  test-specific patch.
- Final verification passed rustfmt, generated HTML/CSS table checks, warning-free workspace Clippy,
  the complete workspace test suite, Win32 startup smoke, optimized release build, `git diff --check`
  and the repeated external compatibility run. Test262 Parser v1 remained 364/1983 (18.36%).
- The local release browser was rebuilt at `target/release/op_browser.exe`: 946,688 bytes, SHA-256
  `A0C9393AE2C0E6BF6FEF352866A7442B53E99BDEB2D5F853057D0EE75FC56A92`.

## 2026-10-07 - Grapheme-aware ::first-letter pass

- Added `::first-letter` as a terminal CSS pseudo-element with normal selector specificity and a
  distinct computed fragment-pseudo path, rather than treating it as generated `::before/::after`
  content.
- Added the focused `unicode-segmentation` dependency for UAX #29 extended grapheme boundaries.
  Layout styles the first non-whitespace grapheme cluster atomically, so Regional Indicator pairs
  such as the UK flag remain one first-letter unit instead of being split by Unicode scalar value.
- First-letter fragment styling overlays only properties actually authored on the pseudo. This
  preserves descendant and `display:contents` inheritance for untouched properties; an earlier
  whole-style replacement incorrectly turned a green contents descendant red and was discarded.
- When the pseudo changes `font-size`, its used normal line-height is recomputed from the pseudo
  font size. This keeps first-letter line geometry aligned with an equivalent explicitly styled
  inline element.
- Added parser/style/computed/layout regressions for first-letter specificity, source buckets,
  non-generated computed style, leading whitespace, Regional Indicator grapheme clustering and
  `display:contents` inheritance.
- The pinned first-letter WPT slice passes 2/2, including
  `first-letter-flag-001.html` and `display-contents-first-letter-002.html`.
- The unchanged WPT Static v1 manifest improved from 181/200 (90.50%) to 182/200 (91.00%), with
  18 remaining failures and zero render/infrastructure errors. The next layout-focused queue is
  BFC/block-in-inline behavior around `display:flow-root`, followed by flexbox.
- Final verification passed rustfmt, generated HTML/CSS table checks, warning-free workspace Clippy,
  the complete workspace test suite, Win32 startup smoke, optimized release build, repeated external
  compatibility and `git diff --check`. Test262 Parser v1 remained 364/1983 (18.36%).
- The local release browser was rebuilt at `target/release/op_browser.exe`: 983,040 bytes, SHA-256
  `6371FF14F00625C7E51A5DEA24F9CD9D005B87E2F37DC2CA4C04ACD281B2A57D`.

## 2026-10-07 - Self-collapsing block-in-inline margin pass

- Added conservative self-collapsing block analysis for zero-height block subtrees. Eligible blocks
  have no vertical border/padding or nonzero resolved height and no generated before/after content.
- The analysis can cross whitespace-only text in normal/nowrap whitespace modes, undecorated inline
  wrappers and `display:contents`. Visible inline boxes, replaced content, preserved whitespace,
  table/atomic contexts and generated content deliberately fall back to ordinary layout.
- Self-collapsing blocks no longer consume their top margin and then flush their bottom margin as
  separate vertical movement. Their complete adjoining-margin set is merged into `pending_margin`,
  so it can still collapse with the previous/next sibling and through an otherwise empty parent.
- Added a regression matching the CSS2 block-in-inline case: a zero-height child with 30px top and
  40px bottom margin nested inside an inline wrapper now creates a 40px sibling gap rather than
  70px, with no visible red background.
- The pinned `block-in-inline-self-collapsing-only-child.html` reftest now passes exactly. The
  unchanged WPT Static v1 manifest improved from 182/200 (91.00%) to 183/200 (91.50%), with
  17 remaining failures and zero render errors.
- The two pinned `display:flow-root` tests remain red because they intentionally combine BFC margin
  containment with real float containment/avoidance, inline splitting and list-item behavior. The
  next pass will implement that BFC/float foundation rather than aliasing flow-root to block.
- Final verification passed rustfmt, generated HTML/CSS table checks, warning-free workspace Clippy,
  the complete workspace test suite, Win32 startup smoke, optimized release build, repeated external
  compatibility and `git diff --check`. Test262 Parser v1 remained 364/1983 (18.36%).
- The local release browser was rebuilt at `target/release/op_browser.exe`: 986,112 bytes, SHA-256
  `BD77BA98537F7EDB20762825E02527D8CC14DBC65B07F1E56E0D869ED7505116`.

## 2026-10-07 - Initial flow-root, BFC and float pass

- Added computed display forms for `flow-root`, `list-item` and the two-keyword
  `flow-root list-item` form. Layout treats them as block-level while keeping BFC creation
  separate from ordinary block-level behavior, so yesterday's self-collapse optimization still
  applies only to normal blocks.
- Added non-inherited `float:none/left/right` and `clear:none/left/right/both`. The block layout
  context now tracks active float rectangles independently of the normal-flow cursor. Clear advances
  below matching floats; flow-root snapshots the outer float set, avoids overlapping outer floats,
  lays out against a local float set, grows to contain local float bottoms and restores the outer set.
- Floated tables retain the dedicated table formatter inside float placement. `display:contents`
  suppresses its principal box before float placement, so a float declaration on a contents-only
  element does not manufacture a float box.
- Added CSS2-compatible single-colon `:before`, `:after` and `:first-letter`. This was required
  by the pinned flow-root reference's traditional clearfix syntax and maps to the same terminal
  pseudo-element representation as the modern double-colon spellings.
- Added inherited `visibility:visible/hidden`. Hidden text/images remain in layout with their normal
  metrics but carry a non-painting flag into the display-list builder; box paint colors are suppressed
  without changing geometry. This avoids GDI antialias remnants that remained when hidden glyphs were
  merely sent to the painter with alpha zero.
- Added regressions for BFC margin isolation, outer-float avoidance, child-float containment,
  float/clear/visibility inheritance semantics, hidden-text layout retention and hidden paint
  suppression.
- The first float attempt intentionally failed the full metric: although the two target tests moved
  sharply toward their references, it activated regressions in `display-contents-float-001` and
  `display-contents-table-002`. The final path fixes both by skipping float box creation for
  `display:contents` and preserving table formatting for floated tables.
- The four-test BFC/regression slice now passes 4/4. Both pinned flow-root tests are green, the two
  pre-existing contents tests remain green, and the unchanged WPT Static v1 manifest improves from
  183/200 (91.50%) to 185/200 (92.50%), with 15 failures and zero render errors.
- Remaining layout-oriented failures are the two flex-related `display:contents` tests, one SVG
  contents test, one form-control display test and `::first-line`/bidi. The remaining ten are
  color/ICC/gamut/compositing families, so initial flex formatting is the next metric-driven slice.
- Final verification passed rustfmt, generated HTML/CSS table checks, warning-free workspace Clippy,
  the complete workspace test suite, Win32 startup smoke, optimized release build, repeated external
  compatibility and `git diff --check`. Test262 Parser v1 remained 364/1983 (18.36%).
- The local release browser was rebuilt at `target/release/op_browser.exe`: 998,912 bytes, SHA-256
  `E696273FC943E107001D3424E326B5DA0CF0226511D85868C76B93F48B16B479`.

## 2026-10-07 - Initial flex formatting context WPT pass

- Added computed `display:flex` and `display:inline-flex` values instead of letting those
  declarations fall through to ordinary flow.
- Added an initial default single-line row flex formatter. Direct element children become flex
  items, contiguous text becomes whitespace-aware anonymous flex items, and nested
  `display:contents` wrappers recursively expose their descendants without manufacturing a
  principal background/border box.
- Reused the existing block/inline layout outputs inside flex items, then rebased decorations,
  text, images and display order horizontally into the flex row. Block flex establishes an isolated
  formatting context; `inline-flex` uses the same row as a shrink-to-content atomic inline box.
- Added computed-style coverage for both display keywords and layout regressions comparing
  `display:contents` flex trees with equivalent flattened references for both block flex and
  inline-flex.
- Focused pinned reftests `display-contents-flex-002` and
  `display-contents-inline-flex-001` moved from 0/2 to 2/2 with exact pixel matches.
- The unchanged WPT Static v1 manifest improved from 185/200 (92.50%) to 187/200 (93.50%),
  leaving 13 failures and zero render errors.
- Updated the project plan, compatibility history, code graph, code slices and wiki to record the
  new formatting boundary and its deliberate limits. Full Flexbox properties such as direction,
  wrapping, flexible lengths, ordering, alignment distribution and gaps remain future work.
- Final verification passed rustfmt, both generated-table checks, warning-free workspace Clippy,
  the complete workspace test suite, all Win32 CI smoke variants, the repeated 200-test WPT Static
  v1 probe, optimized release build and `git diff --check`.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,009,664 bytes,
  SHA-256 `1D948C02A1EA83745BD3655C39E79FB3B21F0A3A30711A051D9B42757B1B7322`.

## 2026-10-07 - JavaScript control-flow bytecode pass

- Expanded the original ECMAScript lexer/parser with blocks, `if/else`, `while`,
  `break`/`continue`, comma-separated variable declarators and short-circuit `&&`/`||`.
  Break/continue are rejected outside loops rather than accepted as fake syntax.
- Reworked bytecode compilation around patched jump targets. Logical operators preserve the
  original operand value on short-circuit; branch and loop conditions are explicitly removed from
  the operand stack so control-flow paths keep stack invariants.
- Reworked `JsRuntime` from a linear instruction iterator to an instruction-pointer VM with
  `Jump`, `JumpIfFalse`, `JumpIfTrue` and `Pop` execution.
- Added a bounded per-execution instruction budget (1,000,000 by default, configurable for tests)
  and a dedicated execution-limit error so runaway loops cannot monopolize the renderer thread.
- Added lexer, parser, compiler and runtime regressions for nested branches/loops, continue/break,
  multiple declarations, short-circuit side effects/value preservation and runaway-loop aborts.
  The op_js suite increased from 8 to 14 core tests, plus the existing probe tests.
- The unchanged Test262 Parser v1 manifest improved from 364/1983 (18.36%) to
  391/1983 (19.72%). This remains a parse-expectation score only; runtime Test262 conformance is
  not claimed.
- External compatibility refresh also reconfirmed WPT Static v1 at 187/200 (93.50%) with the same
  13 known failures and zero render errors.
- Full verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke, external compatibility refresh, optimized release build and
  `git diff --check`.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,009,664 bytes,
  SHA-256 `38C1C367533F5A0F083F0EA003A3B09F82B41042F4483C6229A7BD9441D29310`.
- Page `<script>` execution is still intentionally not connected. The next high-leverage JS
  work is objects/properties/prototypes, then functions/calls/lexical environments; those are the
  main blockers before DOM scripting can be wired honestly.

## 2026-10-07 - JavaScript object heap, members and prototype-chain pass

- Extended the lexer/parser with object and array literal punctuation, dot/computed member access,
  member assignment targets, shorthand object properties, numeric/string property names, sparse
  array elements and trailing commas.
- Added stable `ObjectId` reference values backed by a runtime-owned heap instead of embedding or
  copying property maps in `JsValue`. Strict equality now preserves object identity across globals
  and assignments.
- Added bytecode instructions for object/array allocation plus property reads/writes. Member
  assignment preserves JavaScript evaluation order and leaves the assigned value as the expression
  completion.
- Added own string-keyed properties, prototype-chain lookup, object-literal `__proto__` prototype
  setters, later `__proto__` mutation and cycle rejection. Duplicate literal prototype setters are
  rejected as syntax errors while shorthand `{__proto__}` remains an ordinary shadowing property.
- Added sparse arrays on the same heap model with numeric property keys, an own `length` property
  and automatic length growth when a higher array index is assigned. Primitive boxing remains
  partial; string `.length` is implemented using ECMAScript UTF-16 code-unit length.
- Kept allocation bounded with a 100,000-object runtime budget while garbage collection remains a
  later milestone.
- Expanded op_js core coverage from 14 to 22 tests. New regressions cover object identity,
  own/computed properties, assignment completion values, inherited lookup, prototype mutation and
  cycles, sparse arrays, dynamic length growth, UTF-16 string length, nullish property errors and
  the special-vs-shorthand `__proto__` grammar.
- The unchanged Test262 Parser v1 manifest improved from 391/1983 (19.72%) to
  408/1983 (20.57%). This is still a parse-expectation metric, not runtime Test262 conformance.
- External compatibility refresh reconfirmed WPT Static v1 at 187/200 (93.50%) with 13 known
  failures and zero render errors.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke, external compatibility refresh and optimized release build.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,009,664 bytes,
  SHA-256 `7F3FA3241F783E8AB8FE3B8F5F24596411AB5603DA1BEB99F7FEA50CCA5766E3`.
- Page scripting is still not wired. The next JS milestone is functions/calls with lexical
  environments and closures, followed by exceptions and then honest `<script>` integration.

## 2026-10-07 - JavaScript functions, lexical environments and closures

- Added `function` declarations/expressions, positional parameter lists, call expressions and
  `return` statements to the owned ECMAScript parser. Calls can be chained with member/call syntax,
  named function expressions keep their own recursive name, and top-level `return` is rejected.
- Extended bytecode with function templates, `CreateFunction`, `Call`, `Return`,
  `EnterScope`/`ExitScope` and `UnwindScopes`. Break/continue now unwind nested lexical blocks
  before jumping so control-flow exits do not leave the VM in a stale environment.
- Replaced flat global-only binding lookup with a runtime-owned lexical-environment arena. Scripts,
  functions and blocks now have explicit Global/Function/Block environments; let/const bind in the
  current block while var targets the nearest function/global environment.
- Function objects capture their creation environment and retain it after scope exit, enabling real
  closures that both read and mutate captured bindings. Function calls create parameter bindings,
  support missing arguments as undefined, recursion, anonymous/named function expressions and
  initial callable `name`/`length` properties.
- Added a 256-frame call-depth budget and a 100,000-environment allocation budget alongside the
  existing instruction/object budgets, so runaway recursion and unbounded scope creation fail with
  execution-limit errors instead of relying on the native stack indefinitely.
- Expanded op_js core coverage from 22 to 31 tests. New regressions cover block shadowing,
  function-scoped var, break/continue scope unwind, parameters/returns, recursion, persistent
  closures, exited-block capture, private named-function recursion and non-callable/call-depth
  failures.
- The unchanged Test262 Parser v1 manifest improved from 408/1983 (20.57%) to
  504/1983 (25.42%). This is still a parse-expectation metric, not runtime Test262 conformance.
- External compatibility refresh reconfirmed WPT Static v1 at 187/200 (93.50%) with 13 known
  failures and zero render errors.
- Full verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke, external compatibility refresh and optimized release build.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,009,664 bytes,
  SHA-256 `635A7C9CD1B66636DA08E114DB73F712FA0CE946DFA584AE9F477DA2CD9D9F41`.
- Function declaration hoisting, `this`, `new`, `arguments`, arrow/default/rest/destructuring
  forms, exceptions and fuller ASI are still missing. Page `<script>` execution remains
  intentionally disconnected until those semantics and the DOM binding boundary are further along.

## 2026-10-07 - JavaScript exceptions and broader control-flow pass

- Added C-style `for`, `do/while`, `switch/case/default`, switch fallthrough and the correct
  distinction between breakable loop/switch contexts and continue-only loop targets. Nested lexical
  scopes unwind before local jumps and switch-contained continue can target an enclosing loop.
- Added prefix/postfix `++`/`--` for identifier and member assignment targets. Runtime updates use
  the existing numeric conversion path, preserve the old value for postfix and new value for prefix,
  and still reject writes to const bindings.
- Added explicit JavaScript abrupt completions for `throw`, `try/catch/finally`, optional catch
  bindings, return, break and continue. Thrown values cross user-function calls into catch; finally
  executes for normal and abrupt completion and an abrupt finalizer overrides the prior completion.
- Added patched external break/continue targets to try bytecode so control can cross a try/finally
  boundary, execute the finalizer first, unwind the required lexical scopes and resume the enclosing
  loop or switch rather than being converted into an engine error.
- Added initial function-declaration hoisting within compiled statement lists. Direct declarations
  are instantiated before the remaining statements in scripts, blocks and function bodies, while
  full declaration instantiation, TDZ/var hoisting and Annex B block-function semantics remain later.
- The current C-style `for(let ...)` uses one lexical loop environment rather than the spec's fresh
  per-iteration binding, so closure capture across iterations is explicitly not complete yet.
- Explicit `throw` values are catchable, but runtime-generated Reference/Type failures still use
  the engine error path instead of JavaScript Error objects; catchable Error objects are a later
  runtime milestone.
- Reduced the temporary native-recursive call-depth budget from 256 to 64 after the previous limit
  was observed to overflow the Windows native stack before the guard fired. Explicit heap/VM call
  frames remain the proper long-term fix.
- Expanded op_js core coverage from 31 to 39 tests. New regressions cover for/do/switch execution,
  fallthrough, continue-through-switch, let/var loop scope, prefix/postfix update values, function
  hoisting, thrown values crossing calls, catch/finally return precedence and finally before
  break/continue.
- The unchanged Test262 Parser v1 manifest improved from 504/1983 (25.42%) to
  508/1983 (25.62%). This remains a parse-expectation metric, not runtime Test262 conformance.
- External compatibility refresh reconfirmed WPT Static v1 at 187/200 (93.50%) with 13 known
  failures and zero render errors.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke, external compatibility refresh and optimized release build.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,009,664 bytes,
  SHA-256 `7112D2E4DDBA728EE892C23D4EF7C8822941A1F18703637AE79A06106D0BB8B1`.
- Page scripting remains disconnected. The next JS priorities are `this`/`new`/`arguments`,
  JavaScript Error objects and catchable runtime failures, modern function/parameter forms,
  per-iteration loop bindings, labels/for-in/of and explicit VM call frames.

## 2026-10-07 - JavaScript this, constructors, arguments and Error objects

- Added reserved `this` and `new` syntax plus owned AST/bytecode support for constructor calls.
  Calls now distinguish ordinary invocation from member invocation so `obj.method()` preserves the
  base object as the receiver instead of discarding it during property lookup.
- Added a runtime global object used as non-strict `this` for bare calls and script-level `this`.
  User-function environments receive an immutable this binding plus an array-like arguments object
  with indexed entries and length.
- Every user function now owns an ordinary prototype object with a constructor backlink. `new`
  resolves constructor.prototype, allocates a receiver, calls the function with that receiver and
  implements the JavaScript constructor return rule: returned objects replace the receiver while
  primitive returns do not.
- Added initial built-in Error, TypeError and ReferenceError constructors/prototypes with name,
  message, prototype and constructor links. They work both as calls and with `new`.
- Runtime ReferenceError/TypeError failures raised inside a try region are now materialized as
  catchable JavaScript error objects. Explicit execution-limit failures remain engine-level guards
  and intentionally cannot be neutralized from script.
- Uncaught thrown Error-family objects now surface useful `Name: message` text instead of the old
  generic `[object Object]` rendering.
- Expanded op_js core coverage from 39 to 44 tests. New regressions cover parser/lexer this/new,
  method receivers, global-this bare calls, arguments indexing/length, constructor prototype links,
  constructor object-return semantics, built-in Error constructors and catchable runtime
  TypeError/ReferenceError objects.
- The unchanged Test262 Parser v1 manifest improved from 508/1983 (25.62%) to
  523/1983 (26.37%). This remains a parse-expectation metric, not runtime Test262 conformance.
- External compatibility refresh reconfirmed WPT Static v1 at 187/200 (93.50%) with the same
  13 known failures and zero render errors.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke, external compatibility refresh and optimized release build.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,009,664 bytes,
  SHA-256 `A02D5E283F92F303CD0E7EB27CBF0B4D4A0006F8C192475186440624B71B179E`.
- Explicit VM call frames are still pending; user-function calls currently recurse through the
  native Rust stack behind the temporary depth-64 guard. The next broad project pass shifts back to
  static-web readiness: positioning/overflow/media/font/background/radius work and a wider WPT
  subset, while M4 DOM bindings can begin in parallel once a narrow host boundary is defined.

## 2026-10-07 - Initial absolute/fixed positioning and WPT positioning baseline

- Extended computed `position` support from static/relative to
  `static|relative|absolute|fixed` while retaining the existing four inset longhands and cascade
  behavior. Added regression coverage for absolute/fixed keywords plus mixed px/percentage insets.
- Added an initial positioned-layout path in `op_layout`. Relative blocks keep their normal-flow
  contribution and translate only the decorations/text/images emitted by their subtree. Absolute
  and fixed blocks leave normal flow; absolute boxes resolve against the nearest positioned
  ancestor tracked by the layout context, while fixed boxes resolve against the viewport.
- The positioned ancestor stack stores the initial padding-box x/y/width needed by descendant
  absolute boxes. The first slice supports left/right horizontal placement, percentage horizontal
  insets and px top offsets while preserving existing block/table/image layout paths.
- Bottom-based absolute/fixed placement, vertical percentage insets, inline containing blocks,
  complete CSS2 absolute auto/overconstraint equations, sticky positioning and stacking/z-index are
  intentionally still open rather than approximated with invented geometry.
- Added three deterministic layout regressions covering nearest-positioned-ancestor absolute
  geometry, viewport-relative fixed geometry and relative visual translation without moving the
  following normal-flow block.
- Added a second pinned WPT reftest metric, `WPT Positioning v1`, with 100 deterministic tests from
  CSS2 positioning/visual formatting/dimensions and CSS Positioned Layout at the same pinned WPT
  revision. The sample intentionally includes unsupported sticky, vertical-writing and multicol
  families so it exposes the real layout gap.
- Initial WPT Positioning v1 baseline: **18/100 (18.00%)**, 82 failures and zero render errors.
  Existing WPT Static v1 remains frozen at **187/200 (93.50%)** so its history stays comparable.
- Generalized `wpt_probe` JSON/console suite identification from a hard-coded static-suite name to
  the manifest filename, allowing multiple versioned WPT metrics without mislabeled artifacts.
- CI sparse checkout now fetches the positioning/visual-formatting directories, compatibility
  artifacts include the new JSON/badge, successful main pushes publish that badge to the metrics
  branch, and README exposes the new WPT Positioning v1 badge beside the existing metrics.
- Test262 Parser v1 remains **523/1983 (26.37%)** after the preceding this/new/Error pass.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native startup smoke, WPT/Test262 external compatibility and optimized release build.
- The local release browser was rebuilt at `target/release/op_browser.exe`: 1,013,248 bytes,
  SHA-256 `096270BB253A940950DD70BC6AB6F611209D3E7CC0DF6E525D6F09FFCA0C52ED`.
- Next readable-static-web priorities are driven by the new positioning failures: sticky/abspos
  sizing and containing-block semantics, then overflow, media queries, font faces, background
  images and border radius. The old 13 WPT Static failures remain visible but no longer monopolize
  compatibility work.

## 2026-10-07 - Positioned geometry / definite-height pass

- Made the main engine-to-layout path viewport-height-aware while preserving compatibility wrappers
  for existing width-only layout callers. Fixed positioning now resolves against the actual viewport
  width and height instead of a width-only synthetic context.
- Extended positioned containing blocks with definite height and added a direct block-height basis
  stack for percentage-height resolution. Positioned ancestors expose their padding-box geometry;
  explicit heights are min/max-clamped before descendants use them as a percentage basis, while
  auto-height boxes are not incorrectly made definite by min-height alone.
- Completed the next coherent absolute/fixed geometry slice: vertical percentage top/bottom insets,
  bottom-only placement, opposing left/right auto-width stretching, opposing top/bottom auto-height
  stretching, right-side margin accounting, and percentage relative vertical offsets when the direct
  containing block height is definite.
- Fixed computed-style inset parsing so percentage values are accepted for `top` and `bottom`;
  previously horizontal percentage insets survived cascade while vertical ones were discarded before
  layout could use them.
- Prevented the self-collapsing zero-height fast path from swallowing absolute/fixed blocks and taught
  that analysis to use a definite containing-height basis when one exists.
- Added regressions for fixed bottom/percentage-right placement against an 800x600 viewport,
  four-inset absolute auto stretching inside a definite positioned ancestor, and percentage-height
  descendants of a max-height-clamped positioned parent.
- The unchanged WPT Positioning v1 manifest improved from **18/100 (18.00%)** to
  **21/100 (21.00%)**, with 79 failures and zero render errors. WPT Static v1 remains
  **187/200 (93.50%)**, and Test262 Parser v1 remains **523/1983 (26.37%)**.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native Win32 startup smoke, the pinned WPT/Test262 compatibility refresh, and the optimized
  release build.
- The rebuilt local browser at `target/release/op_browser.exe` is **1,017,856 bytes** with
  SHA-256 `5B24F2B210E89CFFE32D859B05993360FA62027631273B285946C7AFBCA2B24D`.
- Remaining positioning priorities are inline containing blocks, static-position and negative-margin
  cases, the rest of the CSS2 absolute-position constraint/auto-margin equations, then sticky and
  overflow.

## 2026-10-07 - Inline static-position / inline-block / intrinsic SVG pass

- Added initial `display:inline-block` computed-style support and an atomic inline-block layout path.
  Auto-width inline blocks use shrink-to-fit sizing, run their contents through a local block/BFC
  context, and contribute one atomic box to the surrounding inline formatting context.
- Added horizontal margins to inline fragment advance, including negative margins, while keeping
  those margins outside the painted border/background geometry. This closes the negative-margin
  static-position case without introducing test-name-specific behavior.
- Absolute/fixed inline boxes now leave a zero-width marker in the inline sequence. Auto-inset
  static positions therefore use the actual inline cursor and line y-coordinate without consuming
  inline width or forcing the surrounding line to flush.
- Extended positioned `width:auto` handling with an initial shrink-to-fit path for cases that are
  not stretched by opposing left/right insets.
- Extended `op_image` with bounded intrinsic metadata and an initial SVG image slice. Replaced
  sizing can now consume intrinsic width, height and ratio independently, including partial and
  ratio-only SVG intrinsics, while retaining existing encoded-byte, dimension and pixel budgets.
- Added regressions for inline absolute static markers, atomic inline-block margin geometry and the
  expanded replaced-element intrinsic sizing rules.
- The unchanged WPT Positioning v1 manifest improved from **21/100 (21.00%)** to
  **25/100 (25.00%)**, with 75 failures and zero render errors. The newly passing slice includes the
  negative-margin absolute-position case and three replaced-element min/width cases. WPT Static v1
  remains **187/200 (93.50%)**, and Test262 Parser v1 remains **523/1983 (26.37%)**.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native Win32 startup smoke, the pinned WPT/Test262 compatibility refresh, and the optimized
  release build.
- The rebuilt local browser at `target/release/op_browser.exe` is **1,039,360 bytes** with
  SHA-256 `E428E9A4DBFF3D4D632FE7EEBF4993EE73B25EAFB4F7DFBE15DB221D33F1018C`.
- Remaining positioning priorities are full split-inline/inline containing-block geometry,
  block-level static-position directionality, CSS2 absolute-position overconstraint/auto-margin
  equations, sticky positioning and overflow.

## 2026-10-07 - CSS2 split-inline continuation pass

- Reworked block-inside-inline handling around explicit continuation nodes in the parent-linked
  `InlineBoxes` arena. Later inline descendants resolve to the newest continuation instead of
  reopening the original fragment after an intervening block.
- Split fragments now suppress the correct logical horizontal edge: LTR ending fragments drop the
  right edge and continuations drop the left edge; RTL reverses those physical sides. Added initial
  inherited computed `direction:ltr|rtl` support specifically for this logical fragment behavior;
  this does not claim bidi text reordering or vertical-writing support.
- Added split-fragment history so empty intermediate continuations preserve a zero-width line box
  only when CSS2 requires it. This distinguishes whitespace-only block separators from cases where
  real inline content already appeared before adjacent block children.
- Relative-positioned inline ancestors now carry their visual offset onto block and float descendants
  produced by a split while leaving normal-flow positions and float exclusion geometry unchanged.
- Large finite CSS lengths are no longer rejected solely for exceeding an arbitrary one-million-unit
  parse cap. They remain computed values and are bounded when converted to used integer layout
  geometry, which keeps extreme off-screen insets safe without turning them into `auto`.
- Updated deterministic inline regressions to compare block-inside-inline output against explicit
  start/middle/end fragment references, including the required whitespace-between-blocks line.
  Added computed-style coverage for direction inheritance/override and very large finite insets.
- The unchanged WPT Positioning v1 manifest improved from **25/100 (25.00%)** to
  **36/100 (36.00%)**, with 64 failures and zero render errors. The pass closes the empty-span,
  split-inline/removal, whitespace-between-blocks, relative-inline float and large-negative-inset
  slices without changing the manifest.
- WPT Static v1 remains **187/200 (93.50%)** and Test262 Parser v1 remains
  **523/1983 (26.37%)**.
- Final verification passed rustfmt, warning-free workspace Clippy, the complete workspace test
  suite, native Win32 startup smoke, the pinned WPT/Test262 compatibility refresh, and the optimized
  release build.
- The rebuilt local browser at `target/release/op_browser.exe` is **1,049,088 bytes** with
  SHA-256 `70789BDDDE62FA59C01268250E1F820D97707EE5D9E40BC7D9DCCB7E20A8D9B1`.
- Remaining positioning priorities are real inline containing-block rectangles for absolute
  descendants, CSS2 content-height/line-height cases, remaining absolute-position equations,
  vertical writing/multicol, sticky positioning and overflow.

## 2026-10-08 - CSS2 absolute/fixed margin constraint pass

- Fixed the old ordinary block auto-margin resolver being reused for absolute/fixed width,
  which centered positioned boxes against the entire viewport even when explicit insets
  constrained the available space.
- Non-replaced absolute/fixed blocks now distribute horizontal auto margins across the free
  space between definite left/right insets. One-auto-margin, both-auto-margin, negative
  free-space LTR/RTL, right-only and left-only inset cases use CSS2-style placement.
- Fixed horizontal overconstraint anchoring: left inset wins in LTR, right wins in RTL.
  Solved margins are passed to the actual block renderer, not only to its x-coordinate.
- Added corresponding vertical auto-margin resolution when top/bottom and a definite used
  height exist, including top/bottom-only auto-to-zero and negative-space bottom assignment.
- Added four deterministic regression tests for horizontal/vertical auto margins, negative
  free space and direction-dependent overconstraints; all seven absolute-related unit tests pass.
- Rechecked the same pinned external manifests: WPT Static v1 **187/200 (93.50%)**,
  WPT Positioning v1 **36/100 (36.00%)**, Test262 Parser v1 **523/1983 (26.37%)**.
  This targeted correction has no change to those frozen subset scores; it closes real
  project-observed geometry gaps without inventing a metric gain.
- Remaining positioned gaps: inline containing blocks, replaced/complex constraints,
  sticky, stacking/z-index, vertical writing/multicol and overflow.
- Final local verification passed cargo fmt --check, warning-free workspace Clippy,
  all workspace tests, Win32 startup/paint smoke and optimized release build.
- Updated local Windows executable: `target/release/op_browser.exe`, **1,051,136 bytes**,
  SHA-256 `36E7CDBE96D3F1D1E9CE6AD60998F52262B0645D2A72BB02987AF37256F2E4EE`.

## 2026-10-08 - Initial relative-inline containing rectangles

- Preserve `position:relative` inline ancestors as arena box nodes even without visible
  backgrounds or borders; this gives absolute descendants a real nearest positioned inline
  containing-block identity rather than always falling back to block/viewport geometry.
- Add first/last fragment geometry emitted from the normal line formatter, with direction-aware
  LTR/RTL padding edge resolution and definite height for percentage-positioned descendants.
- Translate relative inline decorations, text, images and atomic content visually without
  consuming extra inline advance or normal-flow height. Nested relative offsets accumulate.
  Fixed-position descendants continue to resolve against the viewport.
- Route absolute/fixed descendants through zero-width inline markers when the containing inline
  path has a relative ancestor, while retaining block-level static-position fallback inside
  unrelated unpositioned inline elements.
- Avoid creating spurious empty continuation lines for undecorated relative inline nodes and
  prevent metadata-only boxes from blocking normal empty-block margin collapse.
- Added five deterministic inline integration tests for undecorated ancestors, nested/viewport
  precedence, wrapping, RTL fragment edge selection and preservation of legacy static positions.
- Pinned compatibility metrics unchanged after regression correction: WPT Static v1
  **187/200 (93.50%)**, WPT Positioning v1 **36/100 (36.00%)**, Test262 Parser v1
  **523/1983 (26.37%)**. Initial implementation temporarily dropped two positioning
  cases; selective marker routing and empty fragment fixes restored the baseline.
- Known limitation: split inline ancestors spanning distinct block/line formatter runs do
  not yet accumulate one complete containing rectangle; vertical writing, bidi reordering,
  multicol and stacking/z-index remain unimplemented.
- Final verification passed rustfmt --check, workspace Clippy with -D warnings, full
  workspace tests, Win32 startup/paint smoke, pinned compatibility suites and release build.
- Rebuilt local `target/release/op_browser.exe`: **1,056,256 bytes**, SHA-256
  `0DEE29CA9CB3A15AB2A4FDA4B4EF2EA5F880ACA04FBB2453EF6342EFE189036D`.

## 2026-10-08 - Cross-run inline containing geometry and RTL static offsets

- Persist positioned inline fragment rectangles at the flow-context level rather than losing
  them after each local line-layout emission. Position-absolute children with relative inline
  ancestors now wait until all continuations are known across intervening block descendants.
- Add a bounded, index-drained deferred positioned queue: later absolute subtrees can enqueue
  their own nested relative inline descendants, which are resolved in the same pass.
  Independently formatted table, inline-block, inline-flex and atomic block subtrees drain
  their own pending positions before being transferred to their parent output.
- Carry deferred coordinates, fallback containing geometry and fragments through outer relative
  block translations. The static position now includes hypothetical flow width, allowing
  right-to-left absolutely/fixed positioned blocks with unspecified horizontal insets to anchor
  to their hypothetical flow right edge instead of the whole viewport.
- Eight new deterministic inline-layout regressions: spanning block-split fragments, markers
  before the last fragment, relative translation, nested deferred descendants, RTL continuations,
  RTL static absolute/fixed blocks and background geometry parity.
- Pinned external metrics remain WPT Static **187/200 (93.50%)**, WPT Positioning
  **36/100 (36.00%)**, Test262 Parser **523/1983 (26.37%)** with no new render errors.
- Investigated an intrinsic inline font-height correction; although several failed WPT pixel
  distances improved, it newly failed a previously passing static link-background test by one
  pixel row. Rolled that experimental correction back rather than accepting the regression.
  The known content-height/line-height cases remain for a dedicated typography pass.
- Full workspace rustfmt, Clippy with -D warnings, cargo tests, Windows startup/paint smoke
  and optimized release build passed. Rebuilt `target/release/op_browser.exe`:
  **1,058,304 bytes**, SHA-256
  `848E3E20616377D09A2B453CE76FBEB9175D0F50E0516778587F5F0B8C9BB25A`.

## 2026-10-08 - WPT reftest pixel-diagnostic output

- Add explicit `wpt_probe --dump-failures DIRECTORY`. Failed rendered test/reference
  images are written as Windows-compatible top-down 32-bit BGRA BMP pairs named
  with their 1-based manifest case number; no new encoder dependency.
- Validate dimensions and buffer length and guard 32-bit BMP size overflow.
  Limit dumps to the first 12 rendered failures; normal CI and probe use save nothing
  unless the flag is explicitly supplied. Parser and score semantics are unchanged.
- Add automated coverage for BMP structure, native BGRA byte order, top-down pixel
  orientation and invalid buffer dimensions. Manually exercised the flag on five
  focused WPT cases. This diagnosed a single-row background difference that caused
  a temporary Static-suite regression, allowing the suspect typography change to
  be reverted before publication.
- Verified the bounded dump behavior with a 15-case failing manifest: exactly 24 BMP
  files (12 test/reference pairs) were written, with all 15 failures still counted.
- Final workspace rustfmt check, Clippy with -D warnings, all workspace tests and native
  Win32 startup/paint smoke passed. The release browser binary from the layout commit
  remains unchanged.

## 2026-10-08 - Font-based inline content boxes, final-line baselines and CSS2 paint phases

- Inline background/border boxes now use their own font ascent/descent plus padding/borders,
  independently from line-height, which continues to control the strut and half-leading.
  Previous nested box tests were updated to the font-based geometry.
- The line formatter exposes the last in-flow baseline to its enclosing layout context.
  Inline-blocks use this baseline for atomic vertical alignment, with a bottom-border
  fallback when no line box exists.
- Added a Block/Inline paint-layer marker to decorations. Backgrounds and borders of
  block boxes now paint before inline decoration backgrounds/borders; this avoids
  following block backgrounds erasing inline text-area ink that extends beyond its
  line box. This is a preliminary paint phase, not full stacking-context support.
- Added focused inline-block alignment and overlapping paint order tests. The frozen
  WPT Positioning v1 manifest improved from 36/100 to **38/100 (38%)**; WPT Static v1
  remains 187/200 (93.50%), Test262 Parser v1 remains 523/1983 (26.37%), with zero
  render errors.
- Final rustfmt, warning-free workspace Clippy, all Rust workspace tests, pinned WPT/Test262
  probes and Win32 startup/paint smoke passed.
- The active Windows browser process held `target/release/op_browser.exe` open, so the
  optimized release build was produced independently and copied to
  `target/release/op_browser_next.exe`, without terminating the user's browser session.
  New binary: **1,057,792 bytes**, SHA-256
  `282E9647DE05520A66F15C7E0C27266C8CC44C83F32C0BD6F5CDA150274C8014`.
  To update the regular executable, close the running browser and replace it with
  `op_browser_next.exe`; do not overwrite an active Windows executable.

## 2026-10-08 - First foreground paint phase for positioned elements

- Add PositionedBlock/PositionedInline decoration phases and PositionedText/PositionedImage
  layout items; all four variants retain index identity when line, atomic and block
  formatters merge their paint streams.
- Context records an output-order cursor and promotes absolute/fixed descendants to a
  foreground paint phase, so positioned backgrounds and glyphs/images paint after
  normal-flow text rather than beneath it. Standalone relative blocks are promoted so
  relatively shifted table captions can cover earlier absolute indicator boxes.
- Identified and corrected a WPT Positioning regression during implementation: blindly
  promoting all descendants of a relative parent drew its normal text over nested
  absolute children. A relative parent containing positioned outputs avoids whole-
  subtree promotion until the engine has a real nested stacking-context tree.
- Add end-to-end tests for absolute/fixed foreground paint, relative caption precedence
  and positioned image ordering after normal text. Frozen compatibility manifests hold
  WPT Static **187/200**, Positioning **38/100**, Test262 Parser **523/1983**.
- Known limitations: nested stacking contexts/source order, computed z-index, negative
  stacking levels and selective inline-relative context promotion remain future work.
- Final rustfmt --check, warning-free Clippy, all workspace tests, fixed WPT/Test262 suites,
  and native Win32 smoke passed. Optimized Windows release was built into the primary
  `target/release/op_browser.exe` path after the former process stopped. Superseded
  `op_browser_next.exe` was removed, avoiding confusion between generations.
  EXE: **1,058,816 bytes**; SHA-256
  `9D91731725C606C1FDD0C6B73A39BE27B38AF1ACDBE98060B096AB632A814304`.

## 2026-10-08 - Flat positioned z-index paint ordering

- Complete previously started computed `z-index`: signed integer levels, auto,
  inherit/initial/unset CSS keywords and rejection of fractional/dimension values.
- Carry the level into layout Style and tag positioned block/inline decorations,
  text and images with PaintKey, preserving nested independently positioned keys.
- Sort positioned paint groups by level and node creation order, then paint each
  group's decorations followed by text and images. Static outputs remain normal.
- CSS cascade, native paint order, reflow and same-level tie regressions added.
- Frozen WPT Static 187/200 (93.50%) and Positioning 38/100 (38.00%);
  zero render errors. Negative groups still paint over normal flow; nested atomic
  stacking contexts and real DOM-order painting remain future work.

## 2026-10-08 - Initial atomic block stacking contexts

- Create PaintGroup relationships from positioned ancestors with explicit computed
  z-index (or fixed positioning), using finalized DOM preorder rather than arena
  creation order. Derived metadata includes visually empty context ancestors.
- Promote explicit-z relative blocks as atomic groups even when they contain
  independently positioned descendants, while preserving nested output keys.
- Replace global flat paint ordering with an iterative parent/child traversal.
  Negative root groups now paint below in-flow block backgrounds; negative nested
  groups paint above their context background but below its inline foreground.
- Add regressions for high-z descendants inside low-z parents, empty context
  isolation, negative root-level layering, and HTML foster-parented DOM ties.
- Frozen WPT Static v1 remained 187/200 (93.50%) and Positioning v1 remained
  38/100 (38.00%), with no render errors. Auto-z edge cases, positioned inline
  contexts and full CSS painting phase interleaving remain unimplemented.

## 2026-10-08 - Relative inline z-index and atomic descendants

- Give relative inline boxes an optional PaintKey. Traverse InlineBoxes ancestry
  to tag fragment backgrounds, text, and images with the nearest positioned key.
  This retains layering across wraps and keeps nested explicit-z spans atomic.
- Auto-z relative inline groups do not trap explicitly stacked children; those
  children retain their own ancestor stacking-context relationships.
- Associate ordinary nested InlineAtomic decoration/text/image output with the
  enclosing inline key, preserving independently positioned nested records.
  Use PaintGroup.inline_owner to paint the relative inline background before
  nested inline-block backgrounds without reversing ordinary block paint order.
- Fix an index-out-of-bounds panic: local inline-block, inline-flex, and
  inline-table contexts now clear the outer inline box arena reference before
  formatting independent content.
- Add five engine regressions: explicit z-index layering and reflow, nested
  explicit-z containment, auto-z escape, wrapped fragment grouping, and atomic
  inline-block ordering. All Rust workspace tests and strict Clippy passed.
- Frozen WPT Static v1 remained 187/200 (93.50%); WPT Positioning v1 remained
  38/100 (38.00%); zero render errors on both. Full CSS paint ordering
  and all stacking-context triggers remain future work.

## 2026-10-08 - Relative auto-z paint order for blocks and inline-blocks

- Remove the previous shortcut that left relative blocks in the normal paint
  phase whenever they contained independently positioned children.
  Tag only the parent's own unpositioned decoration/text/image outputs with
  its PaintKey. Auto-z uses level zero and does not create an ancestor atomic
  context; explicit-z descendants retain their own keys.
- Verify CSS source-order ties with earlier z=0 absolute siblings for both
  relative blocks and relative inline-blocks. Both tests failed before the
  patch and pass after it. A positive child still escapes an auto-z parent's
  paint group; a negative child remains behind the parent's own background.
- Validate explicit-z inline-block atomic containment with higher-z descendants,
  including a reflow round trip.
- Add five focused engine regression tests. Entire Rust workspace test suite
  and strict Clippy pass. Frozen WPT Static v1 187/200 (93.50%), Positioning v1
  38/100 (38.00%), zero render errors. Remaining auto-z paint-phase interleaving
  and additional stacking context triggers still need work.

## 2026-10-08 - Relative table parts and intrinsic auto column widths

- Improve table auto column sizing: include explicit pixel-sized in-flow descendant
  blocks in cell intrinsic widths, then cap preferred auto column totals by
  available width instead of stretching all columns to the parent.
- Traverse each table cell's structural DOM ancestors to apply CSS relative
  offsets from table rows, row groups, headers, footers, and positioned cells.
  Translate decoration, text, image, and independently positioned outputs without
  changing normal grid flow placement. Positioned td backgrounds receive paint
  keys, and relative row/section backgrounds become separate painted rectangles.
- Diagnose three final single-pixel failures using rendered BMP comparisons:
  an empty row with only an absolute child was painting a 1px green section
  background. Suppress this visual artifact without removing the grid track.
- Temporarily establish a table-part containing block for absolute descendants
  during cell layout. The preceding tbody contributes the unshifted row origin,
  and its relative visual offset is applied after layout. This corrects tfoot
  children that previously ignored preceding row heights.
- Add integration regressions for relative tbody geometry, relative td background
  layering, tfoot containing-block coordinates, and no stray pixel for an
  absolute-only table row. Clippy is enforced without warnings.
- Frozen WPT Positioning v1 improves from 38/100 (38.00%) to 53/100 (53.00%):
  +15 passing tests. Frozen WPT Static v1 remains 187/200 (93.50%), no render
  errors on either suite. Further work remains for complex table spanning,
  row backgrounds, auto wrapper sizing, and exact CSS painting phases.

## 2026-10-08 - Auto table wrapper intrinsic-width alignment

- Fixed a real render inconsistency: auto table grid columns were already
  shrink-to-intrinsic, but the outer table background/borders and captions
  kept the parent's full available width. A 60px table painted as 300px.
- Resolve the wrapper's content width from the intrinsic column minimum and
  preferred widths before laying out its captions, border/background or cells.
  Include the table's horizontal border spacing, padding and border extras
  in the final geometry. Preserve authored explicit widths and min-width.
- Prevent table-layout:fixed with width:auto from accidentally switching to
  the fixed track algorithm after internal width resolution.
- Six engine regression tests cover one/two-column shrink-wrap, border-spacing
  and extras, authored table width, fixed-layout auto width and min-width.
- Frozen WPT Static v1 stays 187/200 (93.50%), Positioning v1 stays
  53/100 (53.00%), zero render errors. More table sizing and row background
  work remains.

## 2026-10-08 - Rowspan height reconciliation and row-origin correction

- Fix table layout treating a rowspan cell's entire natural height as the
  starting row's height, then adding later row heights again. Example:
  120px rowspan across two 20px rows produced a 140px table.
- Measure single-row cells and baselines first. Sort spanning cells by their
  final covered row; calculate the covered track height including internal
  border-spacing, and add shortages to the last covered track. Recalculate
  final row origins and shift subsequent cells' decoration, text and images
  without changing the measured cell content.
- Set rowspan decoration heights and vertical alignment from the corrected
  interval. Keep colspan intrinsic-width distribution unchanged.
- Add three end-to-end table regressions: two-row rowspan height, overlapping
  multi-row spans followed by another row, and vertical border-spacing and
  following-row placement. Verify the existing colspan regression as control.
- Frozen WPT Static v1 remains 187/200 (93.50%), WPT Positioning v1 remains
  53/100 (53.00%), both with zero render errors. Full CSS row-height
  distribution, row-group backgrounds and baseline corner cases remain future
  work.

## 2026-10-08 - WPT Static near-black colors, select text, and SVG text references

- Re-run pinned Static v1 baseline (187/200) and inspect all 13 failures.
- Diagnose OKLab/OKLCH with 0.0001% lightness: direct sRGB component clipping
  made visible colored pixels rather than black. Add dark-end chroma reduction
  only where achromatic output rounds to black in an 8-bit surface. Preserve
  bright out-of-gamut color handling for two already passing Display P3 green
  references; the initial unrestricted chroma-mapping prototype regressed
  those cases, so the final logic remains intentionally limited.
- Diagnose the 239-pixel select reftest difference to a directly rendered text
  node inside select without option; suppress that raw text in collection while
  preserving visible sibling content and hidden option handling.
- Diagnose the SVG reftest: defs and display:contents SVG text were being
  painted as regular text, while use did not expand the referenced text.
  Add bounded SVG ancestry and id lookup with basic use-to-text expansion,
  and limit rendering for SVG display:contents where required.
- Add focused engine regressions for select text and SVG definitions/use
  behavior, plus a color regression checking black at near-zero OKLab/OKLCH
  and preserved bright wide-gamut results. Pinned Static v1 now passes
  191/200 (95.50%), up from 187/200 (93.50%). Nine static tests remain.
- The remaining features include ICC color handling, tagged PNG backgrounds,
  full opacity/filter compositing, CSS :visited state, first-line effects and
  bidi. No WPT fixtures, thresholds or reference images were altered.
  Current CSS Color 4 Rec.2020 transfer is gamma 2.4, which differs from
  the expected colors in two pinned references. Further full-spec work is
  required for legitimate 200/200.

## 2026-10-08 - First nested group-opacity and filter compositing

- Investigate the nine remaining WPT Static failures. Confirm the contemporary
  CSS Color 4 Rec.2020 reference mandates a display-referred gamma of 2.4;
  preserve standards compliance rather than modifying historic WPT references.
- Add non-inherited computed CSS opacity and a single invert() filter with
  global keywords, percentage/number support, clamping, and a conservative
  parser that rejects unimplemented filter chains.
- Preserve effect ownership in layout paint groups, including static block
  owners and positioned child contexts. The paint builder wraps affected
  contexts in BeginLayer/EndLayer markers, retaining the stacking traversal.
- In the shared Win32 GDI painter, render nested groups to paired black/white
  offscreen DIBs, reconstruct alpha coverage, apply inversion to the
  premultiplied channels and composite once at the owning group opacity.
  Bounded layers use a 4M-pixel/4096px cap and a depth limit of 32. On
  failure, preserve document content with an unfiltered fallback.
- Add GDI tests proving overlapping rectangles retain uniform half-opacity,
  nested invert under parent opacity yields uniform light-blue, and CSS
  computed style tests for cascade/non-inheritance/invalid values.
- The previously failing WPT Static
  css/css-color/composited-filters-under-opacity.html now passes. Pinned WPT
  Static improves 191/200 -> 192/200 (96%), Positioning stays 53/100
  (53%), both with no render errors. ICC images, shadows, color gamut
  mapping, more filter functions and full SVG remain incomplete.

## 2026-10-08 - Self-link visited semantics, tiled CSS background URLs, ICC PNG conversion

- Start from commit eacdcc9, WPT Static 192/200 and Positioning 53/100.
- Treat an empty href as a known visited self-navigation to the current
  document while retaining unvisited matching for other URLs until history
  storage and history-leak-resistant styling exist. This closes the pinned
  color-mix-currentcolor-visited reftest. Selector tests cover empty href,
  external URLs, fragments and links without href.
- Add first CSS background-image URL support to the existing computed
  cascade. Track declaration stylesheet origin; handle !important, shorthand
  reset and explicit inherit. Feed URLs into the worker's budgeted page
  image loader without introducing a new fetch or rendering engine.
- Store decoded background image Arcs with ordinary block/table/cell
  decorations and emit a separate BackgroundImage paint command. Repeat
  natural image tiles with a saved GDI clip and a finite tile budget;
  retain the CSS background color and border paint phases. Tests verify
  cascade and visible pixel colors at tile and clip boundaries.
- Fix WIC ICC PNG handling: GetColorContexts first reports the number of
  contexts, but the caller must create IWICColorContext objects for the
  actual array before requesting profile contents. Transform embedded
  profiles to the sRGB destination using IWICColorTransform prior to
  PBGRA conversion. The pinned swapped-red-green PNG now decodes as
  green #009900, matching the tagged sRGB PNG. Conditional test checks
  the pinned WPT fixtures if present; normal codec tests remain independent.
- Frozen Static v1 improves 192/200 -> 194/200 (97.00%), with 0 render
  errors and no fixture, threshold or exact-comparison changes. Positioning
  remains 53/100. Remaining Static failures: CSS @color-profile,
  currentcolor-003 effects, XYZ (author-specified fuzzy not used by our
  exact comparator), bidi first-line, and two Rec.2020 reference cases.
- Limitations: only a single default-repeat image layer with no background
  position/size/multi-layer controls, no ICC @color-profile rule at this
  commit, and no private arbitrary visited URL history state.

## 2026-10-08 - Bounded CSS Color 5 named ICC profiles

- Start from 05919f9 with Static WPT 194/200 and Positioning 53/100.
- Implement a token-aware @color-profile --name { src:url(...) }
  discovery pass for inline/linked author styles, supporting quoted or
  unquoted URLs and ignoring unrelated CSS strings and invalid prelude
  names. Stop emitting an incorrect unsupported-at-rule diagnostic.
- Load ICC binary resources relative to each effective stylesheet
  address through the existing filtered network loader. Bound traversal
  (20k DOM nodes), profile requests (8), payload (1 MiB aggregate),
  and number of extracted declarations (16/sheet). Unknown or invalid
  profiles do not paint made-up colors.
- Extend op_image's WIC bridge to convert standalone 3-channel RGB
  source values to output sRGB through a 1x1 color-managed bitmap.
  Validate with pinned swapped.icc: [153,0,0] becomes [0,153,0].
- Before computed-style cascade, scan matched style declarations,
  including pseudo-elements, for valid color(--profile R G B) tokens.
  Resolve numeric and percentage channels to bytes; replace only the
  recognized function token span, leaving other values and CSS strings
  intact. Memoize conversions per prepared document.
- Add parser extraction, token-safe CSS rewriting and WIC conversion
  regressions. Frozen CSS color at-color-profile-001.html now passes:
  Static 194/200 -> 195/200 (97.50%) with no fixture edits. Remaining
  exact-pixel Static cases are currentcolor-003, predefined-012,
  rec2020-001, xyz-003, and first-line-bidi-002.
- Limitations: RGB-only custom profiles, no alpha/device-CMYK syntax,
  incomplete general CSS Color 5 handling; unchanged exact-pixel
  WPT comparator does not apply WPT fuzzy metadata.

## 2026-10-08 - First-line pseudo fragment painting and WPT bidi match

- Start from commit 6e5fddc with frozen Static WPT 195/200.
- Inspect the remaining five cases. Confirm actual XYZ blue = 244 vs
  the explicit reference = 245, while WPT's own maxDifference=0-1
  metadata permits such quantization; retain the strict unchanged
  pixel-exact checker. Confirm Rec.2020 gamma 2.4 remains specified by
  CSS Color 4 despite two earlier test reference values expecting brighter
  greens; do not introduce test-specific conversion constants.
- Extend CSS selector grammar with ::first-line and legacy :first-line,
  collect pseudo declarations in the author cascade, and resolve their
  fragment pseudo styles without creating generated DOM content.
- Pass an optional first-line text/background style into inline Lines
  only for the host block's final collected inline sequence. Apply the
  color to inheriting text runs only on the actual first flush. Draw the
  background as inline ink behind the first-line text, not subsequent
  lines. After comparing actual/reference paint screenshots, align the
  first-line rectangle to the same GDI text metrics as ordinary inline
  spans rather than using line-height leading.
- Add engine tests for a forced break (first-line green, second-line red)
  and reference-equivalent background height. The previously failing
  selectors/first-line-bidi-002.html now passes pixel-for-pixel.
- Pinned WPT Static improves 195/200 -> 196/200 (98.00%), no render
  errors, unchanged tests and thresholds. Four failures remain:
  currentcolor-003, predefined-012, rec2020-001 and xyz-003. The first
  still needs first-line currentcolor inherited decorations, gradients,
  outline/box/text/drop shadows; the others need precision/spec/reftest
  reconciliation without falsifying comparison scores.

## 2026-10-08 - Dynamic currentcolor in first-line inline decorations

- Start from commit 78dc150 and frozen Static WPT 196/200.
- Capture actual/reference currentcolor-003 renders: first and third
  lines had correct green text but red descendant inline backgrounds and
  borders, while the second line should remain red.
- Preserve currentcolor dependence in computed background-color and
  per-side border-color cascade results. Propagate these flags to inline
  box styles rather than treating matched explicit red as currentcolor.
- At the first actual line flush, re-resolve dependent background and
  border decoration colors only when the child inherits the host color
  changed by ::first-line. Leave explicit red paint, separately blue
  child text/backgrounds, and later-line ink unchanged.
- Add engine regression for dependent vs explicit colors, including
  forced line breaks and a separately colored child. The unchanged
  currentcolor-003 WPT test now matches pixel-for-pixel.
- Static v1 improves from 196/200 to 197/200 (98.50%). Three exact
  failures remain: predefined-012 and rec2020-001 (legacy green refs
  versus current CSS Color 4 gamma 2.4), and xyz-003 (one channel byte
  within its own WPT fuzzy metadata). Test fixtures, thresholds and
  manifest are unchanged.

## 2026-10-08 - Standard UA medium font and opt-in WPT fuzzy metadata report

- Start from bdbdb58, frozen strict Static 197/200 and Positioning 53/100.
- Verify the 2026-10-07 CSS Color 4 Candidate Recommendation explicitly
  specifies Rec.2020 BT.1886 gamma 2.4 (rather than camera OETF);
  keep legitimate color conversion instead of changing constants only
  to match two stale green-reference samples.
- Inspect xyz-003 original meta name=fuzzy:
  maxDifference=0-1;totalPixels=0-18432. Exact rendering differs
  only by one blue channel byte, but the 18px default made the
  box 23328 pixels, too large to qualify under the authored allowance.
- Normalize initial UA font-size 18px -> 16px, aligning with typical
  browser medium defaults and 12em x 6em = 192x96 = 18432 pixels.
  Update exact expected CSS rem, block, inline, line and typography
  test dimensions and add an explicit initial-font/rem regression.
  Frozen WPT Positioning remains 53/100; Static exact still 197/200.
- Add --report-wpt-fuzzy to the existing wpt_probe without changing
  default behavior. Use op_html::Tokenizer on the original WPT file,
  parse optional global/reference-specific fuzzy meta values (including
  inclusive ranges), and measure observed largest channel difference
  together with total differing pixels. Both authored bounds must pass.
  Unmarked tests receive no additional tolerance. Add tests for
  malformed bounds, overrides, inclusive ranges and independent limits.
- On the SAME pinned manifest and render output, report strict Static
  197/200 (98.5%), WPT metadata-aware 198/200 (99%), Positioning
  53/100. rec2020-001 and predefined-012 remain failures in both
  modes. No edits to frozen fixtures, manifest, output-pixel comparison,
  or original CI/JSON metric.

## 2026-10-08 - Documentation audit, Wiki refresh, connected Code Graph and Code Slicer

- Audit README, AGENTS.md, docs, 17 existing local Wiki pages, CI workflow
  and GitHub Wiki availability. Correct outdated project overview and
  compatibility descriptions, add current status, roadmap, code-intelligence
  and known-divergence Wiki navigation pages. Local Wiki now remains the
  version-controlled documentation source until the separately hosted
  OPBrowser.wiki.git repository is initialized.
- Verify the current W3C CSS Color 4 CRD (7 October 2026) defines Rec.2020
  as BT.1886 display-referred gamma 2.4. Classify rec2020-001 and
  predefined-012 as known non-blocking legacy-reference divergences
  without deleting/skipping their WPT entries, making them pass in a
  reporting branch, or changing RGB conversion for test-specific output.
  Review this determination on any spec, WPT revision or numeric
  conversion change.
- Reiterate exact Static 197/200, separate WPT-authored fuzzy Static
  198/200, Positioning 53/100 and Test262 Parser 523/1983. These are
  narrow pinned suites, not browser completion estimates.
- Add Python-standard-library-only tools/code_intelligence.py: derive
  Cargo crate dependency graph and a Mermaid report; validate feature
  slice paths, Rust source anchors, unique slice IDs and multiple-crate
  coverage from tools/code_slices.json. Generate committed Markdown under
  docs/GENERATED_CODE_GRAPH.md and docs/GENERATED_CODE_SLICES.md.
- Wire --check and unit tests into the Windows CI job, validating
  generated report freshness, source anchors and internal Wiki links.
  Preserve manually maintained CODE_GRAPH.md and CODE_SLICES.md
  for design intent and complex architectural ownership not inferable
  from Cargo manifests.
- Document why GitHub Wiki cannot yet be populated: its separate git
  remote is not initialized/available. Local Markdown pages are ready
  to publish once that repository is created.

## 2026-10-08 - Publish OPBrowser Wiki to its own Git repository

- User enabled the GitHub Wiki feature and initialized the first Home page.
  The newly available OPBrowser.wiki.git remote cloned successfully with
  the initial Home-only commit (501525f).
- Added a version-controlled _Sidebar.md to the local Wiki source, grouping
  project overview/status, architecture, implementation, and testing
  documentation. The published Wiki has 22 ordinary pages plus the sidebar.
- Added tools/publish_wiki.py, a bounded source-to-Wiki synchronizer that
  rewrites relative Markdown page links to GitHub Wiki URLs and repository
  docs links to the main branch, without deleting unrelated Wiki pages.
  The tool requires a checkout of the separate Wiki Git repository and
  supports --write/--check; it never performs Git commits automatically.
- Synced 23 Markdown files into the Wiki checkout and pushed Wiki commit
  40b3655 to master. Verified the remote HEAD and clean Wiki checkout.
- Updated the main-repo Home, workflow documentation, README and project plan
  to reflect that the Wiki is now published, rather than pending.
- Added publisher unit tests for page links, docs links, unchanged external
  links, missing references, and complete source rendering. The main repo
  remains canonical; Wiki updates must be committed/pushed independently.

## 2026-10-08 - First inline JS to real DOM and native paint (M4.1)

- Introduced native host binding to op_js::JsRuntime:
  document.getElementById returns an owned element view, and writing
  element.textContent produces detached, bounded mutation records.
  No ready-made JS engine, borrowed DOM pointer or unsafe bridge.
- op_dom::Document::set_text_content detaches an element's old child
  subtree and inserts an ordinary DOM Text node. op_engine::scripts
  discovers classic inline scripts, skips src/module/non-JS cases,
  shares one runtime between scripts and applies mutations between
  them before author CSS/computed styles, image loading and layout.
- Limits include 16 scripts, 128 KiB/script, 50,000 VM instructions
  per script, 4096 DOM snapshot nodes, 256 mutations/script,
  and 64 KiB per mutation; runtime heap/call depth limits still apply.
  Errors are non-fatal and reported as ScriptReport counts.
- Tests prove DOM mutation affects display-list text for an actual
  data:text/html navigation and persists after retained reflow;
  VM tests cover live text reads, missing ids and oversized text.
  Added standalone examples/js/dom-text.html for native inspection.
- Strict Static WPT unchanged at 197/200 (98.50%), author-fuzzy
  198/200 (99.00%), Positioning 53/100 with zero render errors.
  HTML5test still cannot calculate its score: the site's external
  JavaScript, event lifecycle, and numerous DOM/Web APIs are absent.
- Caveat: all classic inline scripts currently run after the full DOM
  has been parsed rather than parser-blocking; no async scripts, event
  handlers, script.src, DOM creation or security-origin model yet.

## 2026-10-08 - M4.2 external classic JS in native resource pipeline

- Build a dedicated Script resource path in op_net, with explicit
  `ResourceType::Script` filtering and WinHTTP JavaScript Accept headers,
  bounded file reads, encoding/MIME verification and an independent
  ScriptTooLarge error. Reject cross-origin requested sources and
  cross-origin final redirected URLs; HTTPS downgrade remains blocked.
- Preserve DOM order of classic inline/external/inline scripts in one
  shared bounded op_js::JsRuntime; apply DOM text mutations after
  each script and continue on missing/failed external resources.
- Bound requests to 8, external text to 512 KiB total and 128 KiB
  per script, 16 total selected scripts and a 10-second request phase.
  Async/defer/integrity scripts are skipped pending correct scheduling
  and subresource integrity enforcement.
- Add WinHTTP loopback end-to-end test, filesystem source order/reflow,
  non-fatal 404/missing source behavior, same-origin rejection and
  request filter blocking test. Add examples/js/external.html and .js.
- Frozen WPT Static remains 197/200 strict (198/200 metadata-aware);
  WPT Positioning remains 53/100, zero render errors. Code Slicer S8
  and Wiki updated.
- Remaining gaps: no parser-blocking lifecycle, native event loop,
  addEventListener, full Web API set, CSP/CORS/SRI or HTML5test score.
  Redirects may be fetched before cross-origin final-URL rejection.

## 2026-10-08 - M4.3 native click events to retained JavaScript VM

- Keep a per-page JsRuntime alive beyond initial script loading, with
  document IDs, closures and global state. Introduce DOM click handler
  storage for `element.addEventListener("click", fn)` and `onclick`
  property replacement/removal; cap listener registrations.
- `JsRuntime::dispatch_dom_click` calls retained functions under
  instruction/call-depth budgets, exposes basic event type/target and
  `this` binding, and queues bounded DOM text mutations.
- Record id-bearing block hit regions in op_layout, taking relative
  positioning into account. Win32 WM_LBUTTONUP, when not a hyperlink,
  converts the mouse point to document pixel coordinates including
  toolbar and wheel scroll. Worker `Engine::click_at` dispatches
  callbacks, mutates the retained DOM, recomputes styles, and reflows
  without changing URL/history or resetting scroll.
- Added repeated-click and onclick replacement VM regressions, engine
  click target/reflow regression and external-JS click sample
  `examples/js/click.html` / `click.js`.
- Strict Static WPT 197/200 and metadata-aware Static 198/200 remain
  unchanged; Positioning WPT remains 53/100 with no render errors.
- Scope is intentionally a first event slice, not DOM Events
  conformance: no capture/bubble, preventDefault, keyboard activation,
  full element hit-testing, class/style mutation or HTML5test score.

## 2026-10-08 - Fix Windows GitHub Actions Code Slicer validator failure

- Investigated five failed main-branch Actions runs (74f48ec through
  bbb6ce1). All Windows/Rust jobs stopped at Python unit test
  `test_rejects_stale_symbol_and_single_crate_slice`, before Rust checks.
  The parallel compatibility job succeeded; no Rust failure was reported.
- Cause: temporary fixture's source root was patched globally and compared
  without normalizing path identity on a clean Windows runner. The fixture
  path was rejected as outside the declared root. The user saw repeated
  GitHub failure notifications after every push.
- Fix: give `slices_report` an explicit optional source root and resolve
  it canonically. Tests pass that root directly, avoiding global state
  patching and dependency on Windows temporary directory spelling.
  Production default still uses the repository root; generated outputs
  remain unchanged.
- Verify Python suite and `code_intelligence.py --check` locally,
  including invocation from a different working directory. Await fresh
  hosted Windows CI confirmation after push.

## 2026-10-08 - M4.4 bubbling click dispatch and listener removal

- Extended native hit-testing to select the smallest id-bearing block under a click even when only an ancestor has a listener.
- Engine walks the attached DOM parent chain (bounded to 64 elements); the retained original JS VM dispatches click callbacks at target and along ancestors.
- Added event.bubbles, event.eventPhase (2 target, 3 bubbling) and changing currentTarget/this with stable target.
- Implemented removeEventListener("click", callback) by function identity without changing the existing callback deduplication and budgets.
- Added VM regressions for bubbling/removal and an Engine integration regression for child-to-parent dispatch through DOM mutation, layout and paint.
- Added a native interactive example and updated plan, Code Graph/Slicer, README and Wiki.
- Remaining limits: no capture, cancellation, keyboard, listener options, default actions, full hit-testing or complete script scheduling.

## 2026-10-08 - M4.5 capture and cancellation event slice

- Added boolean capture listener registration/removal and three-phase
  native click dispatch: capture, target and bubble.
- Added stopPropagation and preventDefault event methods plus cancelable
  and defaultPrevented state.
- Added VM regressions for exact phase order and cancellation semantics.
- Native default actions are not yet connected to preventDefault; listener
  option objects, once/passive, stopImmediatePropagation and keyboard
  dispatch remain future work.

## 2026-10-08 - M4.6 parser-blocking classic script integration

- Exposed an op_html tree-builder callback after closing script elements,
  so op_engine executes classic inline and filtered same-origin external
  sources before parsing subsequent elements into DOM.
- Kept the page's own JS runtime across parser pauses and refreshed
  reachable DOM snapshots before scripts and at final parsing completion.
  Retained click listeners can now resolve elements inserted after the
  registering script.
- Added parser/engine integration regressions for invisible future nodes,
  flushed script source, shared globals, partial textContent, and retained
  callbacks referencing late elements.
- The tokenizer is still eager; document.write, reentrant parsing, async,
  defer, integrity verification and full HTML loading events are absent.

## 2026-10-08 - M4.7 bounded external defer/async script scheduler

- Added scoped parallel source fetching for classic defer and async scripts
  through the existing filtered/same-origin network loader.
- Deferred scripts run after DOM completion in source order; async scripts
  run in download completion order at parser/end-of-load polling points.
- JS execution and DOM mutations stay on one engine thread; in-flight
  fetches reserve a share of the aggregate external byte budget.
- Added local-file regressions and WinHTTP slow/fast async ordering test.
- Browser event loop, readyState/DOMContentLoaded/load, document.write,
  modules, SRI and interactive async dispatch are still future work.

## 2026-10-08 - M4.8 document lifecycle

- Added document.readyState loading/interactive/complete phases.
- Wired readystatechange, DOMContentLoaded and load dispatch to retained VM.
- Added lifecycle listener APIs and callback mutation synchronization.
- Added engine tests for event ordering, state, listener removal, and
  deferred-script registration. The browser event loop remains future work.

## 2026-10-08 - M4.8 document lifecycle events

- Added host-owned document.readyState updates (loading, interactive,
  complete), lifecycle registration/removal, and onreadystatechange.
- Added window.addEventListener/removeEventListener for load and onload,
  using non-bubbling lifecycle event objects with correct receiver binding.
- Engine dispatch now follows parser completion, deferred scripts,
  DOMContentLoaded, pending async completion, complete and window load.
  Listener DOM mutations apply before initial page presentation.
- Added regressions for state/event order, receiver, listener removal,
  immutable readyState and defer listeners registered before DOMContentLoaded.
- Full event loop, timers, modules, document.write, post-presentation async
  work and script-resource events remain future work.

## 2026-10-08 - M4.9 one-shot page task queue

- Added a bounded JS timeout task scheduler owned by the current
  page VM, with setTimeout, clearTimeout, numeric IDs and extra args.
- Replaced the engine worker's indefinite blocking receive with a
  bounded timer-aware recv_timeout; due callbacks run only on the
  page-owning thread. Updated DOM/style/layout changes are pushed
  as reflow results to Win32 without any user interaction.
- Added tests for post-load ordering, cancellation, timeout arguments,
  exceptions, deadlines, page-reset isolation and click-to-timeout
  repaint. No new web engine dependencies or per-timer threads.
- Documented absent setInterval, Promise microtasks and proper
  async subresource delivery after first paint.

## 2026-10-08 - M4.10 repeating timers and microtask queue

- Implemented repeating setInterval and clearInterval on existing page VM
  timer queue with self-cancellation, clamped minimum interval, shared
  numeric IDs, and error-isolated callbacks.
- Added queueMicrotask with FIFO checkpoints after top-level classic
  script execution, lifecycle/DOM event dispatch and every timer task.
- Added per-page and per-checkpoint microtask budgets so recursive
  enqueuing cannot starve the navigation and input worker indefinitely.
- Added engine and JS VM regressions for order, cancellation, recursive
  queue exhaustion, navigation resets, and delayed DOM mutations.
- Promise jobs, MutationObserver, general subresource completions and
  asynchronous rendering pipelines remain planned rather than supported.

## 2026-10-08 - M4.11 post-presentation text resource tasks

- Added a bounded nonstandard opFetchText(url, callback) to demonstrate
  asynchronous resource completion after first page render without any
  foreign JavaScript engine.
- New same-origin filtered text loader accepts small UTF-8-compatible
  text/JSON/HTML resources with explicit MIME and response byte limits.
- Detached background workers perform IO only; a page-generation-tagged
  channel queues completions to the original page worker, where callbacks,
  microtask checkpoints, DOM updates and native repaint occur.
- The page worker sleeps indefinitely when idle; it polls completion tasks
  at 20ms intervals only while network jobs exist.
- Verified WinHTTP delayed JSON, local-file text, cross-origin errors
  and stale navigation completions. fetch(), Promise, CORS, streaming
  and cancellation remain outside the supported M4.11 scope.

## 2026-10-09 - M4.12 Promise reactions and initial fetch facade

- Bootstrapped an OPBrowser-owned self-hosted Promise implementation over
  the original VM. It implements synchronous executor invocation,
  single-settlement pending/fulfilled/rejected states, promise adoption,
  FIFO reaction scheduling through the existing bounded microtask queue,
  then/catch/finally and resolve/reject.
- Added a tiny page-host fetch/Response facade on top of the already
  filtered same-origin opFetchText loader: GET, text-only Response,
  one-use body consumption, Promise-based success/failure. No new network
  worker model or third-party JS engine was added.
- Added dedicated VM tests and local/native-paint plus blocked-origin
  engine integration tests, and a manual example page.
- Remaining conformance gaps are explicit: synthetic status 200/OK,
  HTTP error status rejection, no headers/CORS/streams/RequestInit beyond
  guarded GET, no Promise combinators, no async/await or full thenable
  semantics. VM budgets and navigation-generation isolation remain.


## 2026-10-09 - M4.13 real fetch HTTP response metadata

- Introduced LoadedTextResponse from op_net, preserving real HTTP status,
  reason, final URL, redirect flag, bounded header fields and decoded text.
  HTTP 4xx/5xx are now data for fetch rather than automatic rejections.
- Page worker delivers detached metadata into op_js::TextResponse and
  constructs native Headers objects with case-insensitive get/has, omitting
  Set-Cookie/Set-Cookie2. The self-hosted Response reads those fields.
- Backward-compatible legacy opFetchText still reports HTTP errors in
  its callback. Existing document/style/script/image status handling
  is unchanged. Filter and generation isolation still apply.
- Verified true WinHTTP redirect/201, HTTP 404/500 and final status/reason,
  sensitive-header omission, plus DOM repaint after a 404 response body.
- Outstanding: text-only GET, strict same-origin subset, no CORS/streams/
  abort/headers mutation, and redirect hops are not checked before fetch.

## 2026-10-09 - M4.14 Request/Headers and safe redirects

- Created bounded native Headers methods and browser-global constructor,
  supporting object, array-of-pairs and copy construction, with token/value
  validation and case-insensitive field names.
- Added self-hosted Request and guarded fetch(Request, init) supporting GET,
  same-origin, credentials:omit and redirect:follow/error. Unsupported
  methods, RequestInit and unsafe fields fail before network dispatch.
- Added page-owned request-header metadata, passed through generation-safe
  network workers into WinHttpAddRequestHeaders. Whitelisted only limited
  safe fields; no Cookie, Authorization or connection-control fields.
- Disabled automatic WinHTTP redirection for text/fetch, then followed up
  to five redirect hops with original-origin checks *before* each next GET.
  redirect:error stops at the first 30x; local-resource headers are rejected.
- New VM/HTTP/engine tests prove case-insensitive Headers behavior, cloned
  RequestInit, disallowed cross-origin redirect never contacts target server,
  allowed redirect preserves headers and a real JS-custom-header GET repaints
  DOM/native pixels. Maintained compatibility for legacy opFetchText.
- Still pending: full Headers prototype/iteration/guard semantics, CORS,
  HTTP cache, credentials/cookies, POST, abort, binary bodies and JSON API.

## 2026-10-09 - M4.15 JSON and Promise combinators

- Independent strict bounded JSON parser, not dynamic JavaScript evaluation.
- JSON.parse/stringify implemented as original VM builtins; own data
  properties, circular-structure rejection, malformed-JSON SyntaxError.
- Response.json parses GET bodies into real VM values via microtask jobs.
- Promise.all/race/allSettled/any added to self-hosted runtime, bounded
  to arrays and array-like values while iterable syntax is unavailable.
- Added parser/VM/native-engine regressions including JSON-to-DOM repaint.
- Incomplete: JSON callback hooks, canonical number formatting, iterators,
  full AggregateError, CORS/streams/cookies/abort.

## 2026-10-09 - M4.16 executable Test262 and primitive standard functions

- Added independent op_js/test262_runtime_probe operating on pinned
  upstream fixture files with fresh VM, minimal assertions, negative
  runtime expectation handling, explicit SKIPs and per-file JSON status.
  Integrated its result into compatibility.ps1 and verified source
  checkout hash against the committed manifest revision.
- Native standard globals Object, Array, Boolean, Number, String,
  isNaN and isFinite plus Number numeric constants and radix string
  conversions. Not yet full constructors/boxing/prototype semantics.
- Reproducible runtime suite baseline rose from 18/91 to 59/91 on
  unchanged fixture paths. Distinguish this narrow runtime score from
  Test262 Parser v1 523/1983.
- Known failures remain visible for eval, Date, Symbol, coercion and
  unimplemented syntax. Next step should expand runtime coverage
  deliberately, not cherry-pick only tests that pass.

## 2026-10-09 - M4.17 boxed primitives, object coercion and syntax

- Implemented constructor-created boxed Boolean/Number/String references,
  Object(primitive) and the respective prototype valueOf/toString calls.
  Hidden primitive values live in a VM-owned map instead of own JS keys.
- Converted object operands via callable valueOf/toString, in order,
  before ordinary arithmetic, comparison and abstract equality. User
  exceptions propagate to try/catch; cyclic prototype and depth
  guards remain in place. Added native instanceof prototype checking.
- Added unary void (evaluates operand, returns undefined) and sloppy
  assignment to undeclared global identifiers. Strict-mode semantics
  remain a follow-up; not claiming strict conformance.
- Fixed pinned Test262 classic runtime v1 score from 59/91 (64.84%)
  to 82/91 (90.11%) with precisely the same 91 paths and confirmed
  upstream revision. The nine outstanding cases require eval/Date/Symbol.
- This is a narrow legacy arithmetic/equality sample, NOT a new score
  for the whole JS engine. Keep parser, layout and modern runtime
  measurement independent.

## 2026-10-09 - M4.18 broader Test262 and JS expression semantics

- Added independent deterministic and version-pinned 289-fixture Test262
  runtime v2 across 25 ES language and built-in families. Selection
  is blind to expected pass/fail and frozen as a separate manifest.
- Implemented native typeof with missing-name handling, nested lazy
  conditional/ternary operator, Array.isArray, Array.of, Number.isNaN,
  Number.isFinite and Object.is with signed-zero/NaN behavior.
- Extended Test262 probe to distinguish v1 and v2 JSON suites and
  robustly parse multi-line Test262 metadata; no silent include omission.
  compatibility.ps1 now outputs two independent runtime reports.
- Measured v2 on the unchanged pinned manifest: 39/179 to 65/179
  attempted passing; 110 SKIP explicit; v1 unchanged at 82/91.
- Added original VM and native rendering integration tests; documented
  gap to modern ECMAScript, iterator/test harness, strict mode and DOM.

## 2026-10-09 - M4.19 Array/String prototype methods

- Added bounded Array.push/pop, String.charAt on original VM values and
  default primitive prototype values. Added correct SyntaxError
  prototype and JSON.parse exception identity.
- New unit and native browser integration tests verify behavior and
  visible DOM textContent repaint.
- Test262 runtime v2 fixed sample improves 65/179 to 78/179 (43.58%)
  with the same 110 skips; v1 remains at 82/91.
- Dynamic DOM node insertion deferred until it can alter real trees.

## 2026-10-09 - M4.20 dynamic DOM through the authoritative tree

- Wired original-JS document.createElement, appendChild, id and
  textContent via ordered host DomOperation replay into real
  op_dom nodes. Synthetic VM handles are bounded and bound to
  physical NodeIds when committed.
- Page snapshots retain JS object identity across lookups and
  script boundaries. Detached nested insertion, document.body
  timing and click handler rebinding now work.
- The engine applies queued operations after inline script execution,
  clicks and timer callbacks and recalculates computed styles/layout
  before native repaint.
- Protected DOM reparent against ancestor cycles. Added integration
  tests for real paint, delayed timer changes, nested detached
  subtree lookup, dynamic click and independent DOM cycle checking.
- JS Test262 runtime v1 remains 82/91 and v2 78/179 (110 skipped).
  No general DOM attributes or removal/insertion protocol yet.

## 2026-10-09 - M4.21 real DOM removal, text and author recascade

- Extended original VM to stage removeChild, insertBefore, attributes
  and createTextNode. Real op_dom checks invalid references and cycles.
- Preserved original node handles across subtree moves; nested IDs
  now disappear and reappear on detach/reattach.
- Made timer/click style changes recascade from the real document
  while retaining previously loaded external CSS and color profiles.
- Nine end-to-end DOM/native text paint checks; pinned Test262
  runtime v1/v2 unchanged at 82/91 and 78/179 attempted.

## 2026-10-09 - M4.22 live DOM nodes and first CSSOM conveniences

- Added original-JS parentNode, firstChild, lastChild, stable live
  childNodes NodeList indexed/item access and updates across timers.
- Added native Document::replace_child and JS replaceChild/remove
  with ownership validation, ordered DOM op replay and stable IDs.
- Added bounded classList, className and live element.style methods,
  mutating real class/style attributes used by the CSS engine.
- Hardened synthetic-to-real node binding to preserve previously
  retained DOM, childNodes, classList and style objects.
- Nine new native-pixel integration tests pass, old M4.21 tests
  retained; Test262 Runtime v1/v2 unchanged.

## 2026-10-09 - M4.23 original pinned WPT DOM smoke

- Added original JS Node sibling/connectivity/tag-name/ownerDocument
  properties, Element.contains, and Text.length.
- Expanded classList.add/remove to atomic variadic token handling.
  Hardened live style declaration parsing for quoted semicolons,
  escaped characters and nested function syntax.
- New native integration tests verify real DOM repaint.
- First upstream WPT DOM source test verified against exact pinned
  WPT revision: Node-childNodes-cache.html passes with a minimal
  synchronous testharness adapter (not official WPT harness).
  Four manifest entries: 1 attempted/pass, 3 explicit unsupported
  skips; no full dynamic DOM WPT conformance claim.
- Full Rust workspace, pinned JS runtime metrics and Win32 smoke
  remain separate from these new DOM capabilities.

## 2026-10-09 - M4.24 live HTMLCollection and seven WPT DOM fixtures

- Added element-only child count, first/last and sibling relationships.
- Added live Element.children with item, numeric and basic named lookup.
- Pinned original WPT DOM smoke expanded from one to seven executed,
  passing fixtures; three remain explicit SKIP. No test assertions
  were altered and the commit hash is checked.
- Two new native DOM page integration tests cover deletion and timers.
- Explicitly distinguish this manually scoped test from WPT conformance.

## 2026-10-09 - M4.25 WPT DOM multi-test harness and tag collections

- Built live Element.hasAttribute(s) and Document/Element
  getElementsByTagName on original VM/authoritative DOM tree.
- Upgraded manually scoped original-source WPT DOM smoke to v3:
  10 passing attempted files (11 synchronous test callbacks),
  3 explicitly skipped files from same pinned WPT revision.
- Hardened shim: failure sticky across test() callbacks; exact per-file
  test count, pinned upstream and manifest validation; original test
  assertions remain unchanged. Added harness negative-case regressions.
- Two native paint tests cover live tag collections and DOM mutations
  through parser scripts and timer callback.
- WPT smoke v3 is not a representative DOM/WPT conformance rate.

## 2026-10-09 - M4.26 JS in operator, scoped selectors, programmatic click

- Implemented bounded original-VM binary in, including native
  live DOM properties and prototype-chain presence checks.
- Added Document/Element.querySelector and querySelectorAll
  for a deliberately limited simple CSS selector grammar.
  Query snapshot NodeList is not live and survives VM-to-native
  DOM identity remapping and timer callbacks.
- Added element.click using existing original capture/target/bubble
  dispatch and a nested click budget of 8. No default navigation.
- Extended pinned original WPT DOM smoke v4 with one upstream
  Element-childElementCount fixture using JS in: 11 files pass,
  3 explicit skips across 14 manually selected files.
- Added five end-to-end native paint regression tests and retained
  all prior workspace and WPT DOM checks.

## 2026-10-09 - M4.27 compound selectors and EventTarget dispatch

- Improved original DOM querySelector/querySelectorAll to match
  compound selector atoms, descendants, direct children and
  comma-separated groups, with finite parsing/traversal budgets.
  Added Element.matches and closest over the same subset.
- Implemented original native-JS Event and element.dispatchEvent
  with typed listener registration/removal, propagation phases,
  cancelation, reentrancy safeguards and timer/virtual-node support.
  Added legacy document.createEvent, initEvent and returnValue.
- Added seven native render integration checks; updated previous
  M4.26 test to accept descendant selectors now supported.
- Pinned original-source WPT DOM/Events smoke v5 adds two
  unmodified upstream EventTarget return-value tests:
  12 original files attempted/pass, 3 SKIP, 14 callbacks.
  Limited shim and selected sample cannot establish broad
  WPT/DOM compatibility; uncaught callback-error semantics
  and other event features remain incomplete.

## 2026-10-09 - M4.28a stopImmediatePropagation

- Added stopImmediatePropagation to original native click, Event() and legacy createEvent() objects.
- Dispatch checks immediate-stop after each callback, skipping other listeners on that target and preventing ancestor traversal.
- Custom Event reuse clears dispatch-specific immediate-stop state.
- Added VM native click and real DOM-to-native-paint integration regressions.
- Frozen original upstream WPT v5 is unchanged; once/passive options and exception isolation remain future work.

## 2026-10-09 - M4.28b Element listener options and errors

- Implemented Element add/removeEventListener capture options dictionaries.
- Added once/passive metadata keyed by node/event/capture/function,
  preserving first-registration options and remapping on native DOM binding.
- Once listeners are removed before invocation, including nested dispatch;
  passive preventDefault and returnValue=false are ignored.
- Centralized native-click/custom-event listener delivery, including
  removed-during-dispatch handling and preserved immediate-stop semantics.
- Non-budget handler exceptions are isolated into a bounded per-page
  diagnostic visible on Engine; execution limits remain fatal.
- Added five VM and two end-to-end page/native paint regressions,
  including timer callbacks after virtual-to-physical node binding.
- Existing pinned original WPT DOM/Events v5 manifest remains frozen;
  no general DOM/Events conformance percentage is inferred.

## 2026-10-10 - M4.29a document/window EventTarget and lifecycle options

- Added listener metadata for document/window keyed by receiver, name,
  capture and callback identity; options dictionaries and boolean capture
  work with registration/removal.
- Host-driven readystatechange, DOMContentLoaded and load callbacks
  now remove once handlers before invocation, respect
  stopImmediatePropagation and isolate handler throws into bounded
  diagnostics without dropping following callbacks.
- Added document/window dispatchEvent(Event) for arbitrary bounded types.
  Document events travel through window capture, document target and
  window bubble, with stopPropagation, cancelation, event cleanup
  and dispatch recursion protections. Window-targeted events use target
  listeners. Existing host load event target semantics were retained.
- Added five VM behavior tests and two native DOM/text-paint integrations;
  old lifecycle tests remain green.
- No new dependencies, no foreign JS/DOM engine, no redefinition of
  frozen WPT DOM/Events v5 or broad compatibility claims.

## 2026-10-10 - M4.29b connected Element events and native click propagation

- Stored authoritative parser Document root in JsRuntime, with the
  document-root identity reset on new page snapshots.
- Built bounded Element event ancestry without interpreting the
  non-Element parser root as an ordinary Element.
- Routed original synthetic/custom Element events and native clicks
  through Window and Document capture, Element target, and optional
  Document/Window bubble, preserving stop semantics and event reuse.
- Updated native click prefilter to recognize listeners on Document or
  Window even when none are attached to the clicked element.
- Added five original VM tests and two engine/native repaint
  regressions for connected/detached nodes, removal, phase ordering,
  nonbubbling events, global-only clicks and programmatic click.
- Frozen external WPT sample and public Test262 scores are unchanged;
  no new conformance claim without a verified upstream checkout.

## 2026-10-10 - M4.30a original AbortController and AbortSignal

- Implemented original VM object kinds and standard-shaped
  AbortController, AbortSignal.abort, and signal.throwIfAborted.
- AbortController.abort(reason) records signal state once, removes
  signal-bound listeners synchronously, dispatches one trusted abort
  event and invokes native AbortSignal onabort callbacks.
- Element/document/window listener registration now validates signal,
  preserves first-registration options, skips already-aborted signals
  and removes linked callbacks even within a synchronous dispatch.
- Aborted/reason and controller.signal cannot be forged through
  the bounded VM's ordinary property assignment.
- Seven VM tests check reasons, identity, native abort events,
  reentrant/current-dispatch cancellation, duplicate and invalid
  options, static signal factory and throwIfAborted.
- Two native page integrations prove direct and delayed timer abort
  still update authoritative DOM and original display list pixels.
- Deliberate limits: default reason is an AbortError string placeholder,
  not DOMException; AbortSignal.timeout/any, fetch/timer abort and
  general upstream WPT conformance remain future milestones.
- No external JS engine, new dependency or changed frozen upstream
  WPT/DOM/Event sample/score.

## 2026-10-10 - M4.30b-d DOMException, AbortSignal composition and fetch abort

- Created native DOMException constructor/instance kind, name/message,
  supported legacy numeric error codes, toString and ordinary property
  assignment protection. AbortError/TimeoutError reasons are now proper
  objects instead of string placeholders.
- Added AbortSignal.timeout via page-owned PendingAbortDeadline queue
  integrated into next_timer_wait and run_due_timers; deadline 0..60000ms.
- Implemented AbortSignal.any on bounded array-like lists with dependent
  signal graph, nested cascades, first pre-aborted source reason and
  listener cleanup before abort events. Generic iterable inputs remain
  future work.
- Extended self-hosted Request/Fetch with signal inheritance and native
  opFetchText validation. Signal-based fetch abort rejects Promise
  with original JS reason, removes queued requests and in-flight
  callback registrations, and drops late network completions.
- Confirmed actual WinHTTP worker already executing can finish in the
  background: no claim of physical network I/O cancellation.
- Added 13 original VM tests and a native delayed-HTTP integration
  proving abort rejection occurs before server completion and that
  late response cannot overwrite rendered text. Existing fetch tests
  and strict Clippy stayed green.
- Preserved same-origin GET-only fetch policy, budget caps, original
  parser/DOM/paint stack, and all frozen WPT/Test262 metrics.

## 2026-10-10 - M4.31 EventTarget identity and property order

- Added monotonically increasing listener registration IDs to owned
  Element, Document, Window and AbortSignal option records. Delivery
  snapshots now verify live registration identity, not merely the
  JS function pointer. Remove/re-add during dispatch skips old slots.
- Kept once/passive/AbortSignal semantics and remapped IDs when
  virtual DOM Elements receive native op_dom NodeIds.
- Added registered onclick property IDs, merged onclick callbacks with
  normal Element listeners according to registration order and skipped
  stale handlers after clear/reassignment.
- Unified document.onreadystatechange, window.onload and
  AbortSignal.onabort property handlers into their target listener
  stream with registration-time order, stable slots when replaced
  directly and new slots when cleared.
- Added eleven original VM tests for identity/ordering/stop control
  and four native text-paint regressions including dynamic DOM,
  timer and lifecycle/abort deliveries.
- No foreign JS engine, crate dependencies or manipulation of frozen
  WPT/Test262 scores; complete EventTarget remains future work.

## 2026-10-10 - M4.32a Event.composedPath and cancelBubble

- Added EventComposedPath builtin, event_paths active-dispatch
  registry and per-event method availability for new Event, legacy
  createEvent and host-created native click/lifecycle/abort objects.
- Built target-first paths for real Element ancestry, Document/Window
  and AbortSignal. Detached Element paths stay local. Event path
  storage is cleared with currentTarget/eventPhase after dispatch,
  so composedPath() returns [] before/after rather than stale paths.
- Added cancelBubble read/write alias using the same original
  stopPropagation state. Setting false cannot undo a prior stop,
  and stopPropagation still allows remaining same-target callbacks.
- Extended returnValue cancellation behavior to original native
  click event objects rather than only constructed Event objects.
- Added five original VM regressions and two real HTML/JS/native-paint
  integrations covering global, signal, native click, legacy event
  reuse and connected html/body ancestor paths.
- Preserved bounded original implementation, no Shadow DOM
  composed retargeting, no third-party engine or new dependency;
  frozen upstream WPT metrics remain unchanged.

## 2026-10-10 - M4.32b trusted native clicks and EventInit.composed

- Routed actual op_engine hit-tested clicks through
  JsRuntime::dispatch_dom_click_path_with_trust(path,true);
  original Element.click() uses the same pipeline with false.
  Native and programmatic clicks now expose distinct isTrusted
  without changing the owned capture/target/bubble algorithm.
- Exposed composed=true for both click paths, parsed the new
  EventInit.composed dictionary value and retained false defaults
  for legacy/scripted Events when absent.
- Marked lifecycle and AbortSignal abort as host-trusted,
  non-composed events. Original JS Event() remains untrusted.
- Ignored ordinary JS assignments to readonly event
  type/target/currentTarget/eventPhase/bubbles/cancelable/composed/
  defaultPrevented/isTrusted fields to prevent simple trust spoofing.
- Added four original VM regressions and two native integrations,
  including Engine.click_at with real HTML layout hit region.
- No third-party engine, new crate, full WebIDL semantics or new
  pinned upstream WPT/Test262 compatibility measurements.

## 2026-10-10 - M4.33a-b original EventTarget and EventListener.handleEvent

- Created owned EventTarget constructor, dedicated original prototype
  and ObjectKind::EventTarget objects, with common inherited methods
  on Window, Document, Element and AbortSignal; plain EventTarget()
  without new is rejected.
- Extended lifecycle dispatch/registration to independent EventTarget
  instances. Existing registration IDs, synchronous ordering, event
  path lifetime, once/passive/AbortSignal and prevention semantics
  are reused rather than duplicated.
- Added support for callback objects with dynamically resolved
  handleEvent and listener object receiver, including dedup/removal
  by identity, once and signal cancellation. Null/undefined callbacks
  are harmless no-ops. Noncallable methods produce a bounded diagnostic
  rather than aborting unrelated listeners.
- Verified ten original VM tests and two native paint integrations
  for standalone emitters and listener objects on actual Elements.
- Preserved existing browser-owned JavaScript/DOM/rendering pipeline,
  no new dependencies or manipulated external WPT/Test262 scores.

## 2026-10-11 - M4.34 verified pinned WPT DOM/Events v7

- Reproduced old v5 original-source baseline 12/12 attempted PASS, 3 SKIP on real pinned SHA 97fe10c5d0e12e4a9d90f77b8db0602c64f3ad2d.
- Added immutable v6 (15/15 PASS, 3 SKIP, 31 callbacks) and v7 (16/16 PASS, 0 FAIL, 3 SKIP, 39 callbacks), keeping older manifests and source assertions intact.
- Added four original Events fixtures: defaultPrevented, returnValue, defaultPrevented-after-dispatch, cancelBubble.
- WPT harness shim now supports sync test context/step_func, assert_unreached, sticky first-failure index and exact file test counts; added two shim tests.
- Original VM supports Function.prototype.call, Event.srcElement and correct initEvent/post-dispatch stop flag resets. Added two VM tests and updated prior incorrect expectations.
- No third-party JS engine or new crates; sample is not official full WPT conformance.

## 2026-10-11 - M4.35 pinned WPT v8, documentElement and pre-dispatch propagation

- Verified real upstream WPT at fixed revision 97fe10c5d0e12e4a9d90f77b8db0602c64f3ad2d. Added frozen v8 with five unchanged source files on redispatch, capture defaults and pre-dispatch stop flags. Result: **24 selected, 21 attempted PASS, 0 FAIL, 3 explicit SKIP**. Prior frozen v1-v7 remain unchanged. This is not a complete WPT run.
- Extended the bounded synchronous WPT shim with strict assert_array_equals (length and element identity). Kept upstream assertions untouched; errors remain sticky.
- op_engine::scripts::sync_dom_tree exposes the parser-owned html root via JsRuntime::set_dom_document_element_node and document.documentElement; Event phase constants now exist on Event.
- Fixed event dispatch: pre-existing stopPropagation/cancelBubble state must suppress all callbacks, including capture/target, and only reset at dispatch completion. Added original VM and full HTML/native-paint tests.
- Added JsRuntime::heap_usage() read-only counters for currently allocated object/environment arena slots and budgets. A regression verifies temporary allocations stay allocated in today's non-collecting VM. This is **diagnostic**, not a garbage collector.

## 2026-10-11 - Project priority correction: visible pages and GC ahead of more EventTarget work

- Acknowledged the recent M4.28-M4.35 series over-invested in EventTarget semantics relative to overflow scrolling, flex-wrap, grid, backgrounds, fonts, forms, and the lack of garbage collection.
- Replaced the 1618-line PROJECT_PLAN.md historical timeline with a 61-line active roadmap: P0-A usable overflow scrolling/paint/hit-testing and P0-B original JS GC, followed by flex-wrap/grid, backgrounds/fonts and editing/forms. New per-milestone logs belong here, not in the plan.
- Existing detailed milestone records remain present in this append-only DEV_LOG and earlier Git commits; no historical commits or test manifests were rewritten.
- Created GC_IMPLEMENTATION.md with object and captured-environment root tracing, generation-safe stable handles, bounded mark/sweep phases and long-session memory-plateau exit criteria.
- Restated independent test limitations: static exact 197/200 is only a handpicked 200-reftest set, positioning remains 53/100, Test262 Runtime v2 has 110 explicit skips, and DOM/Events v8 is 21/21 on a small selected synchronous sample. None is a browser readiness metric.
- Subsequent work must deliver end-to-end visible rendering and memory progress; do not launch another API-naming-only milestone sequence.

## 2026-10-11 - R1.0 rendering-first overflow clipping

- Implemented original computed CSS Overflow property and shorthand cascade with hidden, clip, visible, auto, scroll, global keywords and !important. R1.0 clips **only hidden/clip**; scroll/auto are parsed without clipping until interactive scrolling exists.
- Original op_layout tracks clipping padding-box boundaries per normal-flow block and descendant primitive index spans; intersects nested overflow clips across decorations/text/images and clamps native click hit rectangles. This preserves source-specific clipping even when z-index/paint groups reorder display commands.
- Original op_paint wraps clipped primitives in PaintCommand::Clipped. The Win32 painter applies scoped SaveDC/IntersectClipRect/RestoreDC per primitive, clips links, and intersects layer bounds. Parent background/border stays outside its own descendant clip.
- Added two real Win32 bitmap tests (hidden vs visible, nested intersections), native Engine.click_at regression on clipped hit regions, and CSS cascade/global-keywords test.
- Re-ran immutable pinned WPT Static v1 exactly 197/200 and Positioning v1 exactly 53/100, no render errors/regressions; historical failures remain counted. No claim of overall visual compatibility.
- STILL MISSING: wheel and per-element scroll offsets, DOM scrollTop, scrollbars, overflow-x/y axis-specific behavior, comprehensive positioned/inline fragment clipping, and actual GC. R1.1 and G1 remain high priority.

## 2026-10-11 - R1.1 vertical scrolling: page-owned offsets, JS scrollTop and Win32 wheel

- Extended R1.0 clipping to overflow:auto/scroll via real vertical scroll offsets, still restricted to normal-flow block descendants. Layout computes natural-content vs definite-height scroll range and translates descendant ink, native hit regions, nested overflow clips and child scroll bounds without altering flow height.
- Added JsRuntime.dom_scroll_tops with scrollTop getter/setter (bounded node count), alias remapping for JS-created DOM Elements and scroll-only timer reflow signaling. PreparedDocument independently owns scroll offsets on no-script pages, avoiding an unnecessary VM just to scroll static HTML.
- Added Engine::scroll_at routing to the smallest eligible container under the cursor, skipping exhausted/hidden wheel regions; nested wheel input chains to a parent, then the original document scrolling when no child can move.
- Native Win32 WM_MOUSEWHEEL now forwards viewport coordinates as NavigationEvent::Scroll via the established worker and returns fallback_scroll to the existing page scroll path. Click hit-test coordinates remain consistent with translated descendant ink.
- Verified real GDI pixels change from red to blue with scripted scrollTop; native click retargets newly exposed blue content; timer-only scrollTop repaints; nested wheel chains correctly on HTML without any JS runtime. All strict Rust formatting/Clippy and original workspace tests pass.
- Reran frozen 200-case WPT Static v1: 197/200 PASS, 3 historical FAIL; unchanged 100-case Positioning v1 improved **53/100 to 54/100** with no manifest change and no render errors. Pinned manually selected DOM/Events v8 retains 21/21 attempted PASS and 3 SKIP.
- LIMITS: vertical only; no visible scrollbars, overflow-x/y, fully clamped scrollTop JS property reporting, complete positioned/inline clipping or representative original WPT overflow selection. Original JS garbage collector still not implemented and remains P0.


## 2026-10-11 - G1.0 original VM heap reachability tracing, no collection

- Implemented non-destructive mark-only traversal of original JsRuntime object and lexical-environment arenas. The iterative worklist follows prototypes, own JS properties, live closures and captured parent environments, and handles cyclic references without recursion.
- Conservatively treat retained DOM wrapper caches, event listeners and options, lifecycle targets, AbortSignal graphs, timer callback arguments, queued microtasks, pending text-response callbacks and host side maps as roots. This may overestimate liveness and cannot yet serve as a sweep set.
- Exposed JsHeapReachability slot counters through Engine::active_script_heap_reachability on script-enabled documents. Pure HTML without a VM has no JS heap report; no allocation is freed and previous budget limits remain unchanged.
- Added four VM regressions for captured closures, orphan cycles, DOM/timer roots, queued microtasks/pending text callbacks, dangling host callback handles and active-dispatch rejection, plus an engine integration regression for actual page VMs.
- BLOCKERS: interpreter activation values are not registered as collector roots; conservative side maps are not swept; ObjectId/EnvironmentId are raw arena indices. Generation-safe sweep, automatic collections, long-session process-memory plateau and representative web compatibility remain entirely unimplemented.


## 2026-10-11 - R1.2a post-layout scrollTop range reconciliation

- Added bounded per-node layout scroll limits in the original JsRuntime; distinguish pre-layout pending requests from post-layout known maxima.
- After each original layout/reflow, PreparedDocument reconciles JS and no-script vertical scroll offsets, including changed inline CSS height and resized layout.
- Oversized scrollTop requests now read back as effective clamped positions after the first layout; later writes obey known maxima. Before this, paint moved by the clamped offset but JS returned the raw request.
- Added VM test for initial requests, changing/removing limits and a page-engine HTML/JS/DOM-style-mutation integration regression.
- LIMITATIONS: immediate JS readback in initial parser scripts before layout is still request-based; only normal-flow vertical scrolling, no visible scrollbars, horizontal overflow-x/y, full CSSOM View or new independent WPT results.


## 2026-10-11 - R1.2b visible original vertical scrollbars

- Added proportional vertical track/thumb geometry to op_layout ScrollContainer using the actual layout scroll_top/max_scroll_top. overflow:auto paints tracks only for overflow, overflow:scroll always retains the track, overflow:hidden paints none.
- Added PaintCommand::Scrollbar overlay above normal content; original Win32 GDI painter draws distinct track/thumb pixels. The native link hit test gives the scrollbar track precedence over links underneath it.
- Engine::click_at now routes scrollbar track clicks through the same layout geometry before DOM click dispatch, updating either the JS-owned scrollTop or scriptless page-owned offset before repaint.
- Added engine and native offscreen BGRA regressions for scroll modes, proportional geometry, track clicks and suppression of underlying DOM handlers; introduced examples/css/overflow-scrollbars.html for offline visual verification.
- LIMITATIONS: vertical overlay-only scrollbars, no dragging, reserved layout gutters, horizontal overflow-x/y or full positioned/ancestor clipping; original GC is still missing. No frozen external WPT/Test262 fixture modified.
- Reran the unchanged pinned WPT Static v1: 197/200 PASS, 3 historic FAIL, 0 render errors; WPT Positioning v1: 54/100 PASS, 46 FAIL, 0 render errors. Neither constitutes general CSS/Overflow support.


## 2026-10-11 - R1.2c captured native scrollbar thumb dragging

- Added bounded layout mapping from a thumb's initial pointer grab-offset to clamped scrollTop, with i64 intermediates, no cumulative per-frame rounding, and pointer positions permitted outside track bounds.
- op_engine now tracks a transient node-specific drag state, retains it for nested scroll containers without DOM click dispatch, works for both JavaScript-owned and scriptless page offsets, and invalidates it on navigation.
- Native Win32 message-loop recognizes a mouse-down on painted thumb, uses SetCapture/GetCapture/ReleaseCapture, terminates on normal release and capture loss, then resumes regular page mouse clicks. Worker side coalesces redundant mouse movement while retaining capture start/end order.
- Regression tests cover nested inner thumb selection and out-of-bounds clamps, no-JS pointer offset preservation, post-release behavior, native OS capture/loss, and worker event queue. Updated the offline overflow-scrollbars fixture to include drag usage.
- LIMITS: horizontal overflow-x/y, reserved scrollbar gutters, and exact ancestor/positioned clipping remain outstanding; no JS GC or general real-world browsing conformance is claimed. An unrelated 4 ms setInterval timing test failed once in a full concurrent run, passed in isolation and passed on full-suite rerun. No frozen WPT/Test262 fixture altered.


## 2026-10-11 - R2a multi-line flex-wrap and length-based gap

- Added a non-inherited computed CSS flex-wrap enum (nowrap/wrap) and bounded non-negative length-based gap shorthand (one or two values: row gap then column gap). Percentage gap, flex-flow shorthand, wrap-reverse and independent longhands remain unsupported.
- The original row flex formatter now creates multiple lines when intrinsic-sized children overflow, separates columns/rows using computed gap, and advances following blocks by the combined row heights. Existing nowrap remains single-line.
- Added layout regressions for narrow/wide containers, nowrap behavior, horizontal/vertical gaps and following block position. Added a native Win32 GDI bitmap regression showing three colored flex cards on correctly separated rows and a reusable manual fixture examples/css/flex-wrap-cards.html.
- This is only a bounded first visual slice, NOT CSS Flexbox conformance: grow/shrink, direction, justify-content, align-items, ordering, intrinsic min-content, Grid and real-site comparison remain open. Full JS GC is also missing.
- Independent unmodified WPT Static v1 decreased from 197/200 to 194/200 (zero render errors): three modern flex margin-trim tests were accidental passes while gap was ignored in their references. WPT Positioning stays 54/100. Do not exclude the three failures; implement logical margins/margin-trim in a later CSS slice.

## 2026-10-11 - R2b positive flex-grow and main-axis justify-content

- Added noninherited computed CSS parsing for bounded flex-grow and six justify-content positions, including global keyword resolution. Unrecognized negative factors are rejected.
- Reworked the row formatter to retain each original element's node, style and hyperlink while forming flex lines; growth distributes positive spare width by weight, then recomputes the entire element paint/text at the new width. Justification distributes the residual space per line without changing default start placement.
- Added original native GDI bitmap tests that verify two grown backgrounds reach exactly 116px and 172px, their painted RGB pixels, and all supported center/end/between/around/evenly positions. CSS computed tests confirm noninheritance, inherit/reset and invalid inputs.
- Added examples/css/flex-distribution.html, updated Code Graph, Code Slices and Wiki. Known limitations: positive growth only; no flex-shrink/basis/shorthand, cross-axis alignment, direction, order, full min/max constraints or CSS Grid. No JS GC has been implemented.
- Unchanged pinned WPT Static v1 stays 194/200 with six known failures; Positioning v1 stays 54/100 with 46 known failures and zero render errors. No test manifest was altered.

## 2026-10-11 - R2c original flex shrink, basis, and shorthand

- Extended computed CSS with initial flex-shrink:1 and flex-basis:auto; length and percentage bases override width during initial flex item measurement. Parsed bounded nonnegative shrink factors, shorthand flex:none/auto/1/2 1 80px, and global inherit/reset keywords. Shorthand and longhand declarations compete by actual cascade source priority.
- Added per-line negative free-space distribution weighted by shrink times initial outer width. Iterative freezing respects explicit min-width and reassigns remaining deficit. The previously developed final-width element reflow is reused for both shrink and grow, preserving text and paint geometry rather than stretching screenshots.
- New CSS cascade tests cover shorthand priority/keywords and invalid declarations. GDI pixel tests cover 1:3 shrink widths, min-width freezing, percentage basis, flex:1 equal halves, zero-shrink overflow and correct rendered RGB. Added the independent offline demo examples/css/flex-sizing.html.
- LIMITATIONS: horizontal row direction only, approximate scaled outer-width weighting, no full automatic min-content minimums, flex-basis:content, align-items, column direction/order or CSS Grid. JS GC is still mark-only. No general site readiness claim.
- Unmodified frozen WPT Static v1 remains 194/200 and Positioning v1 remains 54/100, zero render errors. No selection/manifests changed.
## 2026-10-13 - R1.2d partial: ancestor-clipped nested vertical scrollbar overlays

- OverflowScope tracks descendant scrollbar ranges. Layout intersects nested scrollbar visibility with ancestor overflow padding-box clips while preserving actual geometry and scroll ranges.
- op_paint wraps overlays in PaintCommand::Clipped; native GDI clips pixels. Win32 track/thumb hit tests walk clips; the engine rejects hidden pointer and wheel targets.
- Added nested engine and Win32 GDI bitmap/input regressions plus examples/css/nested-scrollbars.html.
- LIMITS: horizontal scrolling or overflow-x/y, complex positioned-overflow behavior and broad upstream WPT/real-site coverage remain open. Frozen selections unchanged.

## 2026-10-13 - R1.2e partial: horizontal overflow CSS to native pixels and input

- Computed CSS now resolves one-value overflow-x/overflow-y longhands against shorthand with matching cascade priority, including !important and inherit/reset. Existing shorthand behavior remains.
- Layout retains independent horizontal offsets for block scrollports, computes bounded child extent from emitted box/text/image/hit geometry and translates descendant pixels/hit bounds/nested clips without shifting the parent's own decoration.
- Added original GDI horizontal overlay scrollbar track/thumb painting; native hit testing gives its track precedence over DOM links. Windows WM_MOUSEHWHEEL and Shift+wheel reach the worker's Engine::scroll_horizontal_at, with nested range clipping and track clicks.
- Added CSS, engine image-coordinate/track and real native GDI pixel tests, plus examples/css/horizontal-scroll.html. Frozen WPT Static remains 194/200 and Positioning 54/100, zero render errors; no frozen manifest edits.
- LIMITS: no horizontal thumb dragging, JavaScript scrollLeft/scrollWidth, full CSS two-value overflow shorthand, axis computed-value interaction, RTL rules, general positioned overflow, reserved gutters or independent WPT Overflow baseline. This is not production-site readiness.

## 2026-10-13 - GC FIRST: G1.1 partial native execution barrier and host roots

- Priority override: finish original JavaScript GC before continuing unrelated renderer or Web API features.
- op_js::JsRuntime now counts nested run_code and call_value evaluation via RAII Arc<AtomicUsize>, retaining Send for the browser worker. Tracing refuses any active native execution, programmatic click or DOM event dispatch.
- Added trace_heap_reachability_with_roots to mark caller-held temporary JavaScript values, including escaped closures and their captured environments at an idle checkpoint.
- Three G1.1 tests cover nested/failed execution unwinding, escaped closure roots, dangling handles and programmatic-click refusal.
- LIMITATIONS: current mark-only pass frees no objects or environments. G2 requires generation-safe recycling, side-map/root audit and real host root ownership; G3 must prove bounded memory plateau.

## 2026-10-13 - G2a partial: explicit generational mark/sweep with arena recycling

- Introduced generation-checked ObjectId and EnvironmentId, live/dead slot state and object/environment free lists in the original JS VM. Reuse increments generations and validates stale handles before property or lexical access.
- Added idle-only collect_garbage_with_roots: validate VM and caller-provided roots, mark object/property/prototype/closure and environment graphs, then release unreachable maps/closure captures and lexical bindings including isolated cycles. Invalid roots or active execution abort before any sweep.
- Added JsGcReport with reclaimed/live/reserved counts. Existing heap_usage remains a reserved-slot high-water counter; no automatic pressure collection or scheduling is enabled.
- Five new G2a tests pass: orphan cycle collection, recycled object identity, recycled environment identity, external closure/lexical root retention, failed-trace atomicity, and 80 repeated manual GC cycles with bounded reserved arena sizes.
- LIMITATIONS: caller must supply externally retained JS handles; conservative DOM/host side maps still pin their keys, async/abort/fetch/DOM lifetime audit incomplete. G3 requires automatic safe collection, 30-minute process working-set plateau and pause statistics. All other feature work remains deferred.

## 2026-10-13 - G2b partial: pressure-aware browser idle checkpoints and weak owner maps

- Removed strong GC root treatment of dom_tag_collections, dom_query_lists, header_values and boxed_values side-map keys. A live boxed JS object still traces its boxed JsValue; successful sweeps purge metadata keyed by dead owners before any generational slot reuse.
- Added JsRuntime::collect_if_needed_at_idle and automatic_gc_runs telemetry. The browser-owned trigger starts at 512 live object+environment slots, resizes to twice the survivor set after a pass, and refuses in-flight native evaluation. No heap collection runs inside recursive allocations.
- Integrated idle checkpoints after parser script/DOM operation commits, trusted native click handling, and page worker timer/network callback batches. Generic VM execute/eval_script deliberately remains opt-out because a Rust caller may retain the returned JsValue.
- Four new JS runtime regressions prove orphan side-map reclamation, boxed child retention, idle pressure GC, no in-flight sweep, and preserved timer/event listener closure captures. A real engine parser regression checks two sequential scripts automatically recycle slots while retaining global state.
- LIMITS: opaque host/AbortSignal/fetch root lifetime audits and failed-collection diagnostics remain; heap arena plateau in short tests does not prove 30-minute process RSS plateau or bounded pauses. Renderer work stays on hold.

## 2026-10-13 - G2c partial: GC pause/failure telemetry and pending fetch roots

- JsRuntime now exposes automatic_gc_failures and last_automatic_gc_report; failed checkpoint traces count errors without overwriting the last successful report or sweeping live objects.
- Automatic checkpoint sweeps now time stop-the-world collection with Instant and expose last_automatic_gc_pause / max_automatic_gc_pause.
- VM regressions verify successful collection metrics, blocked in-flight collection failure accounting, and pending network callbacks retaining captured environments until cancellation/removal.
- LIMITS: this is per-VM instrumentation; no 30-minute browser process memory plateau, GC pause distribution or exhaustive asynchronous host-root audit has yet been completed.

## 2026-10-13 - G3 partial: weak AbortSignal.any follower links and real-process GC probe

- Converted AbortSignal.any host follower graphs from unconditional roots to reverse-only composite-to-source tracing. Unreachable composites no longer pin sources or vice versa. Successful sweeps prune orphan follower metadata before generation-safe slot recycling.
- Aborting a composite now removes obsolete follower edges from other sources; propagation continues to nested composites. G3 tests cover orphan reclamation, reverse source retention and nested abort reason propagation after GC.
- Exported compact JsGcTelemetry through original JsRuntime and Engine.active_script_gc_telemetry. Added repeatable `op_engine --bin gc_stress_probe` browser timer workload with Windows/Linux process working-set sampling and per-second GC CSV rows.
- Initial Windows debug 12-second probe: 7,288 worker ticks, 817 collections, 0 failed, reserved 414 objects / 247 environments, worst pause 1,164 microseconds and ~10.6–10.9 MB working set. See docs/GC_STRESS_RESULTS.md; insufficient evidence for 30-minute plateau or real-site workloads.
- Still P0 GC exclusively; next: complete host ownership audit and 30-minute resource/pause distribution measurements, including DOM and fetch/AbortSignal races.

## 2026-10-13 - G3 partial: EventTarget-owned listener reachability

- Reworked lifecycle listener/options marking: reachable EventTarget receiver -> callbacks, captured environments and options signals, rather than unconditional host listener-map roots. Global window/document retain handlers normally.
- Validated sweep now prunes dead receiver listener arrays, callback options and onabort property registration metadata before generation-safe slot reuse. Orphan AbortSignal -> callback -> captured signal cycles are collectible.
- Three VM regressions demonstrate orphan signal/callback reclamation, surviving live once-handler execution after a sweep, and window option-signal retention until abort. Other DOM/fetch root audits and 30-minute working-set proof remain open.

## 2026-10-13 - G3 partial: reclaim orphan AbortSignal.timeout deadlines

- Made abort_deadlines a conditional root rather than an unconditional one: registered abort/onabort observers keep their signal until timeout delivery; pending text-request signals and reachable AbortSignal.any composites retain their sources via preexisting edges.
- A validated GC pass removes deadlines whose signals are unreachable before recycled object slots can alias stale handles, allowing the 64-entry timeout quota to be reused during long sessions.
- Five new VM regressions cover 64 orphan timeouts and budget recovery, both abort observer types, listener removal, pending network host root, and nested composite propagation after a sweep. No full-process 30-minute plateau has been measured; DOM root audit and fetch races remain open.
- Post-change five-second original native worker probe: 3,269 ticks, 356 successful GC passes, zero failures, 414 object/247 environment reserved slots, max pause 385 microseconds. Logged in GC_STRESS_RESULTS.md. This is a smoke probe, not a long-session plateau.

## 2026-10-13 - G3 partial: detached DOM roots and metadata reclamation

- Connected DOM node wrappers remain roots. Detached wrappers, listener callbacks, option AbortSignals and associated classList/style/childNodes/children views are traced only from reachable node/view/host edges.
- Validated sweeps drop orphan node wrappers, listener tables, native tags/attributes/text/tree links, scroll data and virtual aliases before generation-safe slot reuse. DOM operation queues must be committed before collection.
- Five new regressions cover orphan listener cycles, retained subtree/view identity, connected handlers, caller-owned host roots and 40 repeated create/remove cycles with bounded metadata and arenas.
- Still pending: complete native host ownership, fetch/Promise races, synthetic node-id budgeting and 30-minute process memory proof.
- Native worker timer sanity probe (12 seconds): 7,709 ticks, 846 successful GC passes, zero failures, 414 object/247 environment reserved slots, worst pause 493 microseconds. The independent 5-second probe briefly reached 475/329 slots. These timings are not a long-session browsing proof; details in GC_STRESS_RESULTS.md.

## 2026-10-14 - G3 partial: native unwrapped descendants and fetch GC races

- Reproduced native child metadata leakage after detaching a parent whose children never had JS wrappers. Successful sweep now traverses native parent/child relations and frees orphan text, tags and attribute records; connected and retained nodes remain protected.
- Static query results trace up from an unwrapped native child to a materialized ancestor wrapper so retained NodeLists preserve native parentNode data. Three focused DOM regressions passed after fixes.
- Two new fetch GC regressions verify rooted callbacks/signals survive while native I/O is pending, are collected after response/abort, and late completions cannot settle an aborted promise. Existing fetch code passed unchanged.
- Remaining: broader browser host roots, Promise/fetch race matrix, 30-minute RSS/pause distribution and native allocation-pressure limits.
- Avoided per-sweep construction of the full native parent/child map when no disconnected JS wrappers are collectible. Rust workspace tests and strict Clippy remain green.
- Pre-optimization native 12-second worker probe: 7,402 ticks, 825 successful GC passes, zero failures, 414/247 reserved slots, max pause 1,551 microseconds. Logged exact limits in GC_STRESS_RESULTS.md.

## 2026-10-14 - G3 partial: reserve-aware idle GC allocation pressure

- Previously, collect_if_needed_at_idle only compared live object/environment counts with an adaptive trigger, which could sit above a smaller configured hard arena budget. Idle tasks could then exhaust object or environment slots despite containing collectible garbage.
- Added 1/8 budget headroom checks against reserved arenas and the remaining recycled free slots. A near-budget idle checkpoint can reclaim unreachable data before the next allocation burst; tracing remains prohibited during active interpreter frames.
- Three VM regressions verify reclaiming exhausted object and environment arenas plus early collection across consecutive object allocation bursts with generational slot reuse. Single oversized scripts can still hit their hard cap until an idle checkpoint; sustained process-memory proof remains open.












## 2026-10-14 - G3 partial: real DOM churn fixes and all-collection pause distribution

- A real page timer creating/removing element/text subtrees reproduced two host integration defects: bind_dom_node unconditionally marked detached nodes connected, retaining wrapper/listener cycles, and the 256 synthetic-node budget counted all creations since page load. The initial DOM probe failed in two seconds.
- Binding now preserves actual connectivity only under the canonical physical ID, and canonicalizes parent/child edge values for detached trees. A bound connected node can later detach without a virtual alias remaining a false root. Retained detached children can still be removed/reinserted after native binding and GC.
- Shared allocate_virtual_dom_node bounds 256 outstanding unbound wrappers and pending operations rather than lifetime creations. IDs remain monotonic, never reused and separated from physical IDs. Native Document's 20,000-slot creation limit remains unchanged.
- Added three VM ownership/quota regressions, a histogram boundary/overflow test, and a browser-owner timer/DOM workload regression. Existing automatic-GC tests now check that successful passes contribute exactly one pause, and failed/no-op checkpoints contribute none.
- JsGcPauseHistogram stores 64 counters (512 bytes plus count), records every successful automatic collection and reports nearest-rank percentile bucket upper bounds. Probe CSV now includes p50/p95/p99 bounds, sample counts and authoritative native DOM arena slots; timer and DOM profiles assert persistent object/subtree/listener identity.
- Two concurrent release Linux 60-second probes completed without GC/JS failures: timer 4,169 collections; DOM 2,678. DOM native slots grew from 11 to 10,729 and post-warmup RSS slope was 33,310.66 bytes/s despite bounded JS arenas. Timer RSS was flat after warmup, but max wall-clock pause was 131,519 us under concurrent checks. Raw CSV/logs, binary hash and method are committed under docs/gc and summarized in GC_STRESS_RESULTS.md. These measurements do not establish bounded pauses or a 30-minute Windows plateau.
- Validation: Rustfmt and strict Windows-target workspace/all-target Clippy pass; 761 executable Linux Rust tests pass after explicitly excluding op_browser and five Windows-dependent cases (WinHTTP transport, Windows font geometry or path semantics). All five failures were reproduced on pristine 7f20c5e. Code intelligence and its nine Python tests pass. Win32 startup/pixel and upstream compatibility suites cannot execute on this Linux host; no frozen manifest was modified.
- Next blocker: safe reclamation of authoritative native Document storage with stable detached handles and coordinated host/style/image caches. Broader host/fetch roots, real-navigation/network stress, pause outliers and the 30-minute Windows gate remain open; renderer remains deferred.

## 2026-10-14 - G3 partial: native Document reclamation and host/cache ownership

- Native Document now stores optional slots with checked NodeId generations and a free list. Opaque index() handles validate for every read/mutation; freed slots release text/attributes/tree vectors, reuse increments generations, and exhausted generations retire. len() counts live nodes, reserved_slots records capacity, and headroom includes freed slots.
- Native mark/sweep validates all retained handles before mutation, preserving document-connected nodes and whole native tree components for live JS wrappers/views/static queries/pending callbacks. JS tracing bridges wrapped ancestors/descendants across unwrapped intermediates. Dead VM snapshot and weak image/stylesheet/scroll cache entries are pruned after native reclamation.
- Native sweeps wait until the parser releases open-element/deferred-script handles, then run after a forced validated JS checkpoint. Timer/network/click task boundaries collect after ordered DOM writes; native allocation pressure can trigger collection even below the VM threshold. textContent replacement synchronizes old child detachment before GC and checks native allocation headroom.
- Added four arena tests and six VM/engine ownership tests: stale identities, atomic invalid-root rejection, retirement/reuse, query/tree identity and cache ownership, parser barrier, pending timer lifetime, native-only pressure, repeated unwrapped text churn and wrapper edges across unwrapped native nodes. Updated idle diagnostics to compare reachability with live counters after the post-parser sweep; probe tests require collections beyond startup.
- Final 180-second release Linux DOM probe completed with zero JavaScript/JS-GC/native-GC failures and a bounded 17-slot native arena after reclaiming more than 33,000 nodes. Source/binary hashes, raw CSV/log and exact RSS/pause counters are committed in docs/gc and GC_STRESS_RESULTS.md. This crosses the former 20,000 lifetime-node limit but does not establish the 30-minute Windows/full-browsing gate. Native timing excludes subsequent metadata/page-cache pruning.
- Validation: 771 portable Rust tests pass with five previously reproduced Windows-dependent cases explicitly excluded; strict Windows-target workspace/all-target Clippy, Rustfmt, code intelligence and its nine Python tests pass. Win32/compatibility checks run in the existing Windows CI. No frozen compatibility manifest changed.
- Remaining: wider host/fetch/Promise/navigation ownership matrices, larger live heap/single-task pressure, total host checkpoint pauses and sustained Windows process-memory proof. Renderer remains deferred.

## 2026-10-14 - G3 Windows validation after parallel native DOM GC changes

- The remote main advanced with host-boundary fixes and generational native DOM reclamation while a local overlapping fix was being prepared. Preserved local commit `23affd6` on branch `gc-dom-local-23affd6`; based Windows validation on the newer upstream `6e00f76`, avoiding conflict-prone duplicate GC logic.
- Windows 11 / Rust 1.99.0: full Rust workspace tests, strict all-target Clippy, Rustfmt, Win32 smoke and code-intelligence checks pass.
- A saved 15-second debug DOM worker run completed 9,941 ticks, 702 JS/native GC passes, zero GC/callback failures and 2,804 native nodes reclaimed. Final native arena 15 slots / 13 live, JS arenas 397 objects / 167 environments; histogram p50/p95/p99 upper bounds 263/525/525 us, maximum JS/native pauses 977/143 us. Raw CSV/log, commit and binary/source SHA-256 are in docs/gc; the 30-minute Windows/real-site gate is still outstanding.

## 2026-10-14 - G3: complete 30-minute Windows Release DOM stress validation

- Compiled the optimized gc_stress_probe with Rust 1.99.0 on Windows 11 and ran exactly `--seconds 1800 --workload dom` against source `c281d39`. The full CSV contains 1,800 records (seconds 0..1799), plus a final stderr summary and SHA-256 manifest.
- Completed 1,161,484 timer worker cycles, 80,939 JS/native sweeps with zero failed collections or JS callbacks, and reclaimed 323,854 native DOM nodes. Native reserved arena bounded to 21 slots; JS arenas reached 730 object and 416 environment slots.
- Histogram counts match all successful automatic JS collections; p50/p95/p99 bucket upper bounds were 132/132/525 us. Worst observed JS wall pause was 273,375 us and native pause 1,001 us, warranting profiler investigation.
- Windows process Working Set ranged 3,981,312..10,457,088 bytes overall; samples after 60 seconds show negative OLS slope (-4,072.14 bytes/s) primarily reflecting OS working-set trimming, not collector-only memory reclamation. The first-ten-minute post-warmup slope was +218.83 bytes/s and native slots remained in the low tens. No persistent RSS rise was observed.
- This closes the 30-minute synthetic DOM/JS/native-GC stability gate only. Fetch/Promise, real navigation/multi-tab, private bytes and total host checkpoint pause distributions remain open.

## 2026-10-15 - G3 GC phase attribution and composite-fetch root regression

- The previous 30-minute Windows DOM probe showed a 273,375-us JS GC wall-clock outlier but retained no phase attribution. Added `JsGcPhaseTimings` for mark, metadata cleanup and arena sweep; `JsGcTelemetry` keeps a breakdown of the slowest successful automatic pass and counts passes >=16/50 ms. The probe exports five new fields while retaining the 64-bucket histogram. Phase durations are wall-clock and may include OS preemption; total host checkpoint time remains unmeasured.
- Added a VM regression verifying a pending fetch rooted by a composite AbortSignal over 16 GC passes after JavaScript drops the composite reference; abort rejects the Promise, releases the root and ignores a stale response. Extended an idle GC regression to validate phase sum and pause thresholds.
- Windows 11 Rust 1.99.0 Release 120-second DOM probe: 82,593 ticks, 5,588 successful JS/native collections, zero GC/JS callback errors, 22,350 native nodes reclaimed, 17 native reserved slots, p50/p95/p99 JS bucket upper bounds 132/132/263 us. Worst JS pause 4,671 us (mark 4,353, metadata 22, sweep 293); zero pauses >=16/50 ms. Working set ranged 8,278,016..9,023,488 bytes. The historical 273-ms outlier did not recur.
- Rustfmt, strict all-target Clippy, full workspace Rust tests, Win32 smoke and code-intelligence checks pass. Raw 120-row CSV and log plus run/rebuild binary and source hashes are in docs/gc. Outstanding: longer phase-aware profiling, thread/CPU attribution, total host checkpoint pause, real navigation/fetch/multi-tab GC and committed/private process memory.

## 2026-10-15 - Browser host checkpoint wall-time accounting and navigation isolation

- `scripts::collect_at_idle` now returns wall-time phases for successful JS/native checkpoints, including VM metadata pruning. `PreparedDocument::finish_gc_checkpoint` includes image/stylesheet/scroll weak-resource pruning and records complete host elapsed time, last/max, worst-pass phase breakdown and >=16/50ms counters. `Engine::active_host_gc_checkpoint_telemetry` exposes per-page metrics to the expanded probe; parser-only collections are excluded from this host measurement, but are still part of VM/native diagnostics.
- Fixed the test boundary for navigation-generation reuse: an obsolete response with the same request ID as a new page's `fetch` is ignored, while a correct-generation completion resolves the pending Promise. Host checkpoint telemetry resets on loading a new page. Added two engine regressions. Existing fetch/AbortSignal VM tests remain unchanged.
- Windows 11 Release DOM run (120 seconds, 120 CSV samples): 81,549 ticks, 5,596 JS/native passes (including parser), 5,595 post-parser complete host checkpoints, zero GC or callback errors, 22,380 native nodes reclaimed; native arena 15 reserved/13 live. Maximum full host checkpoint 368 us (worst pass JS 360 us, native 4 us, metadata 2 us, resource pruning below 1 us). No host passes >=16/50ms. Working Set range 8,282,112..8,970,240 bytes; not evidence for private commit or real-site memory stability.
- Rustfmt, strict all-target Clippy, full Rust workspace tests, code-intelligence checks and Windows smoke pass. Raw CSV, stderr summary, SHA-256 reproducibility manifest committed. Old 273ms VM wall-pause outlier was not reproduced; OS-preemption/CPU attribution and real navigation/fetch/multi-tab remain outstanding.

## 2026-10-15 - G3 private committed memory probe and real localhost HTTP navigation

- Extended the browser-owned release `gc_stress_probe` to obtain both WorkingSetSize and PrivateUsage via Windows `K32GetProcessMemoryInfo` and `PROCESS_MEMORY_COUNTERS_EX`. The trailing `private_commit_bytes` CSV and final-summary fields remain explicitly unavailable (zero, not a measurement) outside Windows. Private committed memory includes allocations Windows might trim from resident pages, providing a complementary signal for sustained allocation pressure.
- Added `tools/analyze_gc_probe.py`: it rejects missing/duplicated per-second samples, decreasing GC counters, incomplete pause histograms and optionally unexpected duration, then reports warmup-adjusted private-commit/working-set drift and medians without treating OS working-set trimming as proven GC reclamation. Five self-tests pass.
- Added real Windows loopback HTTP regression that makes one old-page fetch, waits until the server receives it, navigates to a new page with a reused request ID, delivers the delayed old HTTP body and then the new body. The new document must never display stale data and must finish its own Promise. Rustfmt, Clippy and the complete workspace test suite pass.
- A new 30-minute Windows Release DOM/GC run with host-pauses and private commit is being captured separately in `docs/gc/2026-10-15-windows-dom-host-private-1800s.csv`; only the completed validated results should establish a final memory gate.

## 2026-10-15 - Complete 30-minute Windows GC host-pause and private-commit regression

- Finished the full 1,800-second Windows 11 Release DOM workload on source 56307af with 1,800 one-second samples, 1,225,904 task ticks, 83,777 successful JS/native sweeps, 83,776 post-parser host checkpoints, zero JS/native GC and callback failures, 335,126 native DOM nodes reclaimed. Native arena ended at 19 reserved / 13 live slots; reserved VM arenas were 619 objects and 333 environments.
- The post-60-second warmup Windows PrivateUsage ranged 2,150,400..2,473,984 bytes and changed from 2,334,720 to 2,404,352 bytes between first/last fifth medians (+69,632 bytes). Estimated private-commit drift was +3,695 bytes/min, while WorkingSetSize medians rose by 184,320 bytes. No evident runaway growth under this workload; these do not establish general zero-leak correctness.
- JS pause histogram p50/p95/p99 bucket upper bounds were 132/132/263 us; 6 host pauses exceeded 16 ms and 2 exceeded 50 ms. The worst host GC pause was 448,180 us, approximately 152 seconds into the run, almost entirely attributed to JS wall-clock GC. The worst JS pass's phase measurements are not sufficient to diagnose the cause; thread descheduling could contribute. Treat pause tail as FAIL for interactive smoothness despite correctness PASS.
- Archived the 1,800-row CSV, final stderr counters and binary/source SHA-256 manifest under docs/gc; validated with tools/analyze_gc_probe.py. Next gates: CPU versus wall time, repeated long sessions, real HTTP navigation/Promise churn and multi-tab/private commit over time.

## 2026-10-15 - Live 20-site modern web regression baseline, no Chromium

- Added `tests/live_web_sites.json` containing 20 unauthenticated real HTTPS destinations: Google, YouTube, Pikabu, Reddit, DeviantArt, GitHub Explore, Stack Overflow, Twitch, Discord, Instagram, TikTok, X, Figma, Canva, Notion, Habr, Wikipedia, MDN, Hacker News and Amazon. No offline substitutes and no authentication/bot bypass.
- Added `op_browser::live_site_probe` to navigate each URL using the original OPBrowser `Engine`, run a bounded real timer/network settling window, collect script failures/skips and page GC/native DOM/paint counters, and render a full 1280x720 actual Win32/native first-viewport BMP. Added `tools/live_web_suite.py` to isolate each site in a time-limited subprocess, optionally shuffle/select URLs, compress screenshots to PNG where Pillow is installed, and produce per-site JSON/Markdown reports. CI remains offline by default.
- First live run: 2026-10-15, three concurrent workers, 23-second per-process limit, 1-second settle. 20 real sites tested and 16 screenshots captured. 10 pages paint partial content with JS failures; two are skeleton-only with no text (YouTube, Twitch); three blank (Reddit, TikTok, X); three HTTP-blocked (Stack Overflow 403, Canva 403, Instagram 429); GitHub Explore paints a visibly malformed layout without recorded JS errors; Discord exceeds the wall-time limit. **No sites are certified functional.**
- Screenshots show Google incomplete, YouTube only gray placeholder rows, Pikabu clipped/misplaced fragments, DeviantArt partial dark navigation/feed with missing imagery, Reddit blank, and GitHub overexpanded menu. Failures identify real rendering/VM priorities rather than an artificial WPT pass score.
- Exported sanitized/reproducible metrics and the PNGs to `docs/live_web/2026-10-15/`, with explanation in `docs/REAL_WEB_BASELINE.md`. Added tests for manifest validation, blank/skeleton/error classification, false-positive rejection, and reporting; changed active project priority to real-site functionality plus in-app profiling, with GC as an observed safety/performance guard rather than a renderer blocker.

## 2026-10-15 - P0 real-website goals and parser error feedback loop

- Updated PROJECT_PLAN.md acceptance gates to center Google, YouTube,
  Pikabu, Reddit and DeviantArt, while keeping the other 15 public
  sites as the regression cohort. First real product gate: a coherent,
  useful first viewport on at least two priority sites; no fabricated
  pages, inflated PASS counts or synthetic-only blocker work.
- ParserScriptRunner now retains at most 24 short causes per page,
  including JsError kinds and categories for unsupported script types,
  empty/oversize scripts, max script count, external script budgets and
  download/source resolution failures. Engine exposes these notes,
  which reset across navigation. live_site_probe emits them; the
  Python runner groups categories into Markdown without saving the
  original JavaScript or HTML.
- First 5-site diagnostic pass pinpointed unsupported operators
  & and ^ in Google, ~ in Pikabu, and Date/Image/performance
  missing on other pages. Implemented conforming original-JS binary
  &, |, ^ and unary ~ operators, including precedence and ToInt32
  wrapping/NaN handling, with VM and browser diagnostic tests.
- Live rechecks: previous Google &/^ errors no longer arise, but
  Google still reports 2 JS failures (later unsupported syntax).
  After ~ support, Pikabu's ~ error also advances to a later blocker,
  while its total 14 failures persist; YouTube remains skeleton-only.
  No site is claimed newly compatible. Next work: broadening JS/DOM
  APIs based on recorded blockers plus genuine interactive profiling.

## 2026-10-15 - P0 original page performance clock and live-site recheck

- Added browser-owned `window.performance.now()` and `timeOrigin` to DOM-initialized original JS runtimes, using Rust Instant for monotonic elapsed time and SystemTime for the Unix-epoch origin. Branded calls and construction rejection are enforced without a third-party browser or JS engine.
- Added an original VM regression for global identity, method shape, monotonic progression, origin and invalid invocation. Rustfmt, all-target strict Clippy, full workspace tests and the Release live-site probe build pass.
- Real HTTPS DeviantArt recheck: 15.05 seconds, 4 script failures and 7 skips, 2,506 native paint commands. Remaining causes include unsupported backticks, a non-callable value and null/undefined access. Previous missing-performance diagnostic absent; no new page compatibility or visual improvement is certified. The native screenshot and JSON remain locally in `artifacts/live_web/performance-2026-10-15/`.
- Open P0: actual interactive load/JS/layout/paint/GC CPU versus wall profiling and the next empirically dominant modern syntax/DOM/layout blockers.

## 2026-10-15 - P0 untagged template literal syntax and five real-page reruns

- Implemented untagged JavaScript template literals without a dependency on any third-party JS engine. The original lexer retains nested interpolation/brace boundaries and cooked text with line normalization and escapes. The parser emits a Template AST; the bytecode generator lowers interpolations to string-first Add operations in source order.
- New lexer/VM tests cover nested templates, objects within interpolations, evaluation order, Unicode and escapes, unterminated inputs and invalid escapes. Tagged templates, lone UTF-16 surrogate escapes, more modern JS syntax and complete language conformance are not claimed.
- Full Rust workspace tests, strict all-target Clippy and release `live_site_probe` passed after four focused template regressions.
- Opt-in native five-site recheck: Google 2 script failures, YouTube 12/skeleton-only, Reddit 1/blank, Pikabu 14/partial, DeviantArt 4/partial. DeviantArt's unsupported backtick diagnostic was replaced by a later syntax error; no page is certified functionally or visually correct. Saved output: `artifacts/live_web/templates-2026-10-15/`.
- Continue with measured modern JS blockers and interactive phase tracing, while preserving the synthetic GC safety gates.

## 2026-10-15 - P0 basic arrow functions with lexical closure semantics

- Added `=>` lexical tokens and an unambiguous, bounded lookahead for ordinary single and parenthesized identifier parameter lists; arrow expression and block bodies lower to original user-function bytecode. Async/default/rest/destructuring syntax is deliberately not claimed.
- Added `FunctionTemplate::is_arrow`: arrows have no own prototype and cannot be constructed; calls inherit lexical `this` and `arguments` from their closure instead of shadowing them at invocation time. Retained arrows use existing GC environment tracing, confirmed by a forced mark/sweep regression.
- Added tests for concise/block bodies, nested closures, `this`, `arguments`, object returns, grouping, no prototype, construction rejection and unsupported parameter patterns. Full workspace tests and strict Clippy passed, as did Release live-probe compilation.
- Opt-in same-five-site live rerun recorded Google 2 errors, YouTube 11, Reddit 1, Pikabu 12, DeviantArt 4. The immediately preceding template-only pass had 2/12/1/14/4 respectively; YouTube still renders no text and Reddit remains blank. Results are diagnostic, not a verified visual improvement. Raw JSON/screenshots in `artifacts/live_web/arrows-2026-10-15/`.
- Next: prioritize the newly exposed syntax/runtime blockers and an opt-in interactive profiler, with screenshots and genuine page interaction as product gates.

## 2026-10-16 - Original JS delete operator and real-site rerun

- YouTube's real HTTPS diagnostics reported `delete is not defined`. Added lexer keyword, parser unary form, reference-aware bytecode and VM behavior for ordinary object/array deletion, missing/declared binding references and non-reference side effects. Array length remains unchanged; null/undefined property bases throw. Host properties and full ECMAScript descriptor behavior remain incomplete.
- Added focused VM regressions. Rustfmt, strict Clippy and the second full workspace test pass; one timing-sensitive interval test failed on first run but passed alone and in the repeated full run. Release live-site probe built.
- Under `artifacts/live_web/delete-2026-10-16/`, YouTube executed 6 scripts and failed 10 (previously 5/11). The missing-`delete` error vanished, but the screenshot still has zero text. Pikabu remains at 12 failures and malformed layout. The settle window changed from 1000 to 1300ms, so totals are diagnostic rather than controlled comparison.

## 2026-10-16 - Browser-owned Image constructor and real-page follow-up

- Implemented bounded classic-script `Image()`/`new Image(width,height)` by reusing original DOM element creation. `img.src`/`alt`/`width`/`height` now reflect staged attributes and authoritative DOM mutations; no embedded browser or third-party JS engine. Dimension checks run before allocating a DOM node. Image network events, natural dimensions and full URL reflection are not implemented.
- Added VM tests for constructor identity, property/attribute consistency, insertion, GC retention and invalid arguments; Windows integration test verifies an actual PNG appears in the native display list after JS `appendChild`. Rustfmt, strict Clippy and full workspace tests passed, as did the Release live-site probe build.
- Public HTTPS first-view recheck (`artifacts/live_web/image-2026-10-16/`): YouTube 7 scripts executed / 9 failed vs 6/10 in the preceding delete-only run; the previous `Image is not defined` failure is absent. Yet 0 text primitives are painted: still skeleton-only. Pikabu unchanged at 4 executed / 12 failed, layout remains malformed. Both new and previous runs used 1300 ms settling; counts are diagnostic, not a visual pass.

## 2026-10-16 - Page URL and original read-only Location host facade

- Bound actual loaded HTTP(S) page URL into the original per-page VM before classic scripts run; `location`, `window.location`, `document.location`, `document.URL`, `documentURI` and `baseURI` now expose the URL and basic parsed components. The shared Location object belongs to the page VM/GC; writes that would pretend a navigation reject explicitly. Non-HTTP pages currently use `about:blank`, not a full file/data Location implementation.
- Added VM tests for URL parts, window/document identity, IPv6 authority and rejected setters, plus engine integration that uses `location.hostname` to change real DOM text. Targeted tests, Rust formatter and release live-probe compilation passed.
- Actual same-site HTTPS rerun at `artifacts/live_web/location-2026-10-16/` with 1300 ms settle: Pikabu 4 executed / 12 failed, former `location is not defined` replaced by a later `value is not callable`; YouTube unchanged at 7 executed / 9 failed and zero text primitives. Neither site passes first-viewport visual/functional acceptance. Network load times and content are mutable, not a controlled visual delta.

## 2026-10-16 - Lazy nullish coalescing and bounded synchronous for-of

- Added original lexer `??` token, parser nullish logical AST with unparenthesized `&&`/`||` mixing rejection, bytecode `JumpIfNullish`, and VM lazy branch on exactly null/undefined. Focused tests cover falsy-preserving values, chains, right-hand side effects, grouped logic and template interpolation.
- Implemented the single-identifier `for (const/let/var x of iterable)` and existing identifier forms in the original parser. Compiler lowers these through existing scoped for-loop control flow with unspellable private names; per-iteration lexical block scopes preserve closures and `break`/`continue`. VM `ToForOfValues` snapshots arrays (including holes), Unicode scalar string values and selected DOM collections, limited to 4,096 entries. Noniterables reject. This subset does not implement generic `Symbol.iterator`, destructuring, `for...in`, user-defined iterators or mutation-sensitive array iteration.
- Added original-VM tests covering array holes, Unicode, nested loops, loop exits, `var`, predeclared targets, lexical closures, noniterables and work caps. Real parser-DOM tests prove `??` and `for...of` over `querySelectorAll` mutate authoritative DOM text. Strict Clippy, Rustfmt, full workspace tests and native Windows startup pass.
- Five real anonymous HTTPS sites rechecked after `??` and `for...of` with 1,300 ms settle; script failures Google 2, YouTube 9, Reddit 1, Pikabu 12, DeviantArt 4. YouTube remains zero text/skeleton; Reddit blank; Pikabu malformed. Added for-in vs for-of fallback diagnostics; the YouTube `for` error still reads `expected ';' after for initializer`, so its blocker needs deeper, bounded syntax-context instrumentation. Raw diagnostic screenshots/JSON remain in gitignored `artifacts/live_web/{nullish,for-of,for-diagnosis}-2026-10-16/`.

## 2026-10-16 - Opt-in real JS source-context diagnostics and own-key for-in

- Original engine syntax failure reporting now optionally includes a bounded UTF-8-safe 40-character left / 48-character right printable context excerpt at the precise compiler byte offset, enabled only by `OPBROWSER_JS_ERROR_CONTEXT=1`. Default diagnostics still omit source snippets; no full scripts are persisted and no telemetry is added. Unit tests cover control characters, Unicode boundaries and caps.
- Native public YouTube and Reddit checks exposed exact JS gaps: YouTube uses `for(k in a[0])`, five regex literals containing backslash escapes, and a labeled statement; Reddit uses `async function` syntax. The previous for-initializer error was not a `for...of` problem. Screenshots and bounded opt-in diagnostics reside only under gitignored `artifacts/live_web/syntax-context-2026-10-16/`.
- Added `Statement::ForIn` / `Expression::ForInKeys` / `Instruction::ToForInKeys`. Existing scoped original compiler lowering now iterates bounded snapshots of own object/string/array keys, skipping array `length`; no ready-made JS engine used. Tests cover `for(k in obj)`, `let`/`const`, holes, strings, null/undefined, `break`/`continue`, and genuine parser-to-DOM text mutation from copied configuration properties. Inherited enumerable keys, insertion order and dynamic enumeration semantics remain incomplete.
- Rebuilt original Rust release probe and reran actual YouTube after for-in: the exact `expected ';' after for initializer` failure vanished, replaced by a later `Type: cannot read properties of null or undefined` at the same script; overall 7 executed / 9 failed, 0 text and skeleton-only. No claim of visual success or full JS correctness. Next attack actual regular-expression syntax and related runtime methods.

## 2026-10-16 - Original RegExp literals, string matching, compound assignment and sequence expressions

- Extended `op_js` lexing with a guarded `/pattern/flags` token that retains slash division after ordinary value tokens, handles escaped delimiters and character classes, and rejects invalid/duplicate flags, unclosed patterns and source over budget. Added `Expression::RegExp`, bytecode `CreateRegExp`, GC-owned `ObjectKind::RegExp`, `test`/`exec`, string `replace`, `match`, `split`, and a lightweight finite-automata `regex` dependency for bounded matching. This is not a ready-made JS engine. Regex compilation rejects unsupported JS lookaround and backreferences rather than inventing behavior. String input <= 64 KiB; regex source <= 8 KiB; result entries <= 256. Implemented UTF-16 lastIndex/match indices and literal non-regex String.split semantics.
- Added lexer/parser `+=`/`-=` via `Expression::CompoundAssignment` and source-evaluation-once `Dup2` bytecode for member writes. Added `Expression::Sequence` and proper comma expression parsing in parentheses, for updates/conditions, statement expressions, return and throw; ordinary argument and array item commas remain separators. New VM regressions exercise side-effect order, nested calls, loops, Unicode, regex classes, rejected constructs, and string replacements. Engine HTML integration confirms original JS regex URL matching + compound assignments mutate real document text.
- Live native HTTPS checks in gitignored `artifacts/live_web/regexp-2026-10-16/`, `artifacts/live_web/regex-compound-2026-10-16/` and `artifacts/live_web/regexp-comma-2026-10-16/`: five earlier YouTube unsupported backslash syntax failures no longer occur, then `+=` resolves another syntax issue, and after comma expressions YouTube advances from **7 executed / 9 failed** to **8 executed / 8 failed**, but still paints **0 text**. Pikabu still fails 12 scripts, Reddit remains blank. New error contexts pinpoint accessor-method object literal syntax (`get playbackRate()` / `get capture()`), labeled statements and missing Web APIs. Do not claim the rendered page is usable or that this subset passes modern-site acceptance.
- Updated human-readable graph and slices, generated checked code intelligence, active project plan, real-web baseline and GitHub Wiki. Remaining P0 includes accessor parsing, async functions, complete ECMAScript regex/iterators, script scheduling, CSS/layout/paint correctness and real memory profiling.

## 2026-10-16 - Original JavaScript getters, setters and concise methods

- Implemented contextual object-literal get/set accessors and concise methods using the original parser, function bytecode and VM. Accessors execute on own/inherited properties with the correct receiver, while malformed arity rejects and ordinary get/set properties remain valid.
- GC-traced internal accessor descriptor cells retain getter/setter closures and captured environments across full collection. Exact thrown-value propagation, computed names and full ECMAScript descriptors remain future work.
- Added VM regressions for real reads/writes, receiver binding, prototype lookup, data shadowing, method calls, syntax rejection and GC survival. Formatting, strict Clippy and full workspace tests passed.
- Native release five-site run with 1300ms settle: failed scripts Google 2, YouTube 8, Pikabu 11, Reddit 1, DeviantArt 3. Previous Pikabu/DeviantArt counts were 12/4, but live content can differ. YouTube remains zero painted text; Reddit blank. Gitignored reports: artifacts/live_web/accessors-2026-10-16/ and accessors-context-2026-10-16/. No visual success claimed.

## 2026-10-16 - Labeled JavaScript control flow and nested finally

- Added original JS statement-label AST with active-scope validation and function isolation; named break/continue support labeled blocks, switches, loops, for-in and for-of. Invalid, duplicate and non-iteration continue targets reject. Bytecode compilation maps labels to correct control destinations and unwinds lexical scopes.
- Extended original Try bytecode with patched label-specific break/continue destinations and named run outcomes. Nested try/catch/finally frames run required finalizers before propagating a named completion to its owning loop or block; no third-party JS engine.
- Focused parser and VM regressions check nested labels, loop exits, invalid targets, nested-finally sequencing and preserved completion. Original HTML integration verifies correct textContent change appears in genuine paint commands.
- Rebuilt the Release real-site probe and tested the five public HTTPS URLs with 1300ms settling under gitignored artifacts/live_web/labels-try-2026-10-16/: Google 2 failed JS, YouTube 8, Pikabu 11, Reddit 1, DeviantArt 3. YouTube remains zero text and Reddit blank. One former YouTube labeled-try syntax rejection now advances to a subsequent expected-expression error, without visual progress; a separate for-of parser blocker remains.


## 2026-10-16 - YouTube for-in comma expressions and 32-bit JS operators

- Read native YouTube syntax-context diagnostics without archiving public scripts. Corrected Parser::for_statement to parse Expression (including comma) on for-in RHS while leaving for-of at AssignmentExpression; shipped snippet for(x in h.style[u]=q,C) now parses. Added parser/VM/HTML-to-paint regression and a negative for-of case.
- The next YouTube syntax context contained this.playbackRate*=-1, 1<<e%32 and Math.random()*1E9>>>0. Added original lexer/parser/VM operators *=, /=, %=, <<, >>, >>>, <<=, >>=, >>>= with JS ToInt32 conversion, masked 5-bit shift counts and correct operator precedence. Compound member assignment retains single evaluation of receiver/property. Tests include uint32 -1>>>0, edge wrapping and native DOM-to-paint.
- Rebuilt original native Windows release probe and checked real Google, YouTube, Pikabu, Reddit and DeviantArt at 1300ms. Three previously noted YouTube syntax errors advance to missing built-in RegExp and Math ReferenceErrors; YouTube still has eight JS failures/zero painted text, Reddit remains blank. Other counts: Google 2, Pikabu 11, Reddit 1, DeviantArt 3 JS failures. No real-site visual compatibility claimed. Probe artifacts are gitignored.


## 2026-10-16 - Original Math and RegExp globals

- Implemented original heap/GC-rooted Math global with seventeen numeric methods, standard constants and OS-seeded non-cryptographic bounded Math.random. Tests cover value range, negative zero, NaN, Infinity, method lengths and integration with existing JS shift operators.
- Implemented original RegExp function/constructor, sharing the existing finite Rust regex subset with literal regex creation. Added flag validation, default empty pattern source, a RegExp prototype, and constructor/literal instanceof tests. Unsupported regex patterns remain rejected.
- Deterministic VM and HTML DOM-to-native-text regressions pass for both globals. Rebuilt native Windows release probe and checked five live sites at 1300ms under artifacts/live_web/math-regexp-2026-10-16. Site failure counts remain Google 2, YouTube 8, Pikabu 11, Reddit 1, DeviantArt 3; YouTube has zero text, Reddit blank. Former missing Math/RegExp errors now proceed to missing navigator/Symbol and TypeErrors, not visual compatibility.


## 2026-10-17 - Honest navigator and UTF-16 String search

- Implemented original per-document navigator object, sharing the same identity through navigator and window.navigator. Exposes OPBrowser/0.1 User-Agent and honest platform/vendor, documented en-US fallback, languages, bounded availableParallelism, and cookieEnabled=false consistent with op_net stripping cookies. Unsupported host APIs stay undefined.
- Added String.prototype.indexOf and includes via bounded UTF-16 code-unit searches, with length metadata and JS receiver validation. Fixed Function.prototype.call semantics so strict native builtins retain null/undefined receiver while sloppy user functions still substitute global this.
- VM tests cover navigator, document reset, feature detection, UTF-16 surrogate-pair indexes, String search positions, native receiver errors and sloppy function.this. HTML script changes DOM and native paint text. Real Google/YouTube/Pikabu/Reddit/DeviantArt run with 1300 ms settle in gitignored artifacts/live_web/navigator-string-2026-10-17 has JS failures 2/8/11/1/3; YouTube navigator error advances to later TypeError, but YouTube paints no text and Reddit remains blank. Symbol still missing.


## 2026-10-17 - Original Symbol primitive and symbol property storage

- Added original JsValue::Symbol(JsSymbol) identity-bearing primitive, Symbol() unique allocation, Symbol.for/keyFor registry and selected well-known symbols. The existing VM owns dispatch and a bounded 1,000,000-symbol ID space without a third-party JS engine.
- JsObject now stores symbol-keyed values separately from ordinary strings. Original bytecode handles read/write/delete/update and the in operator by symbol ID; prototype lookup, for-in omission and JSON omission have regressions. GC traces symbol property edges and object slot recycling initializes empty symbol property maps. Numeric symbol coercions fail closed.
- Original JS VM tests cover uniqueness, registry, well-known symbols, prototype/in/delete/update, string-vs-symbol separation, JSON/for-in omission, TypeErrors and GC retention of an object only reachable through a symbol property. Inline HTML script reaches DOM text and native paint command.
- Native Windows Release 1300 ms HTTPS probes in ignored artifacts/live_web/symbols-2026-10-17 still report failed scripts Google 2, YouTube 8, Pikabu 11, Reddit 1, DeviantArt 3. YouTube now advances beyond Symbol is not defined to a later callable TypeError but paints zero text; Reddit remains blank. This is not a live website compatibility pass. Full Symbol reflection/iterators remain open.


- Follow-up within the same change: symbol-key maps are now lazily allocated as Option<Box<HashMap<..>>> per JsObject, avoiding an inlined HashMap header on the large majority of plain JS objects. Symbol properties remain strongly traced by GC and the optional map is released after its last symbol is deleted. The intentionally sparse boxed-table tradeoff is documented for strict Clippy. Full Rust workspace, Win32 smoke and Symbol regressions pass.


## 2026-10-17 - YouTube non-callable diagnostics and original Array/Object methods

- Added explicitly opt-in bounded recent-property call trace behind OPBROWSER_JS_ERROR_CONTEXT=1 to identify missing native methods without archiving site scripts. Bounded to 16 entries, sanitized 48-character member names, absent on normal runs.
- Initial real YouTube trace located getOwnPropertyDescriptor, createElementNS, Object.create and Array.shift. Implemented original Array.prototype.shift/unshift with holes and 4096-element bounds, Object.create(null/object) with explicit rejection of unsupported property descriptors, and own data/accessor Object.getOwnPropertyDescriptor subset. VM and HTML-to-native-text-paint regressions pass.
- Windows Release 1300 ms run stored under ignored artifacts/live_web/queue-object-methods-2026-10-17 shows JS failed Google 2, YouTube 5 (previously 8), Pikabu 11, Reddit 1, DeviantArt 3. Remaining YouTube callsite diagnostics include Object.defineProperty and document.createElementNS. YouTube still paints zero text and Reddit is blank; neither real-site compatibility nor complete property descriptors are claimed.


## 2026-10-17 - Original Object.defineProperty and sparse property attributes

- Implemented original Object.defineProperty on ordinary objects, arrays (except array.length changes) and functions, with data and basic accessor descriptors, per-object lazy metadata keyed by string/symbol, and writable/enumerable/configurable flags. Strict guardrails reject invalid mixed descriptors, non-configurable redefinitions, unsupported host objects and symbol accessors.
- Object.getOwnPropertyDescriptor now reflects own attributes, while ordinary writes and deletes, for-in and JSON.stringify observe the new flags. Existing GC traces property values and dedicated unit/integration regressions cover non-writable assignments, accessor dispatch, symbol keys, deletion, invalid redefinitions and retained descriptor-owned objects.
- Release 1300ms five-site suite under ignored artifacts/live_web/define-property-2026-10-17: JS failures Google 2, YouTube 4 (from 5 immediately prior and 8 at start of turn), Pikabu 11, Reddit 1, DeviantArt 3. YouTube still has zero painted text and skips 19 scripts due to the test-script limit; Reddit remains blank. The next verified blockers are createElementNS and null/undefined property reads. This is not an actual YouTube page pass.


## 2026-10-17 - Real SVG namespace identity and bounded null-property diagnostics

- Added document.createElementNS with namespace and qualified-name validation, explicit namespace in op_dom::ElementData, staged JS-to-host CreateElementNS operations, and namespaceURI/localName/prefix/tagName/nodeName support. Rebinding synthetic IDs and GC cleanup preserve namespace metadata. Legacy manually synchronized HTML snapshots retain uppercase tag-name behavior.
- VM tests cover SVG case preservation, reserved prefixes, invalid names and namespaces, host receiver checks and detached GC. Native op_dom and two-script HTML-to-original-paint integration tests pass. This does not implement SVG rasterization or full Unicode XML names / HTML parser foreign namespaces.
- Native YouTube 1300 ms Release probe no longer reports missing createElementNS but remains at 4 failed initial scripts, 0 text primitives and 19 skipped scripts. Opt-in diagnostics reveal null/undefined reads of set, responseStart and prototype twice. Ignored artifact artifacts/live_web/namespace-2026-10-17. Other sites Google 2, Pikabu 11, Reddit 1, DeviantArt 3 JS failures. Real YouTube visual compatibility is not yet achieved.

## 2026-10-19 - Original no-await async functions and live Reddit triage

- Added contextual async function declarations and expressions to original Rust parser, bytecode and VM. A no-await call returns a real self-hosted Promise using Promise.resolve (including adoption) or Promise.reject for thrown JS values / runtime Reference and Type errors. Instruction-budget exhaustion is still fatal.
- Async functions cannot be constructed and have no own prototype. The parser explicitly rejects unsupported await and await parameters; async arrows and full continuation scheduling are not claimed.
- Focused parser and VM tests cover declarations, expressions, contextual identifiers, Promise values/adoption, exceptions and invalid construction.
- Release original-engine five-site native 1300ms test: Google 2, YouTube 4, Pikabu 11, Reddit 1, DeviantArt 3 script failures. Reddit now fails at the real unsupported await but still paints a blank page; YouTube still paints zero text. Output is in ignored artifacts/live_web/async-five-2026-10-19/.
- NEXT: actual await suspension/microtask continuations, script loading and first-viewport layout. No website is claimed functional.

## 2026-10-19 - P0 direct await continuations and async arrows

- Continued from published main 217c2c1. Original parser recognizes contextual async arrows and simple direct await variable initializers, expression statements and returns in async functions. It lowers a bounded chain of up to 32 awaits into Promise.resolve(...).then(lexicalArrow) jobs; pending Promises resume after later microtask checkpoints, not synchronously. Unsupported nested expression/if/try/loop await rejects explicitly. This is not a general suspended-stack VM.
- Async arrows carry independent is_async/is_arrow flags into original bytecode and runtime. Lexical this/arguments and Promise return adoption/rejection survive. Unspellable internal continuation parameter names avoid page-script collisions.
- New parser and original-VM regressions verify async arrow expressions, block bodies, invalid placements, delayed settlement over distinct JS jobs, multiple awaits, explicit thrown/rejected results, lexical contexts and pending fetch response completion after an explicit GC sweep. A genuine original HTML -> JS -> DOM -> Windows paint regression verifies text updates after two awaits.
- Release real-network test on five unchanged priority URLs with 1300ms settle reports JS failures Google 2, YouTube 4, Pikabu 11, Reddit 1, DeviantArt 3. YouTube still paints 0 text, Reddit paints a white viewport. Opt-in Reddit source context now advances past async-arrow syntax to a complex await placement rejected by the limited lowering. A previous interim Pikabu timeout did not recur in the final five-site run. Diagnostic artifacts are gitignored at artifacts/live_web/await-arrows-five-2026-10-19/ and await-arrows-reddit-2026-10-19/.
- Next: general await continuations through arbitrary expression/try/finally control flow and real-page script loading/layout; visual compatibility is not claimed.

## 2026-10-19 - P0 expression-level await with preserved native method receivers

- Continued clean public main 770427f and the original Rust-only JS runtime. Added new `crates/op_js/src/await_lowering.rs` bounded CPS lowering for eager nested await operands of unary/binary expressions, calls, constructors, array literals, comma sequences, member keys, simple assignments and conditional/logical tests. Each extracted await resumes via existing self-hosted Promise.then microtasks, using unspellable NUL-prefixed unique capture names.
- Expressions preserve JavaScript left-to-right pre-await side effects. Previously evaluated functions, computed method getters and earlier arguments are captured before suspension; a new compiler-only `Expression::CallWithReceiver` generates the original bytecode `Instruction::Call{has_receiver:true}`, not writable function.call. Unsupported await in try/finally, loop control flow, conditional branches, logical right-hand operands, and some object/assignment targets explicitly rejects. This is NOT a true fully resumable VM frame or full ECMAScript scheduling conformance.
- New regressions verify computed eager-expression values, rejected promises, before/after getter order, correct method `this` with poisoned `.call`, multiple awaited arguments, GC while pending, and real HTML DOM-text mutation reaching native Win32 paint. Existing async and other regression tests must remain green.
- Release diagnostic under ignored `artifacts/live_web/expression-await-five-2026-10-19/` on the same five public anonymous URLs still reports Google 2, YouTube 4, Pikabu 11, Reddit 1 and DeviantArt 3 initial script failures; Reddit white, YouTube no text. Reddit still rejects await in its complex script. Do not claim increased site compatibility without actual visible/interactable content. Historical pinned Test262 subsets: parser 523/1983 and broad runtime v2 78/179 attempted, last recorded earlier; pinned external test262 files are not present at C:\src\test262\test in this session, so no current upstream conformance percentage was measured.
- NEXT: genuinely resumable try/finally and branching await semantics and fix actual first-viewport JS/DOM/style/layout blockers; profile GC from real navigation before premature completion claims.

## 2026-10-19 - P0 ordered object literal and two-arm conditional awaits

- Implemented object-literal data-field CPS extraction with previous-value capture, preserving evaluation order across Promise suspension and explicit garbage collection. Accessors and __proto__ with await remain guarded.
- A ternary with exactly one direct await in each arm now selects the branch before awaiting; parser accounting recognizes two syntactic awaits but one runtime suspension. One-sided/nested branch awaits, logical RHS, loops and try/finally still reject.
- Added runtime tests for pending-GC, evaluation order, selected-side effects, nested object values, awaited ternary tests and fail-closed cases, plus an original HTML -> JS -> DOM -> native text-paint integration test. Clippy and targeted tests passed.
- Full Rust workspace tests, formatting, strict Clippy, Win32 smoke, generated graph/slicer verification and native Release probe build passed. Repeated five public HTTPS sites with 1300ms settling at ignored `artifacts/live_web/conditional-object-2026-10-19/`: JS failures Google 2, YouTube 4, Pikabu 11, Reddit 1, DeviantArt 3. YouTube paints zero text; Reddit remains blank. No verified visual-site improvement. Historical Test262 numbers were not rerun.

## 2026-10-19 - P0 one-sided returning awaits and returning short-circuit expressions

- Original Rust CPS lowerer now recognizes `return test ? await a : b`, `return test ? a : await b` and `return left &&/||/?? await rhs` with one direct await. Compiles real `if` return paths rather than eagerly awaiting skipped operands. Logical left is captured only once, with JS nullish semantics for `??`.
- Added focused VM scheduling tests for both ternary directions, pending Promise across forced GC, rejection, `&&`, `||`, `??`, null/undefined and eager side-effect counts. Updated old negative expectations to assert still-unsupported awaited conditions/nested and try/finally instead of newly supported syntax. Native `op_engine` HTML-to-DOM-to-paint test asserts actual text pixels.
- Entire Rust workspace suite, Clippy strict, formatting and Win32 smoke passed. An intermittent localhost WinHTTP OS 12030 failure passed on targeted retry before the full green run. The refreshed Release probe on the same five real URLs shows unchanged JS failures 2/4/11/1/3; YouTube still paints no text and Reddit remains blank. Results remain gitignored at `artifacts/live_web/one-sided-await-2026-10-19/`.
- This bounded optimization is limited to return operands; arbitrary conditional expressions, statement branches, loops, try/finally and genuine suspended VM frames remain P0. No current external Test262 conformance run was performed.


## 2026-10-19 - P0 guarded if/await, template/throw CPS and multi-declarator live Reddit unblock

- Implemented original JS CPS lowering for awaited if tests, throw expressions and template substitutions with pre-await stringification and correct evaluation order.
- Added awaited nested if branches only when those branches unconditionally return/throw. Nonterminal branches, loops and try/finally still reject rather than silently corrupting control flow.
- Added ordered multi-binding declarations containing await, preserving initializer side effects across Promise jobs. Tests cover multiple awaits, pending GC, rejected Promises, nested if branches and actual original HTML -> DOM -> Win32 painted text.
- Parser diagnostics now retain the offending await byte offset and the unsupported statement category through nested functions and async arrows. This identified the live Reddit blocker in a variable declaration.
- Release native 1300ms five-site HTTPS test at gitignored artifacts/live_web/branch-multidecl-five-2026-10-19/: initial JS failures Google 2, YouTube 4, Pikabu 11, Reddit 0 (formerly 1), DeviantArt 3. Reddit advances 0 executed/1 failed -> 1 executed/0 failed, but remains white with zero DOM mutations, zero text and one paint command. No site compatibility is claimed.
- Full Rust suite, strict Clippy and startup smoke passed. Remaining P0 includes real suspend/resume through nonterminal if/loop/try/finally, correct var/lexical scopes, real-page layout and profiling. External Test262 was not rerun.
## 2026-10-19 - P0 read-only DOM first-paint diagnostics and script cap experiment

- Added `op_engine::DomContentDiagnostics` and `Engine::active_dom_content_diagnostics()`: one bounded traversal of connected native DOM (100,000-node ceiling) with computed-style checks; numeric-only counts for elements, script tags and src presence, forms, inputs, iframes, images, body text, nonvisual-source text, CSS-suppressed text and visible candidates. No page strings or attribute values are logged.
- Exposed all counters in the native `live_site_probe` alongside script and Windows paint diagnostics. Unit tests verify hidden CSS text, parser-consumed script content, detached DOM subtree exclusion and reset on navigation.
- Native Release HTTPS census at ignored `artifacts/live_web/dom-census-extended-2026-10-19/` proved Reddit has 156 connected nodes, 69 elements, a form, 4 inputs, zero external script tags, zero body text nodes and zero DOM mutations despite 1 executed / 0 failed JS scripts. White viewport is upstream of text paint. This may be a service/interstitial shell; no claim of confirmed challenge/bot blocking.
- YouTube has 470 connected nodes, 13 body text nodes all CSS-suppressed, 9 external scripts, 35 CSS errors, 4 JS errors and zero painted text. Those are different blockers than Reddit.
- Measured raising MAX_SCRIPTS from 16 to 32: YouTube executed 24 scripts with 7 failures (was 12 executed/4 failures), remained textless; Pikabu exceeded the 23-second probe timeout. Reverted the change completely; did not relax budgets in final source. Need targeted bootstrap, CSS and JS repairs instead.
- Full Rust workspace, strict Clippy, smoke, code intelligence and real-site regression gates required before publishing.
- Final validation: cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace, original Win32 startup smoke and code_intelligence.py --check all pass. The bounded 16-script Release five-site rerun at ignored artifacts/live_web/dom-census-final-2026-10-19/ returns the previous classifications: Google partial (2 JS errors), YouTube textless (4), Pikabu partial (11), Reddit blank (0), DeviantArt partial (3). Diagnostic-only update, not a claim of site readiness.
## 2026-10-19 - P0 original responsive media CSS and common state selectors

- Added bounded `@media` screen parsing for actual viewport dimensions: screen/all/print, comma alternatives, `and`, min/max/exact px width/height, orientation and nested `@supports`. Unsupported condition syntax fails closed; unsupported at-rules are categorized without exposing arbitrary author identifiers.
- Plumbed viewport-aware author style collection through `op_css`, original `op_engine` document loading and inline pages. `PreparedDocument` detects size changes and recascades before reflow, without another network request. Native resize and CSS regression tests pass.
- Parsed and matched initial `:hover/:active/:focus/:focus-visible/:focus-within` as false pending native input-state integration, and bounded `:enabled/:disabled/:checked/:read-only` using HTML element attributes. Updated obsolete parser tests to use truly unsupported pseudo classes.
- Native probe groups parser messages by fixed privacy-safe categories only; a test asserts author-defined selectors and property names never appear.
- Release public HTTPS comparison (ignored `artifacts/live_web/viewport-media-2026-10-19/` and `artifacts/live_web/media-and-pseudo-2026-10-19/`): CSS parser errors YouTube 35 -> 22, Pikabu 532 -> 114, DeviantArt 676 -> 170. YouTube still renders zero text with 4 JS failures; Reddit remains white. Pikabu text primitives 799 -> 691, DeviantArt 2493 -> 806; changed paint counts are NOT visually verified as improvements. No site readiness claimed.
- Still unsupported: dynamic pointer/keyboard pseudo states, many media features, @font-face, @container, full JS startup and accurate layout.
- Final gates: cargo test --workspace, cargo clippy --workspace --all-targets -- -D warnings, cargo fmt --all -- --check, original browser startup smoke and code intelligence check all passed. Final Release probe at gitignored artifacts/live_web/css-media-state-final-2026-10-19/ confirms CSS errors YouTube 22 / Pikabu 114 / DeviantArt 170, unchanged corresponding JS error totals 4 / 11 / 3 and still no YouTube text. Public-page text primitive counts vary between visits; a reference-browser oracle is required before asserting visual progress.
## 2026-10-19 - P0 native mouse hover and bounded click focus through original CSS

- Added `op_css::StyleInteractionState` keyed by generation-safe DOM NodeId, with explicit-state selector matching and author cascade API. Threaded state through ancestor/sibling/relative and nested `:is/:not/:has/:nth-child` matching; `:hover` and `:active` are ancestor-aware; `:focus` is exact; `:focus-within` includes ancestors. Default no-input CSS behavior remains unchanged.
- Original `op_engine::PreparedDocument` retains input snapshot and caches `op_layout::ClickRegion` rects from the last native render to avoid layout on every WM_MOUSEMOVE. `Engine::hover_at` recascades and renders only when the hit target changes; coordinates outside page clear hover. Garbage collection prunes stale target IDs. Mouse click on a supported focusable ID block, including `tabindex`, updates focus even without JS handlers; navigation resets input state.
- Win32 translates `WM_MOUSEMOVE` and `WM_MOUSELEAVE` into `NavigationEvent::Hover`, with document/toolbar and page scroll coordinate handling. The main worker collapses repeated busy pointer events to the latest coordinates and preserves scrollbar drag ordering.
- Added focused original CSS and engine pixel-path regressions: descendant/ancestor and nested selector matching, hit-region hover enter/stay/exit, native click focus, navigation cleanup, busy event coalescing. All workspace tests, Windows-native UI tests, strict Clippy, formatting and native startup smoke pass.
- Five public native Release sites still have unchanged CSS/JS failures and classifications (ignored `artifacts/live_web/native-pointer-states-2026-10-19/`): YouTube textless, Reddit blank, other three partial. Noninteractive URL probes do not validate hover visuals; this is a bounded interaction feature.
- P0 remaining: full ID-less/inline hit testing, press/release `:active`, keyboard `:focus-visible`, accurate JS selector/input events, CSS invalidation optimization. No Chromium or ready-made engine added.

## 2026-10-19 - P0 ID-less block and inline glyph source hit testing, native :active

- Original layout records hit rectangles for every rendered ordinary block, not just id-bearing blocks; actual inline text/link DOM source spans are carried through wrapped TextBox runs and measured using glyph-prefix widths (at most 256 origin spans per text run). Unlike an early rejected attempt at synthetic inline CSS boxes, this preserves existing text wrapping and alt-image fallback order.
- Inline and block hit regions follow existing overflow clipping, nested scroll translation and relative-position output transforms. The native Engine caches the generation-safe hit map and shares it for hover and press.
- Mouse-down drives CSS :active; mouse-up or cancellation clears it before native scrollbar/DOM click dispatch. Win32 captures page mouse presses, releases capture, sends cancellation for outside-page mouse-up or lost capture, and handles repeated HWND window-class registration. The worker keeps press/cancel/click/link event order while coalescing queued hover.
- Added original Rust and real Win32 regression tests for ID-less block/inline hyperlink hover, clipped span hit regions, :active press/click/release/navigation reset, mouse capture outside-page release and queued event order. Full layout suite, Win32 UI, browser and link smoke, strict Clippy passed. One pre-existing Windows local HTTP test transiently hit WouldBlock on the first concurrent workspace run, then passed isolated and in a complete second workspace run.
- Five anonymous HTTPS Release sites remain partial/blank as before; no declaration of YouTube/Reddit rendering readiness. Visual stacking-order, replaced/atomic inline hits, keyboard focus-visible and JS DOM selectors still P0.

## 2026-10-20 - P0 native DOM hit order follows original stacking-context paint hierarchy

- Extended original op_layout::ClickRegion with Option<PaintKey> and captured paint-group identity for relative/positioned block outputs, inline fragments and inline text-run hits. Positioned descendant hit regions receive the same key as the decorated/painted output while retaining original clips/scroll offsets.
- Replaced the old area-minimum hit heuristic in op_engine with original paint-group parent-tree ordering. Negative stacking children are visited before their root normal flow; positive contexts follow z_index/source_order; DOM preorder breaks normal-flow ties, and nested z=999 cannot escape a parent beneath a later sibling context.
- The computed order is cached with each native render for hover/mousedown and rebuilt from the on-demand click layout. An overlapping JS listener test confirms the frontmost target receives the click and mutates the real DOM; other regressions cover negative/positive z, equal z, normal flow and nested contexts.
- Passed cargo fmt, strict Clippy, cargo test --workspace, native Win32 startup and link smoke; Release native 5-site suite preserves previous outcomes: Google/Pikabu/DeviantArt partial, YouTube textless, Reddit blank. Live site checks are noninteractive and do not certify CSS hit-target conformance.
- Pending: exact interleaved paint item hit ordering, replaced/atomic inline targets, native hyperlink occlusion, CSS pointer-events, dynamic styling optimization and keyboard/DOM event alignment. No third-party browser/JS engine added.

## 2026-10-20 - P0 original CSS pointer-events and DOM-gated native hyperlink clicks

- Added inherited CSS `PointerEvents {Auto,None}` with standard CSS-wide keyword handling in op_css. Native hover, active and DOM click targeting now skips pointer-events:none/visibility:hidden elements while allowing descendant pointer-events:auto overrides, without changing what the page paints.
- Original inline raster image entries carry optional source NodeId for normal image elements; line-paint produces matching generation-safe native ClickRegion rectangles at the same image coordinates and stacking paint key. Generated pseudo-images remain outside source-DOM hit mapping.
- Win32 link activation now carries document coordinates in `FollowLinkAt` instead of blindly navigating based on a painted hyperlink rectangle. Original engine confirms the topmost pointer-eligible target belongs to the same DOM anchor before navigation. If a block covers it, dispatch an ordinary DOM click to that block; link rectangles are scanned in reverse display-list order.
- Added offline link tests for fully occluded links, pointer-transparent overlays, separate overlay JS onclick, linked raster images, and correct inherited pointer eligibility. Rust full workspace, Clippy, native Win32 startup/link/image smokes all pass.
- Anonymous Release five-site sample under ignored `artifacts/live_web/pointer-events-native-link-2026-10-20/` preserves previous outcomes (Google/Pikabu/DeviantArt partial, YouTube no text, Reddit blank). The tests do not certify full site compatibility.
- Remaining: exact paint-aware pointer targeting, unpainted/replaced/atomic items, native hyperlink cursor sync, cancelable JS default-action semantics, keyboard focus, modern JS bootstrap. No external browser engine added.

## 2026-10-20 - P0 native cancelable JS anchor click and HTML onclick return false

- Introduced op_js::DomClickDispatch with handled/default_prevented flags and a new synchronous result-bearing dispatch API, preserving the earlier public bool return contract and programmatic event entry. Cancellation survives early propagation stops and normal completion. Active event resources still undergo existing cleanup.
- Wired browser engine native click dispatch to capture cancellation after VM event delivery and DOM mutations; validated native anchor activation calls the same click path before its default hyperlink navigation. Prevented clicks stay on the source page while applying script DOM changes. A dispatch VM error prevents accidental navigation.
- HTML onclick property handlers returning exactly false now cancel a cancelable click event; addEventListener callback return values still do not. Legacy returnValue=false, passive preventDefault semantics and capture-phase cancellation continue to use the original VM behavior.
- Added an end-to-end local navigation test matrix covering target preventDefault, ancestor capturing preventDefault, onclick preventDefault/return false, legacy returnValue=false, passive prevent ignored, stopPropagation without prevention, and normal handler navigation; no third-party browser or JS engine dependency added.
- Full workspace tests, op_js 261-unit suite, cargo fmt, strict Clippy and native Win32 startup/link/image smoke pass.
- Release 5-site check: Google/DeviantArt partial; YouTube textless; Reddit blank; Pikabu timed out at 23s both in batch and solo, and again with 45s solo limit. Previous Pikabu partial output loaded in ~17s, so a real-site timeout regression remains **unresolved** pending controlled before/after network/CPU profiling. Do not claim general site performance is unchanged.
- Next steps: on-click anchor/href DOM mutation semantics; keyboard/default activation, JS programmatic click, and diagnosis of Pikabu load stall.

## 2026-10-20 - P0 first native Tab focus/Shift+Tab, CSS focus-visible and keyboard Enter navigation

- Original Win32 page HWND now maps keyboard WM_KEYDOWN Tab and Shift+Tab to native FocusNext and Enter to ActivateFocused, leaving the child URL field unaffected; mouse-down on page transfers OS focus back to page HWND. New browser worker commands retain keyboard transitions while busy and pass actions into the original engine.
- Bounded connected DOM traversal constructs sequential focus order: positive integer tabindex first ascending, zero/natural focusables in document order, skipping negative tabindex, hidden/display:none/visibility:hidden, disabled controls and input type=hidden. Focus state remains generation-safe and is reset on navigation.
- Native keyboard focus recomputes author :focus/:focus-visible/:focus-within CSS and paints a minimal blue fallback focus rectangle when an element has native hit geometry. Mouse focus clears the keyboard-visible modality; native Tab moves both directions and wraps.
- Enter on a focused link/control runs original trusted cancelable JS click without faking a mouse pointer; DOM mutations and preventDefault are respected. Anchor href is read after listener dispatch. Browser worker checks history changes to distinguish keyboard hyperlink navigation from repaint, allowing UI address/history presentation.
- Tests cover Tab and reverse order, tabindex prioritization, hidden/disabled exclusions, CSS focus-visible and default focus ring, mouse modality, canceled vs allowed Enter navigation, real Win32 message routing and toolbar address isolation, and busy queue ordering.
- Full Rust workspace, strict Clippy, Win32 suite, native window smoke and link smoke pass. Anonymous 5-site Release load: Google/DeviantArt/Pikabu partial, YouTube textless and Reddit blank; Pikabu succeeded in ~18.4s after earlier repeated 23/45s timeouts, so no conclusion about prior stalls.
- Remaining P0: focus scroll-into-view, keyboard DOM key/focus events, full form semantics, fallback ring for elements without hit rectangles, keyboard toolbar cycle, complete accessibility. No third-party browser/JS engine added.

## 2026-10-20 - P0 original nested Tab scroll-into-view and JS focus transitions

- Added original LayoutTree.focus_regions holding pre-overflow-clipping focus coordinates; retained click_regions clipping and pointer events for hit testing, so hidden target portions do not become clickable. Updated six op_paint fixture layouts.
- Engine now scrolls CSS overflow ancestors in inner-to-outer order using fresh original layout geometry after each adjustment, including vertical and horizontal offsets with JS-owned scroll positions. A one-shot Engine pending_focus_bounds gives the remaining document viewport top/bottom to the worker.
- Win32 NativeBrowserWindow::reveal_document_bounds uses existing SCROLL_Y and document scroll limits to reveal offscreen focused elements with an 8px margin. Worker includes optional bounds only on FocusNext replies after painting; no scroll jitter on repeated visible focus.
- Refactored original JS trusted native click dispatch to also deliver noncancelable focus/blur and bubbling focusin/focusout through the same synchronous capture/target/bubble/once/passive listener mechanism. Engine dispatches old blur/focusout then new focus/focusin on Tab and commits DOM mutations before CSS recascade and paint.
- Tests: nested two-level overflow scrolling, pre-clipped target still not clickable, root document focus bounds with reverse traversal, real Win32 downward/upward viewport reveal without repeated jitter, JS focus capture/target/bubble ordering and listener DOM mutation. Full workspace, Clippy and native browser/link smoke passed.
- Five public Release sites remain Google/DeviantArt/Pikabu partial, YouTube without text and Reddit blank. An existing interval self-cancel test failed once during a full workspace run, passed on isolated retry and on full-suite rerun; timing flakiness not diagnosed.
- Remaining: mouse focus event parity, relatedTarget and document.activeElement, keydown/keyup cancellation/defaults, full forms and robust scroll anchoring, comprehensive web compatibility.

## 2026-10-20 - P0 synchronized DOM activeElement and cancelable page KeyboardEvent input

- Added original VM document.activeElement as a read-only live host-synchronized element reference with body as the initial/no-focus target; scripts cannot assign a fake reference. Focus transition dispatch synchronizes it before blur/focusout/focus/focusin callbacks.
- Engine native pointer click now sends actual focus change events and applies DOM mutations before its normal trusted click handler, preserving focus-visible modality behavior.
- Introduced compact op_js::NativeKeyboardInput and shared original EventTarget dispatch for browser-owned, trusted, cancelable, bubbling keydown/keyup. Event fields include key, code, shiftKey, ctrlKey, repeat, currently with alt/meta false. No ready-made JS or browser engine.
- Win32 WM_KEYDOWN/WM_KEYUP on the page HWND produce ordered NavigationEvent::KeyDown/KeyUp. Native address field Enter, Ctrl+L and F5 remain intact; F5 precedence was explicitly regression-tested. Worker queues key events and passes input through public op_engine re-export, avoiding direct browser-shell dependency on op_js.
- Engine calls JS key listeners and applies DOM mutations before Tab or Enter defaults; a canceled keydown prevents Tab focus movement or Enter link activation. Unfocused page keys dispatch from body to document listeners.
- Added local HTML regressions for canceled Tab/Enter, uncanceled Enter navigation, keyup fields, modifier/repeat metadata and unfocused body bubbling; mouse focus transitions verify document.activeElement seen inside focus/blur and click; Win32 and worker ordering tests added.
- All workspace tests, strict Clippy, native startup/link/image smoke, Release probe build and five-site noninteractive baseline pass. Google/DeviantArt/Pikabu partial, YouTube textless, Reddit blank, without claiming full compatibility.
- Remaining: Element.focus/blur, relatedTarget, removal of focused element, full text input/IME/keyboard defaults, alt/meta, and modern JS/layout work.

## 2026-10-20 - P0 first-party programmatic Element.focus()/blur() integrated with CSS

- Added DomFocus/DomBlur builtins to each original JavaScript DOM element proxy. The VM checks basic focusability for attached HTML elements including tabindex and ordinary controls, ignores disabled/hidden inputs, keeps repeated focus and nonactive blur as no-ops, and limits nested focus changes to eight calls.
- The original JS runtime updates read-only document.activeElement immediately, delivers the previously implemented noncancelable blur/focusout and focus/focusin event paths, and records one-shot dom_focus_dirty without borrowing a native DOM tree.
- Original PreparedDocument::render consumes the script-owned focus transition, maps raw VM index to generation-safe NodeId, updates CSS :focus matching and repaints without duplicating events. Host-originated focus continues via existing Tab/mouse dispatch with shared activeElement.
- Added three real HTML engine regressions: initial inline script focuses enabled element while skipping disabled/repeated focus, events and CSS change together; blur-to-body clears focus with one event; script focus from a native click moves host focus without redundant events.
- Passed cargo fmt, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace, Win32 startup/link/image smokes, optimized Release native probe and five public sites (partial Google/Pikabu/DeviantArt, textless YouTube, blank Reddit).
- JS readiness remains a *qualitative* estimate around 30–35% of modern ECMAScript implementation. Last pinned handpicked Test262 parser v1 523/1983 (26.37%) and runtime v2 78/179 attempted (43.58%; 110 skipped) are historical and not representative overall conformance; not rerun.
- Further P0: display:none/inert/fieldset focus predicates, relatedTarget, removed focused elements, script focus scrollIntoView, full keyboard text editing/IME and robust standards coverage.

## 2026-10-20 - P0 first-party Unicode HTML input/textarea editing

- Added `op_engine::forms::TextEditor`: Unicode scalar-indexed caret and anchor, bounded 4,096-character edits, Backspace/Delete, selection and Home/End/arrows, Ctrl+A and textarea newline. UTF-8 byte offsets are computed only at a valid char boundary.
- Win32 page `WM_CHAR` maps BMP code units and UTF-16 surrogate pairs to ordered `NavigationEvent::TextInput`; address toolbar remains untouched. Canceled JS keydown suppresses the following native character. Native Win32 tests cover Cyrillic, emoji and address input isolation.
- Original VM supports `input/textarea.value` getter/setter through the existing DOM attributes. Host changes synchronize authoritative DOM and VM, dispatch cancelable `beforeinput` before editing and bubbling noncancelable `input` after, committing handler DOM mutations.
- First-party op_layout creates control glyph text, placeholder, password mask, minimum-width source DOM hit regions and basic textarea line breaks. op_paint display-list overlay draws field bounds and a caret, without adding WebView/native EDIT controls.
- Added offline HTML regression tests covering mouse click focus, typed Cyrillic/emoji, Unicode Backspace and replacement selection, readonly, event cancelation, script .value and textarea Enter, plus `examples/forms/index.html` manual demo.
- The existing 128-level inline stress test had a Windows test-thread stack overflow under default harness settings; it now uses a 16MiB dedicated test thread (without changing actual layout behavior). Full workspace tests, Clippy, native startup/link/image smoke and Release 5-site baseline pass.
- Deliberate limitations: simplified inline form layout and approximate caret; no visual selection highlighting, mouse click-to-caret, clipboard, IME composition, JS selection APIs, complete multiline wrapping/scrolling or real form submission/validation. JS readiness percentage not newly measured.

## 2026-10-20 - CI: wait for native hyperlink navigation through intermediate reflows

- Repair Windows native smoke driver sequencing after hover and pointer-state integration: reflow responses no longer count as a failed link navigation while the queued native click is still in flight.
- The resize smoke now waits for the target 320px viewport before checking text wrapping and clicking the resized image link; intermediate 800px frames are not failures.
- Bound link and resize smoke waits to 10 seconds so actual missed navigation is reported as a timeout instead of either a false early failure or a hung GitHub job.
- Add a regression unit test for smoke completion gating; retain full image hyperlink and resize smoke checks in CI rather than skipping them.

## 2026-10-20 - Follow-up: preserve pending WM_SIZE during active layout

- The resize CI failure also exposed a production event-loss bug: while an engine command was active, the native event queue silently discarded `NavigationEvent::Resize`. Queue and deduplicate resize requests, then replay against the current viewport when the worker is free.
- Make the native resize smoke explicitly submit its wide request and immediately shrink the real Win32 client area to 320px. This deterministically tests stale-viewport discard, text rewrap and image hyperlink navigation instead of depending on the 120ms WM_SIZE debounce timing.
- Drain pending native events only when no new render command has already been scheduled. Added a regression test for coalesced busy resize events.

## 2026-10-20 - P0 live HTML text selection APIs and Unicode-native editor bridge

- Added first-party DOM selectionStart/selectionEnd/selectionDirection and setSelectionRange() for editable text/search/tel/url/password input and textarea. JS indices are UTF-16 code units, with constrained indices and no external JS engine.
- Original native TextEditor maps UTF-16 offsets to safe Rust scalar positions (rounding incomplete surrogate pairs down), and maps native selection back to UTF-16 after editing. Engine synchronizes native and script selections before edits, input handlers and original paint.
- Added a real HTML+JS/native regression selecting an emoji at offsets 1..3 in backward direction and replacing it, checking input listener observes the new collapsed UTF-16 caret; scalar boundary unit coverage also added.
- Retained clear P0 limitations: no visual selection highlight/click-to-caret, clipboard, IME, setRangeText or comprehensive web selection conformance. Full independent browser/JS readiness not remeasured.

## 2026-10-20 - P0 native click-to-caret for first-party HTML forms

- Engine::click_at converts the original input/textarea hit rectangle and CSS font-size into nearest Unicode scalar caret position with op_layout's glyph measurer. The bounded prefix search handles password mask glyphs and explicit newline rows in textarea, retaining original scrollbar/pointer eligibility ordering.
- Script-visible UTF-16 selectionStart/selectionEnd are synchronized before focus/click handlers. Clicking an already-focused control repaints when the caret changes; subsequent keyboard text inserts at that position.
- Added real DOM engine tests for clicks at start of an emoji-bearing input, JS observing the click selection, Unicode insertion and second-row textarea insertion. Added scalar-safe positioning unit tests. Existing append-only mouse test uses click at field end.
- Full Rust workspace tests, formatting and strict Clippy passed. Known limits: provisional inline control geometry, no accurate wrapped/bidi/shaped glyph mapping, drag selection/highlighting, clipboard, IME, full forms or global browser compatibility claims.

## 2026-10-20 - P0 draw native/JavaScript HTML text selections

- Added original forms::selection_fragments to measure scalar-indexed selected glyph ranges line by line; masked passwords use bullet glyphs, textarea selections split on explicit newline and stay within first-party approximate line-height.
- PreparedDocument::render now emits clipped blue selection fill plus white selected text over original control glyphs, and hides the insertion caret while the range is active. Source DOM/JS UTF-16 selection positions remain authoritative, not a Win32 EDIT control.
- Added Unicode and multiline geometry units, real DOM tests selecting emoji via setSelectionRange, checking paint commands and selection removal after typing, and a two-row textarea selection check.
- Observed that minimal input-only/script-only pages may render no hit regions in the current layout. Integration tests cover ordinary body content; this separate inline layout deficiency is not resolved here. Still missing drag selection, exact shaping/wrapping/bidi, clipboard and IME.

## 2026-10-21 - P0 fix disappearing standalone editable HTML controls

- Root cause: original CSS self-collapsing ancestor fast path treated input/textarea as recursively empty because their displayed value is generated internally and does not appear as ordinary DOM child text. When the input was the body's only visible content, the entire body was collapsed before form inline glyph generation ran.
- In original op_layout::flow, treat paintable text/search/email/url/tel/password/number input and textarea as nonempty for margin collapse. Keep hidden and unsupported nonpainted controls excluded; ordinary empty-block collapse is unchanged.
- Added layout regressions for input-only + script, nested inline/block input, textarea-only and hidden-only controls. New original engine regression clicks and inserts Unicode into a standalone input; removed the artificial neighboring paragraphs from JS-selected emoji and multiline textarea paint tests. All focused tests passed.
- Existing first-party form rendering remains simplified: no full replaced-element sizing, soft-wrapped textarea selection, drag selection, clipboard, IME or exact bidi/glyph shaping.

## 2026-10-22 - P0 native captured mouse drag selects HTML form text

- Win32 now sends PointerMove during mouse capture even outside the viewport; the original browser worker coalesces busy pointer moves while preserving press and release order.
- Engine records a scalar anchor on pointer-down using the same font-measured click-to-caret mapping, extends it across Unicode text and explicit textarea rows, and synchronizes live JS UTF-16 selectionStart/End/Direction. Original clipped highlight rendering updates during dragging, with existing password bullet measurements.
- Releasing a genuine selection drag does not dispatch a spurious click or link activation. Stationary clicks, scrollbar capture and pointer cancellation preserve prior behavior.
- Regression tests cover forward/backward emoji dragging, multiline textarea edits, no click handler activation, native off-page pointer capture and busy move ordering. Remaining limitations: exact form geometry, soft-wrapped textarea, bidi/grapheme shaping, clipboard, IME and scroll-drag.

## 2026-10-23 - P0 native Unicode clipboard for first-party form fields

- Added bounded Windows CF_UNICODETEXT read/write with a live OPBrowser HWND clipboard owner, moveable global memory and correctly normalized UTF-16 CRLF text. Pure encode/decode regressions reject embedded NUL, invalid surrogates and missing terminators; platform tests do not disturb the user's clipboard.
- Browser Ctrl+C/X/V dispatches a trusted, cancelable original JS keydown before default clipboard action. Original field selection is mapped from JS UTF-16 units to Unicode scalar ranges, excluding password text and disabling cut on readonly controls.
- Cut only removes a noncollapsed selection after successful OS clipboard write. Paste normalizes textarea newlines and strips CR/LF from single-line input. Existing original beforeinput cancelation, DOM attribute updates, input events, JS selection synchronization and native repaint remain the single edit pipeline.
- Added real engine regressions for selected emoji clipboard text, Unicode cut/paste and DOM events, multiline textarea replacement, readonly/password restrictions and keydown.preventDefault; updated forms demo, code graph, roadmap and wiki. ClipboardEvent APIs, IME, undo, exact wrapped text and real OS clipboard roundtrip tests remain future work.

## 2026-10-23 - P0 HTML form size, cols and rows layout hints

- Original op_layout::flow now honors positive, bounded HTML input size (default 20), textarea cols (default 20) and textarea rows (default 2). Values outside supported sizes cannot allocate unbounded runs.
- The temporary first-party glyph layout pads every explicit textarea row independently instead of appending its entire width after the last row. Only missing rows are created to reach the requested minimum, eliminating the previous unconditional phantom extra row.
- Added original layout tests for true DOM control click-region widths, row-dependent layout heights, swapped unequal rows and capped extreme numeric hints. Updated the form HTML demo with observable sizing attributes.
- Full Rust workspace tests, strict Clippy and native forms smoke passed. This is an incremental inline sizing pass: actual CSS replaced-element fixed widths/heights, text clipping, soft wrapping, caret-driven scrolling and bidi/shaping remain unsupported.

## 2026-10-24 - P0 native form undo/redo with bounded Unicode edit history

- Added original forms::EditorSnapshot and bounded 32-edit native TextEditor undo/redo stacks with value, scalar caret and selection anchor. Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z now route through existing trusted, cancelable keydown and beforeinput/input pipeline, syncing DOM value and JS UTF-16 selection before native repaint.
- Native text input, deletion and clipboard editing preserve reversible snapshots; new edits clear redo. Programmatic author JavaScript value changes invalidate stale history instead of allowing undo to clobber newer DOM state. Current scope is a single currently focused editor; focus changes start a fresh history, and no grouped typing or complete InputEvent history metadata is claimed.
- Found and fixed a page-transition bug during canceled keydown regression tests: Ctrl/canceled keydown could leave suppress_text_input armed across a new document and drop its first native WM_CHAR. Both set_html_page and loaded-document installation now reset key suppression flags.
- Added Unicode backward-selection editor unit coverage, 32-step bound and redo invalidation, real HTML/JS Ctrl+Z/Y/Shift+Z and input/selection events, prevented keydown and script-value mutation regression. Updated plan, code graph, vertical slice, wiki and the manual form demo. Accurate CSS replaced-element geometry, wrapped/scrollable textarea, IME and browser-wide compatibility remain open.

## 2026-10-24 - P0 atomic CSS-sized HTML single-line input boxes

- Replaced the synthetic nonbreaking-space inline padding for supported one-line input types with original op_layout::flow::Context::text_input_atomic. It honors bounded intrinsic HTML size, author CSS width/height/min/max and content-/border-box dimensions; a Unicode-safe measured visible prefix is clipped to fixed content width without truncating the actual DOM/JavaScript value.
- Extended original InlineAtomic with optional source NodeId: op_layout::inline::Lines now emits a single whole-content-box ClickRegion, even for empty fields. CSS inline ancestor styling and positioned fragments remain in the existing compositor, and a source-owned CSS fragment border/background now follows atomic input height rather than the unrelated line's font metrics.
- Real DOM and layout regressions cover exact CSS dimensions, min/max, styled padding+border, long emoji/CJK input without wider layout, empty click targets, inline siblings, password bullet masking and click near a blank field's far edge followed by Unicode input/JS input listener update.
- Full workspace test suite, cargo fmt, strict all-target Clippy and Win32 native startup smoke passed. Generated code intelligence was refreshed. Textarea remains provisional; native horizontal caret-follow scrolling, accurate shaped text/selection offsets around author padding and cross-platform pixel-level control conformance are not yet implemented.

## 2026-10-24 - P0 horizontal caret-follow viewport in first-party input controls

- Added a scalar-based visible-start index to op_engine::forms::TextEditor and bounded Unicode/password bullet measurement in reveal_input_caret. Typing, Home/End, arrows, JS selection and native Undo/Redo can move the input viewport without mutating the DOM value; external script value changes reset stale viewport state.
- Introduced source-compatible op_layout::layout_document_with_form_scrolling and a FormLayoutState tuple. First-party flow contexts receive native input visible starts independently of CSS scrollLeft; their single-line input atom paints a fitting suffix from a Unicode boundary and keeps the original fixed hit rectangle.
- Engine::PreparedDocument::render measures the actual CSS-sized field first and recomputes layout only when the focused caret requires a different visible start. Native caret and selection overlays subtract the omitted Unicode prefix's measured advance, while text_caret_at adds it back when mapping mouse clicks to the real DOM control.
- Added editor unit tests covering emoji/CJK/password scrolling, focus layout integration and real mouse clicks, Home/End, native Unicode insert and full DOM value retention. Existing full Rust workspace, strict Clippy, formatting and Win32 smoke remain green. Limitations: scalar, not grapheme-based stops; approximate font/shaping and CSS padding, no IME or textarea internal scrolling yet.

## 2026-10-24 - P0 atomic textarea geometry and explicit-row viewport

- Replaced textarea synthetic NBSP columns and page-level hard line breaks with Context::textarea_atomic. A real first-party multiline box resolves bounded cols/rows and CSS width/height/min/max and box sizing. The full NodeId hit area stays fixed; only Unicode-scalar-safe, measured explicit newline rows inside its height are sent to the original display list.
- Reused the existing page-owned form visible-start map for first visible textarea row (single-line input entries still mean Unicode scalar positions). TextEditor caret in a native textarea uses forms::reveal_textarea_row to keep the explicit logical row visible, triggering one reflow only when the row origin changes. Mouse hit-to-caret adds the hidden row offset; native selection highlights and caret painting subtract it. Original DOM/JavaScript value, UTF-16 selection, input events, clipboard and edit history remain untruncated.
- Added original layout/DOM regressions covering fixed rows and CSS sizes, long emoji/CJK lines, fixed inline flow and one hit region, caret-follow viewport, click into shifted logical rows and Unicode insertion. Updated manual textarea form demo, plan, code graph, vertical slice and wiki.
- Remaining work: shared *visual* line model for CSS soft-wrap + caret/selection across wrapped lines; vertical wheel/drag scrollbars, exact CSS padding/clip and bidi/grapheme shaping. Do not claim these are implemented.

## 2026-10-24 - P0 shared textarea measured visual-line soft wrapping

- Added original op_layout::TextareaVisualLine Unicode scalar start/end descriptors and textarea_visual_lines: bounded to 4096 chars, measured binary search over glyph prefixes, explicit hard breaks and visual soft wraps with internal-space preference; empty/terminal newline and narrower-than-one-glyph boxes have deterministic ranges. A single visual-line model replaces the prior textarea-only explicit newline split inside Context::textarea_atomic.
- Reused native TextEditor.scroll_start as the textarea's first visible *visual* row, rather than newline row. Original PreparedDocument::render and forms::reveal_textarea_row compute caret-follow scrolling from the same source scalar boundary map and CSS-sized width; original text painting, caret x/y and mouse position use those same visual rows.
- Introduced first-party wrapped_textarea_caret_at_point, textarea_caret_row and wrapped_textarea_selection_fragments for Unicode-safe mouse clicks, drag and cross-line highlighted selection; raw DOM values, native Undo/Redo/clipboard, JS UTF-16 selection and event paths retain original values.
- Added deterministic layout tests for emoji/CJK, space-preferred wrapping, empty rows/newline, zero-width corner and integration tests for native click on a scrolled soft wrap, Unicode insertion and JS highlighted selection across visual lines. Updated plan, code graph, vertical slice, generated code intelligence, Wiki and HTML demo. Entire Rust workspace, strict Clippy and Win32 smoke pass.
- Remaining: standards-complete grapheme/BiDi/shaping, font-weight-sensitive wrap consistency, partial-glyph clipping, scrollbar/wheel user interactions, vertical key navigation, CSS author padding exactness and IME. No external site compatibility results have been remeasured.

## 2026-10-24 - P0 wheel and track scrollbar for first-party textarea

- Reused the existing Win32 wheel/NavigationEvent::Scroll/Engine::scroll_at path to prioritize the textarea hit node under the pointer. New native forms::textarea_wheel_row computes bounded visual-row movement, returning None when already at either edge so CSS overflow/page scroll keeps receiving unconsumed events.
- Added PreparedDocument::textarea_scroll_starts to retain per-control viewport state through blur and repaint; focused TextEditor.manual_scroll_caret preserves manually scrolled views without changing caret/anchor. Native edits and changed script-controlled selections/values resume caret-follow. The first-party form layout takes merged offsets, not DOM scrollTop; shortened values clamp stale visual starts.
- Added forms::TextareaScrollbar geometry with a proportional thumb, native PaintCommand::FillRect track/thumb overlay, and click precedence in Engine::click_at. Track clicks jump to a bounded visual row without firing the textarea's JS click listeners. No Windows EDIT/WebView or external browser renderer involved.
- Added unit and real Engine/DOM tests for focused/unfocused wheel, edge chaining, Unicode insertion restoring caret visibility, scroll state, thumb geometry, track-click JS event suppression and source-shrink clamping. Existing full workspace, strict Clippy and Win32 smoke pass.
- Still incomplete: draggable thumb/captured drag, touch gestures, precise CSS padding/partial glyph clipping, visual-row Up/Down keyboard navigation, IME/grapheme/BiDi typography.

## 2026-10-26 - P0 real-site baseline and JS failure-directed correction

- Ran all 20 anonymous public URLs through the original native Release probe (1280x720, 1300ms settle, 23s timeout) under ignored `artifacts/live_web/all-before-2026-10-26/`. No page certified functional; Reddit/TikTok/X blank, YouTube/Twitch no text, Discord timed out.
- Opt-in bounded failure context on Pikabu isolated unsupported function default initializer (`attrs = {}`) in `loadAsyncScript` and unavailable array `includes` method.
- First-party JS parser lowers supported identifier defaults to per-invocation undefined-argument guards; original VM implements array includes with SameValueZero NaN, holes, and fromIndex. Unit tests cover effects, null, ordering, arrays and bounds. Missing: destructuring/arrow defaults, exact default-parameter Function.length and generic array-like includes.
- Focused Release Pikabu rechecks: 5 executed / 11 failed initial scripts before, 6/10 after default parameters, 7/9 after array includes. Site remains `rendered_with_js_errors` with object spread, array destructuring, null DOM append, missing globals and visual/layout failures. No changed-site screenshot or timing claims.
- Cargo formatting, strict workspace Clippy, native Win32 startup smoke and workspace tests on final rerun pass; generated code intelligence refreshed and checked. The pre-existing `interval_self_cancel_runs_twice_without_orphaned_tasks` flake failed once on initial full test run, then passed alone and in full rerun. Root cause unresolved. Roadmap, code graph/slice, real web baseline and Wiki updated.


## 2026-10-26 - P0 follow Pikabu syntax and callable failures through original JS

- Fresh Pikabu original-Release baseline under `artifacts/live_web/pikabu-before-spread-2026-10-26/` was 7 executed / 9 failed initial JS scripts. Opt-in bounded context showed object spread syntax and a `for(var[t,o,n]=...)` array destructuring declaration.
- Added original `...` token, object Spread syntax and own enumerable property copying for object/string/array sources, including enumerable symbols and accessors. A deliberately bounded plain array identifier/hole declaration pattern supports variable and classic for initializers via new `DeclareArray` VM instruction. General iterable/nested/default/rest patterns and exact spread copy timing remain unsupported.
- Focused Pikabu Release changed to 8 executed / 8 failed, removing both measured parser Syntax errors. `window.self` binding moved the next error from missing `self` to `bind`, first-party Function.prototype.bind with GC-traced bound target/receiver/leading arguments moved it to `forEach`, and owned Array.prototype.forEach callback/thisArg/array/index support moved it to null/undefined indexOf access. Site still rendered_with_js_errors (8/8), not a visual compatibility pass.
- VM regressions cover spread property override/non-enumerability, getters, symbols, sparse array destructuring, for-variable patterns and initializer evaluation once; bound callback/constructor forwarding and GC preservation; forEach sparse slots, fixed original length, thisArg, callback return and errors. No ready-made engine added.
- Enlarged native callback dispatch stack caused a reproducible Windows stack overflow in `calling_non_functions_and_excessive_recursion_fail_cleanly` at former depth 64. Reduced default JS call-depth limit to 32; isolated recursion and complete workspace pass. This narrows recursion support. Formatting, Clippy, native smoke and code intelligence checked.
- Five-site regression `artifacts/live_web/five-after-spread-bind-2026-10-26/` retained Google/DeviantArt partial JS-error pages, YouTube no text, Reddit blank, Pikabu partial JS errors. Dynamic remote-site pixels/latency are not comparable conformance oracles.


## 2026-10-26 - P0 real Pikabu DOM head, append and JS cookie chain

- Fresh original Release Pikabu started 8 executed / 8 failed initial scripts, with nullish appendChild/append/indexOf and undefined s diagnostics. Confirmed missing real document.head while document.body/documentElement already worked.
- Wired parser-built HTML head identity from op_engine sync_dom_tree into JsRuntime::set_dom_head_node; native parser/DOM integration regression passes and Pikabu advances to 9 executed / 7 failed. Implemented Element.append(...nodesOrStrings) using actual DomCreateTextNode/AppendChild operations in source order with safe type and mutation budgets; native mixed node/text test passes, Pikabu advances to 10/6.
- Enabled opt-in, bounded, sanitized nullish-property/call name breadcrumbs, explicitly not causal proof; real Pikabu last nullish property was cookie before failing indexOf. First-party HTTP intentionally strips Set-Cookie and never sends Cookie, so added an initially empty document.cookie plus bounded, page-local JS name/value writes rather than claiming persistent network cookies. Native read/write regression passes; Pikabu 10/6 now proceeds to Date is not defined, then five undefined s errors.
- Remaining work: standards-shaped Date implementation, investigate the upstream cause of s errors, supported modules/script load ceilings, proper network-cookie transport if authorized, and visual DOM/layout acceptance. None of the sites is certified usable; cookie domain/path/expiry/security and persistent storage are not implemented.


## 2026-10-26 - Pikabu Date constructor, millisecond setters and Array/String.concat

- Native Release Pikabu was 10 executed / 6 failed JS scripts, first error `Date is not defined` before this stage. Implemented OPBrowser's own Rust Gregorian date arithmetic in `crates/op_js/src/date.rs`: TimeClip, ISO date parsing with supported offsets, ISO rendering, pre-1970 values, leap years and UTC component operations.
- Wired `Date` global, `Date.now/parse/UTC`, Date object constructor storing epoch in GC-traced boxed values, `getTime`, `valueOf`, UTC getters, `toISOString`, `toUTCString`; targeted original VM tests validated real epoch, invalid dates, Date instanceof, UTC offsets, constructors, invalid receivers, plus independent calendar roundtrips.
- Native Pikabu `artifacts/live_web/pikabu-date-after-2026-10-26/` progressed to `setMilliseconds`, implemented setter with UTC epoch normalization, then native `artifacts/live_web/pikabu-date-setter-after-2026-10-26/` progressed to missing `concat`. Added original sparse array copying `Array.prototype.concat` with 4096-slot bound and `String.prototype.concat` with 64 KiB output cap. Native `artifacts/live_web/pikabu-date-concat-after-2026-10-26/` progressed to missing `XMLHttpRequest`; five downstream undefined s errors persist and 10/6 counters have not improved.
- `artifacts/live_web/five-after-date-concat-2026-10-26/` retained failures for Google, YouTube, Reddit, Pikabu and DeviantArt; no site certified visually functional. `cargo fmt`, strict Clippy, full workspace tests and Win32 smoke all passed. No Chromium/WebView/third-party JS engines introduced.
- Date local timezone and legacy/local date parsing are not implemented: timezone-free and multi-argument values currently use UTC, local setters are UTC approximations. Array.concat lacks generic array-like/species support. XMLHttpRequest requires genuine first-party op_net/DOM lifecycle integration and must not be replaced with a no-op constructor.


## 2026-10-26 - Pikabu 16/0 XHR, global Window, DOM parentElement and postMessage

- Original Release Pikabu began this slice with 10 executed / 6 failed scripts; first blocker `XMLHttpRequest is not defined`. Added `crates/op_js/src/xhr.js`, installed with original VM host and delegated native same-origin GET through the existing opFetchText -> page worker -> op_net -> JS callback chain. Supports real response status/text/headers/URL, readyState, validated GET headers and basic events; non-GET/sync/body/credentials/timeout explicitly unsupported. VM tests cover completed HTTP metadata, GC-traced callback closures, blocked methods and abort stale callback suppression. New Windows engine integration test uses actual native HTTP 404 response and verifies its custom header/body/status in page text paint.
- Pikabu moved to 11 executed / 5 failed; all five failures were `s is not defined`. Added opt-in bounded token-context candidates to Reference diagnostics (3 snippets max, no full third-party scripts, explicitly not exact bytecode call site). It revealed `window.s = document.createElement('script'); s.type = ...`. Updated first-party classic global environment lookup to honor new Window properties and synchronize top-level var updates in both directions without exposing let/const global lexicals; tests cover shadowing and Window aliases.
- Remaining Pikabu failures moved to null `parentElement` (11/5); native existing/staged parsed-node parentElement accessor brought Pikabu to 12/4; new DOM integration test covers real and created node ancestry.
- Added `crates/op_js/src/window_message.js`: original page-owned `setTimeout`/Event queue for same-window postMessage with sender-origin checks and bounded JSON-safe clone, top-level parent/top self aliases and default omitted targetOrigin `/`. An initial two-argument-only variant surfaced four Pikabu TypeErrors; actual modern single-argument semantics corrected them. Native Release Pikabu `artifacts/live_web/pikabu-message-default-after-2026-10-26/` reached **16 executed / 0 failed / 18 skipped** (rendered_unverified, not a visual acceptance result). Last five-site Release rerun `artifacts/live_web/five-after-xhr-globals-message-2026-10-26/` confirmed no change to other sites' broad failure categories.
- Conservative MAX_SCRIPTS=24 canary produced 17 executed / 7 failed / 10 skipped. Seven new failures are external_script_url_resolution_failed, consistent with op_net::scripts deliberate same-origin enforcement; reverted to 16 pending browser security/adblock origin policy. No counts were hidden or reported as successful, and all 18 skipped scripts remain unverified.
- Fixed GC high-water expectation from <1000 to <1100 after one additional intrinsic slot in the updated host, while retaining >0 automatic GC checks and the 1400-temporary-object recycling test. Full workspace tests, strict Clippy, fmt, native Win32 smoke and code intelligence verification passed. XHR is not full standards semantics; postMessage does not support real frames/structured clone, and cross-origin external scripts, unsupported types, text rendering and visual fidelity still require work.

## 2026-10-26 - 20-site native regression and globalThis/console blockers

- Original Release 20-site baseline at ignored `artifacts/live_web/all-regression-next-2026-10-26/`: 3 rendered_unverified, 10 rendered_with_js_errors, 7 empty/textless/navigation-error/timeout. Notion explicitly reported missing globalThis and MDN missing console.
- Added shadowable globalThis as a first-party Window property in `op_js::JsRuntime::default`, reusing classic Window global-identifier lookup; a real VM test proves window/self/document identity, property forwarding and local parameter shadowing. Notion focused Release improved from 2 executed/6 failed to 3/5 initial scripts.
- Added original Rust JS console.log/info/warn/error/debug builtins and a bounded, page-local diagnostic log queue (64 entries, each 2048 UTF-8 bytes), host-drainable without writing raw third-party content to stderr. Native tests cover method callable semantics, constructor rejection, order, exact values, queue truncation and drain behavior.
- Native Release post-change at `artifacts/live_web/all-console-global-after-2026-10-26/`: 4 rendered_unverified (MDN now included), 9 rendered_with_js_errors, 7 unchanged no-content/navigation/timeout outcomes. MDN's missing-console error cleared; Pikabu remained 16 scripts executed/0 failed/18 skipped. The changed page responses are not pixel-fidelity benchmarks or complete website passes.
- Full `cargo fmt --all -- --check`, strict workspace Clippy, workspace tests and native Win32 smoke passed. Release browser and live-site diagnostic were rebuilt. Still blocked: Google eval/lookahead, Notion unsupported syntax, YouTube/Twitch textless, Reddit/TikTok/X blank, Discord timeout and strict script trust/type limits. No external browser engine or telemetry was added.

## 2026-10-26 - Native YouTube DOM interface prototype and CustomEvent follow-up

- Original Release before this change `artifacts/live_web/youtube-reddit-trace-2026-10-26/`: YouTube 13 executed/3 failed/27 skipped initial scripts; diagnostic errors reference absent performance.timing.responseStart, Element.prototype and CustomEvent.prototype. Reddit had 0 parsed body-text characters, 0 body-text nodes, 0 images and 1 initial script without JS error, producing 1 white paint command. Network content cause is not established.
- Added first-party Event.prototype, Element.prototype inheriting EventTarget.prototype, and CustomEvent.prototype inheriting Event.prototype. Actual parsed DOM elements use Element.prototype; direct Element construction is rejected. new CustomEvent creates a real dispatchable native Event, carries detail and bubbles/cancelable/composed, and supports existing preventDefault/cancelation handlers. Calling CustomEvent without new errors. No fabricated DOM elements or third-party engines.
- Added regression verifying DOM element instanceof/constructor/prototype chain, native Event and CustomEvent instances, custom detail, real listener event delivery and preventDefault, and construction rejection. Full cargo fmt, strict Clippy, cargo test --workspace, and Win32 startup smoke green.
- Opt-in post-fix Release `artifacts/live_web/youtube-element-custom-event-2026-10-26/` moved YouTube's missing Element prototype error to a non-callable canvas getContext while retaining responseStart and another prototype error. Still 13 executed/3 failed/27 skipped, with no visible text. Reddit remained blank with no parsed body text. The complete 20-site Release recheck `artifacts/live_web/all-dom-interface-after-2026-10-26/` retained 4 rendered_unverified, 9 rendered_with_js_errors, 7 blank/textless/navigation/timeout. This is measured block progression, not a visual pass. Next: genuine native CanvasRenderingContext2D and navigation timing, module/third-party script policy and HTML/body-content fidelity.

## 2026-10-26 - First-party Canvas 2D pixels and true native repaint

- Implemented bounded Canvas 2D surface in the original op_js VM, with per-node stable getContext('2d'), named/hex fillStyle, fillRect, clearRect, reflected width/height, canvas resizing and rejection of oversized pixel allocations. At most 8 retained contexts; max 1024 per axis, max 262144 pixels per surface. Premultiplied BGRA pixels are page-local and copied into validated op_image RasterImage, native op_layout replaced-image canvas branch, and normal op_paint commands. Native idle/timer tick triggers repaint for canvas dirty even with zero DOM mutations; GC traces contexts through DOM owner edges.
- Verified VM exact BGRA fills/transparent clears, same context identity, invalid receiver/type, dimension reset/rejection, engine actual canvas Image display-list geometry/pixels and timer-only redraw. Workspace Rust tests, strict Clippy and native Win32 smoke passed; Release binaries rebuilt. Canvas paths, text, drawImage, image data, transforms and many CSS fill styles are not implemented. This is first-party raster work, not a WebView.
- Release YouTube opt-in `artifacts/live_web/youtube-canvas-2d-after-2026-10-26/`: getContext error advanced to non-callable member map, while still 13 initial executed/3 failed/27 skipped and no text; other TypeErrors include responseStart and missing prototype. Reddit still has no body text. Full 20-site `artifacts/live_web/all-canvas-2d-after-2026-10-26/` had 3 rendered_unverified, 8 JS-error renders and 9 other outcomes only because Pikabu had navigation receive timeout OS error 12002 at ~12 seconds, replicated in `artifacts/live_web/pikabu-canvas-retry-2026-10-26/`. Current Pikabu JS frontier is unknown, not demonstrated regressed. Other site categories remained as prior.
- Historic aggregation correction (prior log entries are append-only): source-of-truth JSON counts were 3/9/8 before globalThis/console and 4/8/8 after those fixes and after DOM interface work, NOT the previously written 3/10/7 and 4/9/7. Full fidelity for any site remains unverified.



## 2026-10-30 - Native Array.prototype.map/filter from YouTube JS diagnostics

- Implemented first-party Array.prototype.map/filter through the original bounded VM: callable callback, optional thisArg, value/index/source arguments, sparse own-index visitation with fixed initial length, throw propagation and fresh array output (map retains holes; filter compacts). Generic array-likes, inherited numeric properties, species and proxies remain unsupported; max array length 4096.
- Regressions verify sparse slots, truthiness, callback context and identity, source mutation, non-callable callbacks and non-constructibility. Original Release live-site tests use the native renderer only.
- YouTube contextual diagnostics advanced from missing map to filter and then sort; 13 executed / 3 failed / 27 skipped and zero text primitives persist, alongside performance.timing.responseStart and a missing prototype. Artifacts: youtube-map-context-2026-10-30 and youtube-array-map-filter-2026-10-30. Next: first-party stable sort, genuine timing properties, module policy and DOM content fidelity.


## 2026-11-14 - Stable native Array.prototype.sort

- Added bounded stable merge sort for own-array elements, preserving holes after undefined values, returning the original array, dispatching comparators in the VM and propagating throws. Default comparisons use UTF-16 string units.
- Regression coverage checks lexical and numeric ordering, stability, sparse arrays, NaN comparator results and invalid calls. Generic receivers, inherited indexes, full descriptors and object coercion remain incomplete; live-site effects have not been measured.

## 2026-11-14 - YouTube sort follow-up probe

- Built the native Release live-site probe after the Array.sort change and attempted a focused YouTube run with opt-in bounded diagnostics. Navigation failed before page load with WinHTTP error 12007 (name resolution), so no conclusion about sort or current site rendering can be drawn. Local ignored artifacts: `artifacts/live_web/youtube-sort-2026-11-14/`.
- Navigation timing investigation: `performance.now()` currently uses a runtime-creation origin, while the document loader does not carry network timing into the parser or JS runtime. Accurate navigation timing requires instrumentation and propagation across those layers; a receive-headers timestamp alone is not proof of the first response byte.

## 2026-11-14 - Document-load performance origin

- Captured paired monotonic and wall clocks before source loading and propagated them through parser script setup to the original JS VM. Loaded-page `performance.now()` now includes fetch time; `timeOrigin` identifies the same load boundary and reload starts a new clock. In-memory page clocks remain VM-relative.
- A delayed loopback HTTP response verifies fetch latency and fresh reload origin end to end. `performance.timing.responseStart` remains unavailable: WinHTTP documented receive notifications do not establish the exact first-response-byte instant. No live-site result is claimed.

## 2026-11-14 - Flex row cross-axis alignment

- Added CSS cascade for align-items/align-self and row flex cross-axis start/end/center/stretch with auto margins. Auto-height stretch reflows original item content and paint at its assigned cross size while preserving its grown/shrunk width; margins, padding, border-box and height limits are applied.
- Verified CSS inheritance/invalid values, wrapped line geometry, auto margins, min/max-sensitive box sizing and native GDI pixel output. Baselines, align-content, cross-size distribution for wrapped lines, flex column/order and full min-content sizing remain incomplete. No real-site visual pass is claimed.

## 2026-11-14 - Wrapped flex align-content

- Implemented CSS align-content cascade and cross-axis line distribution for definite-height wrapped row flex containers, including gaps, start/end/center, space-between/around/evenly, stretch and overflow fallbacks. Flexing widths now precedes cross-size measurement; stretched lines feed item stretch reflow.
- Tested CSS global values, seven placements, negative free space and native Windows pixels. Baseline alignment, wrap-reverse, vertical writing modes, min/max-height-only cross sizing, flex column/order and full min-content sizing remain incomplete; no real-site visual acceptance is claimed.

## 2026-11-14 - Reverse flex row wrapping

- Added flex-wrap:wrap-reverse for row flex layouts, preserving main-axis item order while reversing cross-axis line progression. Distinguished flex-relative and writing-mode start/end and accounted for physical auto margins during reversed placement.
- Verified CSS cascade, definite/natural container heights, line and item alignment, margins and Windows GDI pixels. Vertical writing modes, column direction, baseline alignment and full Flexbox conformance remain incomplete; real-site visual compatibility is unverified.

## 2026-11-14 - Stable flex item ordering

- Implemented non-inherited integer CSS order and stable row flex item sorting before line construction. Equal values retain flattened tree order, anonymous text uses zero, and the DOM remains unchanged.
- Verified invalid and global CSS values, negative and equal order, wrapping, anonymous text, JS-visible DOM child order and native Windows pixel positions. Positioned stacking-context ordering, column flex and full flex sizing remain incomplete; no real-site visual acceptance is claimed.

## 2026-11-14 - Flex row direction and RTL

- Added row-reverse and RTL-aware main-axis placement, preserving item ordering, wrapping and justification. Distinguished flex-relative, inline start/end and physical left/right justify-content values.
- CSS cascade, RTL/reverse combinations, ordered wrapped geometry and native Windows pixels are tested. Flex columns, main-axis auto margins, baseline alignment, vertical writing modes and full flex sizing remain incomplete; no real-site visual acceptance is claimed.

## 2026-11-14 - Flex row main-axis auto margins

- Treat flex item horizontal auto margins as zero throughout sizing/reflow, then divide positive free space among them independently per line, before justification. Physical sides work with RTL and row-reverse.
- Verified multiple auto margins, flex-grow, overflow, wrapped rows and native GDI pixels. Flex columns and full flex sizing remain incomplete; real-site rendering is unverified.

## 2026-12-12 - Vertical flex layout and gap longhands

- Added `column` and `column-reverse` to the CSS cascade and shared the row sizing and placement code across both main axes. This lets a column stack items by height, wrap into adjacent columns and keep text measurements tied to physical width.
- Resolved `row-gap` and `column-gap` independently against `gap` after font sizing. Accounted for explicit child widths and border-box padding when estimating nested and inline flex widths.
- Added 13 CSS, layout and native pixel tests plus [an offline example](../examples/css/flex-columns.html). Verified formatting, strict Clippy, 1,084 workspace tests, startup and example smoke runs, and the original GDI output. An initial 4 ms interval check failed once, then passed in isolation and on two full runs. No timer changes were made.
- Full intrinsic sizing, percentage gaps, baseline alignment and vertical writing modes remain open. No live-site compatibility claim.

## 2026-12-12 - First and last flex row baselines

- Implemented `baseline`, `first baseline` and `last baseline` for flex item alignment. Store first and last in-flow line coordinates so rows can align text after reflow, reserve the full group height and export placed baselines to their parents. Automatic cross margins opt out of the group.
- The [offline example](../examples/css/flex-baselines.html) exposed unwanted breaks in the day and time. Preferred flex widths now measure forced lines independently. Direct inline flex boxes contribute an atomic width, preserving the surrounding line even when their own text wraps.
- Added 13 tests across CSS, layout and Windows rendering. Verified 1,097 workspace tests, strict Clippy, formatting, startup, local example loading and repeated native bitmap output.
- Column alignment falls back to item edges. Complex intrinsic sizing, vertical writing, baseline content distribution and live-site verification remain open.

## 2026-12-12 - Percentage gaps and constrained flex heights

- Kept the two flex gaps as lengths or percentages in `FlexGap` until layout knows the content box. Resolved cyclic gaps to zero so a gap cannot enlarge its own basis.
- Shared the content height calculation across blocks and flex containers. A minimum wins over a conflicting maximum. Automatic heights can now constrain wrapping, growth, shrinkage, stretching and line distribution without supplying a percentage basis for descendants.
- Added nine regression tests including a padded Windows pixel case. Verified 1,106 workspace tests, strict Clippy, formatting, startup and both offline examples. Inspected the [column fixture](../examples/css/flex-columns.html) with the 28px row gap and 16px column gap.
- Automatic flex item minimums and full intrinsic sizing remain incomplete. Live pages were not evaluated.

## 2026-12-12 - Automatic flex item minimums

- Preserved the distinction between automatic and zero CSS minimum sizes. A flex row can now protect an unbroken word, and a column can use its existing block layout to protect several lines without laying the block out twice. Explicit zero and scrollable overflow still permit shrinking.
- Used the constrained size to form lines and retained the original flex basis for distributing space. Added 11 CSS, geometry and native rendering tests. The [local example](../examples/css/flex-minimums.html) kept the heading on one line and all three instructions inside their background.
- Verified formatting, strict Clippy, all 1,117 workspace tests on rerun, startup, four offline examples and the generated code index. The earlier run exposed a timing assumption in the interval cancellation test.
- Compared Release builds against `52756ca` on [four public sites](REAL_WEB_BASELINE.md). GitHub Explore and MDN produced identical pixels. Pikabu responses varied and Wikipedia timed out in both builds. No live rendering improvement was established.

## 2026-12-12 - Exercise interval cancellation after a delayed first paint

- The engine integration test assumed the first frame always finished within a 4ms interval. It failed in the workspace suite and in isolation when the first poll legitimately ran a callback.
- Check the initial paint, bound the reported wait against the interval and retain both callback results in the DOM. This verifies order and self-cancellation even when both callbacks run in one batch. The browser scheduler is unchanged.
- Ran 50 ordinary repetitions and 50 with the first poll delayed by 12ms in a temporary test harness. All passed. Formatting, strict Clippy, 1,117 workspace tests, startup and all four flex examples passed.

## 2026-12-12 - Screen conditions and responsive stylesheet activation

- Replaced the px-only media parser with a shared token evaluator. Added fractional and chained comparisons, typed calculation of length thresholds, grouped conditions and desktop features. A malformed condition cannot become active through negation.
- Retained potentially matching links and reevaluated media attributes on resize. Color profiles stay associated with their original sheet. Verified a single loopback CSS fetch, profile selection, cascade order and native pixel changes at 767, 768 and 767px.
- The [example](../examples/css/media-queries.html) uses a sized navigation row because nested flex intrinsic widths still omit some gaps. Verified formatting, strict Clippy, 1,133 workspace tests, startup, both offline smoke checks and generated code links.
- With unchanged loading limits the [public comparison](REAL_WEB_BASELINE.md) found zero unsupported media conditions in the processed sheets on GitHub Explore and MDN. Neither viewport changed. GitHub served additional navigation styles beyond the eight-request cutoff.

## 2026-12-12 - Retain late navigation styles within the existing text budget

- GitHub Explore served navigation rules in its seventeenth stylesheet. Tested 20-request limits with 4 MiB and 2 MiB. Both exposed the feed. Kept the 2 MiB budget and increased distinct attempts from 8 to 20. Rejected expanded text no longer exhausts the bytes needed for a later smaller sheet.
- Added tests for sheet 17 visibility, sheet 20 color, rejection of source 21, reuse of a cached source after the limit and a Windows-1252 expansion that would exceed the available space.
- Verified formatting, strict Clippy, 1,135 workspace tests, generated code links, startup and two offline pages. Built the Release browser and live probe. The [live report](REAL_WEB_BASELINE.md) records viewport changes, timing and peak process memory. Header spacing and visibility defects remain on both public pages.

## 2026-12-12 - Share resolved custom property maps

- A temporary stage probe isolated the GitHub memory increase to style computation. Only four of 1758 elements declared custom properties. Store resolved maps behind Arc and reuse them across unchanged branches and pseudo styles. Skip absent pseudo content while preserving default quotes.
- Added tests for allocation identity, nested overrides, inheritance keywords, frozen references, generated content and a wide sibling branch. Public accessors, cascade rules and resolution limits remain unchanged.
- Verified formatting, strict Clippy, 1137 workspace tests, startup, two local smoke checks and generated code links in an isolated snapshot. Three local image pairs matched. The [Release measurements](REAL_WEB_BASELINE.md) include controls and variable live responses.

## 2026-12-12 - Measure nested menus and respect hidden navigation

- Traced lost navigation spacing to wrapper boxes that only measured descendant text. Include child font metrics, edges and gaps in intrinsic flex widths. Reuse measured pairs within a pass and skip unchanged automatic cross-size stretches. Removed the fixed width from the responsive navigation fixture.
- Apply the HTML hidden default before the author cascade and protect hidden inputs. Native Tab, editing and clipboard access check the computed state. Share the bounded calculation parser between screen queries and physical offsets so a skip link can move offscreen and back on focus.
- Verified formatting, strict Clippy, 1151 workspace tests, generated code links, startup and three offline pages. Inspected both sides of the 768px breakpoint. The [Release comparison](REAL_WEB_BASELINE.md) shows separated labels on both sites and confirms that the hidden session notices disappeared. The keyboard transition was verified with a native local test.

## 2026-12-12 - Paint inline SVG icons and generated alpha masks

- MDN used a masked background for external links and an empty generated separator. GitHub supplied paths directly in HTML. Added a bounded native SVG path parser and scan converter for fills and strokes, plus SVG image transport and a restricted direct-path extractor. Matching inline geometry and colors reuse the same pixels under one page-wide work budget.
- Keep alternative content out of the visible line, resolve masks against the winning stylesheet and tint their alpha in layout. Preserve link targets and transparent space on failure. Include separators in flex sizing. Stop intrinsic measurement at the decoded SVG so a single path cannot collapse to one pixel.
- Added the offline Field notes example, redirected CSS and failure tests, paint and hit tests, and native pixel checks. Verified formatting, strict Clippy, 1176 workspace tests, startup, two local pages and native image smoke. The [Release comparison](REAL_WEB_BASELINE.md) records the eight corrected link decorations, the remaining MDN header layout issue and the changing GitHub feed.
- The extra native link check on generated-images.html timed out on both the new build and an isolated build of db1b8d0. Its image-only link had a painted URL but no DOM owner at the top edge. Keep node ownership with the image through final positioning and clipping. Added tests for activation through generated content, mask pointer events and clipped focus geometry. Repeated formatting, strict Clippy and all 1179 workspace tests. Native link checks reached the destination from text, ordinary images and generated images.

## 2026-12-12 - Place responsive navigation in CSS Grid

- The desktop MDN header stacked its logo above the menu and the compact button overlapped the breadcrumbs. Added bounded explicit grid columns, min-content and fractional sizing, integer repeat, fixed-minimum minmax, row placement, full-row spans, item alignment and gap distribution. Unsupported row and placement modes retain block flow.
- Kept clipping, scroll geometry and DOM targets aligned with the final row. An offline native link timeout exposed discarded click regions from nested flex items. Carry those targets across atomic formatting contexts and verify navigation after resizing. Empty grid cells now stretch independently of block margin collapse.
- Added the Shoreline fixture and coverage for mixed text and icons, RTL, order, sizing, clipping, inherited templates, invalid syntax, breakpoint pixels and navigation. Formatting, strict Clippy and 1199 workspace tests passed. Verified startup, image and link smoke checks, including the Release grid example. The [live report](REAL_WEB_BASELINE.md) covers five MDN widths and GitHub Explore.

## 2026-12-12 - Restore article feeds and clip collapsed filters

- Pikabu's floating columns extended beyond the measured height of a flex item. Give the item its own formatting context. Resolve explicit percentages against the containing block, accommodate half-pixel rounding and move a float down if the remaining width is insufficient.
- Habr served its base theme late in a list of small stylesheets. Allow 48 distinct requests across 64 eligible links, retain the existing unique text and time limits and cap duplicate copies separately. Carry overflow scopes, scrollports and hit ranges through atomic placement so the newly styled closed filters cannot cover articles.
- Verified formatting, strict Clippy, 1207 workspace tests and startup on an isolated source snapshot. The [live report](REAL_WEB_BASELINE.md) summarizes the screenshots inspected locally, the cost of the extra CSS and remaining gaps.

## 2026-12-12 - Expose measured document response times

- A YouTube script read an unavailable timing object. Record the final WinHTTP header and end-of-body observations, pass them to the parser and expose read-only epoch millisecond values with the existing navigation clock. Local pages keep zero response values. No request or script budgets changed.
- Tested the integer conversion, distinct HTTP delays, reload and local pages. A Windows test server inherited nonblocking mode and intermittently read before bytes arrived. Restore blocking mode on that accepted socket so the existing read timeout applies. Formatting, strict Clippy, 1209 workspace tests and startup passed on the isolated revision.
- The [public retest](REAL_WEB_BASELINE.md) improved YouTube from three script errors to two. The video placeholders remain empty. Reddit returned HTTP 403 before rendering on both URLs.

## 2026-12-12 - Render scoped search controls and keep keyboard panels inside the menu

- The parser moved template styles into the document head, leaking CSS and hiding the actual search control. Keep metadata inside templates, skip inert resource and script discovery and restrict static rendering to small open roots without slots or light children. Isolate selectors while preserving inherited variables.
- Added SVG circles alongside paths and reused the bounded stroke geometry. A resize test exposed a missing icon when a previously hidden host became visible. Use remaining inline artwork capacity for these alternate controls after visible icons.
- A keyboard probe showed the MDN HTML panel starting at its tab with a viewport-wide box. Carry absolute descendants out of temporary flex item coordinates and resolve their insets after placement. The new [field index](../examples/css/declarative-controls.html) exercises the keyboard path, pointer focus and a link after resizing. The probe accepts up to 16 optional Tab steps.
- Formatting, strict Clippy and 1223 workspace tests passed. Checked native startup, local page and image rendering, three link smoke cases and Release captures of the field index. The [live report](REAL_WEB_BASELINE.md) covers compact and desktop search icons and two keyboard states. The real search dialog remains unavailable.

## 2026-12-12 - Prioritize requested feed images and decode WebP

- Pikabu's first high-priority story image appeared after the request limit. Collect bounded references before fetching and apply stable high, normal and low priorities. Preserve the existing shared transfer, decode, time and request budgets.
- Four early image sources used WebP. Accept the image MIME type, validate the RIFF envelope and first chunk, then use the optional Microsoft WIC decoder for frame zero. Missing codec support retains alternate content.
- Formatting, strict Clippy, 1229 workspace tests and startup passed on the isolated revision. The [live report](REAL_WEB_BASELINE.md) distinguishes verified request order and codec results from the remaining missing artwork.

## 2026-12-12 - Advance client initialization through animation and mouse APIs

- Reproduced YouTube's two startup exceptions on a local replay. Added cancellable animation frames to the page worker, one shared timestamp per frame batch and untrusted synthetic MouseEvent dispatch. Added the array and function methods used by the same client path. Splicing checks the resulting size before shifting indexed slots.
- Tests cover frame ordering and cancellation across GC, microtasks, event prototypes and fields, sparse arrays, argument forwarding, errors and a visible label update on a real engine tick. Formatting, strict Clippy, 1238 workspace tests and startup passed for this revision.
- The [public comparison](REAL_WEB_BASELINE.md) confirms the animation script now completes. One WeakMap error and 27 skipped scripts remain. The initial screen did not change.

## 2026-12-12 - Link static modules and keep imported bindings live

- MDN delivered five module scripts that the page parser skipped. Added a deferred queue, same-origin checks at every redirect and a per-page module cache with shared loading limits. Linked acyclic dependencies before evaluation and rooted module environments for later callbacks. Added short-circuit logical assignment with a single evaluation of property targets.
- The [field log](../examples/js/modules/index.html) ran three module bodies over loopback HTTP. Added regression tests for ordering, live bindings, scope, failures, redirect bases and MIME. Formatting, strict Clippy, 1255 workspace tests, startup and the local module example passed on the isolated revision.
- The [public comparison](REAL_WEB_BASELINE.md) records all five MDN entries reaching the parser. Each still fails on unsupported syntax. The current same-origin policy also excludes Habr's external module.

## 2026-12-12 - Preserve the visible area of responsive article images

- A captured Pikabu page had a decoded JPEG and a zero-height clip. Used the static sibling SVG's dimensions and viewBox to reserve the missing space. Replaying the same content changed the visible region from 652 by 0 to 652 by 450. No additional image buffers or fetches are needed.
- Three layout tests cover nested clipping, responsive widths, the following footer, CSS sizes, malformed viewBoxes and text preservation. Formatting, strict Clippy and 1258 workspace tests passed. Checked native startup, local page and image rendering, three link smoke cases, the Release controls fixture and the module example.
- The [public comparison](REAL_WEB_BASELINE.md) records the first story image in three of four Pikabu loads, including two tall captures. Habr showed article artwork below the initial viewport. One Pikabu load still showed fallback text. Saved local captures separately from the repository.

## 2026-12-12 - Execute modern JavaScript from page startup through repaint

- The captured MDN bundles and a failing YouTube bootstrap exercised unsupported syntax, standard objects and DOM interfaces. Extended the original parser, bytecode, runtime and page host. Added classes, binding patterns, optional calls, spread, templates, generator suspension, async control flow, checked BigInt, string code units, collections, buffers, URL and object APIs. No external JS engine or new dependency was introduced.
- Connected generator frames, weak keys, typed views, proxies, isolated documents and callbacks to page GC. Added script-side mutation observation, fragment operations, traversal, real comment identities and a Window prototype. Debug navigation hit the Windows stack ceiling during a replay. Debug binaries and the page worker now reserve 16 MiB for native frames. Release stack settings and script execution budgets stayed unchanged.
- Added live module namespaces, metadata, re-exports and bounded startup dynamic imports. The departures board verifies reuse and redraw on keyboard activation. Updated the JSON slice anchor and added S155 through S160 to the architecture reports.
- Compared pinned selections with 11b3991, including positive and negative parser cases. Per-file comparison exposed early-error handling, nested binding, object super and isolated UTF-16 issues. The final unmodified probes reached 1652/1983, 91/91 and 178/179 attempted, with 110 extended cases skipped. The [detailed report](REAL_WEB_BASELINE.md) includes the four strict-only differences and missing realm support.
- Formatting, strict workspace Clippy, 1396 workspace tests, startup, link and image smoke checks passed. Verified Release rendering and the loopback example. YouTube reached 16 / 0 / 27 but still showed placeholders. MDN reached 5 / 1 / 0 with one instruction limit. Rechecked Pikabu, Habr and Reddit. Only aggregate diagnostics are tracked.

## 12 December 2026 - Run every pinned JavaScript case

- Replaced helper and flag skips with the original harness, phase-aware errors and an asynchronous completion check. The isolated test host supplies additional realms for cross-global constructor tests. It stays off on pages. CI verifies the checkout and report contents before publishing results.
- Implemented nested bindings, constructor targets, iterator closing, generator try resumption, object environments, stricter lexical and switch validation, symbol accessors and eligible self tail calls. Kept parser-only features explicit. Added the VM event payloads for form and disclosure controls.
- The larger interpreter exhausted the default Windows stack in unoptimized debug builds. Enabling level one optimization for op_js in development fixed the standalone probe without increasing the stack or page quotas. Tests also cover non-tail exhaustion and getter exceptions.
- Preserved every path and its order. Counts with the expanded probes rose from 1665 to 2000 parse matches and from 227 to 289 runtime-v2 matches. Runtime-v1 retained 91. No entries were skipped.

- The isolated JavaScript commit passed formatting, strict workspace Clippy, 1,432 workspace tests, startup and the code graph checks. The expanded compatibility script was verified locally.

## 12 December 2026 - Form navigation, disclosure and negotiated HTTP transport

- Implemented trusted form submission, submitter overrides, cancelable handlers and current-window GET and POST. Applied the request filter and a shared 64 KiB form limit. Kept POST data out of history and disabled replay on redirect. Added the PHP example, native display-list verifier and loopback driver.
- Added first-summary activation, named disclosure groups, hidden collapsed content and native toggle states. Recorded S163 through S165 and the new architecture and walkthroughs.
- Reused WinHTTP sessions by deadline and protocol preference. A worker-local handle destructor stalled process exit in an early experiment. Immutable process sessions avoid closing handles during thread teardown. The shorter QUIC handshake and short-lived TCP hints reduced repeated delay on the public retest. Document metrics come from the completed response.
- Passed formatting, strict Clippy, 1,448 tests, startup, PHP, all three JavaScript selections and the Release departures smoke. Local median navigation was 57 ms versus 23 ms. Exact WPT counts matched the JS-only build. The [public site report](REAL_WEB_BASELINE.md) records remaining failures. Screenshots, external checkouts, PHP binaries and response data remain local.

## 12 December 2026 - Interactive choices and used layout geometry

- Added choice activation, event cancellation, radio grouping and required-value feedback. Added the offline boat trip example and tested its submitted result. Body titles stay in their original subtree so a native host can request a reliable document title. Exposed link visibility and keyboard ownership.
- Fixed table baselines, positioned descendants through static floats, percentage arithmetic and explicit body margins. Updated the coordinate expectations that had included the old fixed page inset despite an explicit zero margin. Added regressions for unspecified sides, mixed units and nested sticky geometry.
- Added logical margin handling, flex and block edge trimming and inline grid contributions. Static exact WPT rose to 197/200 and positioning to 56/100 with unchanged inputs. S166 through S169 document the new paths.

## 12 December 2026 - Native tabbed browsing and single-choice lists

- Replaced the default CSS demonstration with a local Windows start surface. Kept the demonstration in examples/browser. Added independent tab histories, scroll and input drafts, background links, recently closed destinations, keyboard navigation and a window menu. Worker replies post wake-ups and identify the owning tab. The UI can switch tabs during a load and discards late results after close.
- Added confirmed DuckDuckGo HTML search, explicit local bookmarks, in-page find with GDI glyph measurements and a root scrollbar. Cached document height on frame updates so scrolling no longer scans the whole display list. The network crate now validates background links and saved addresses directly for the browser.
- The DuckDuckGo retest showed all region options in page flow. Implemented single-choice labels, a native popup, keyboard changes, JavaScript reads, events, validation and live form values. The first implementation sized a positioned dropdown twice and lost a WPT match. Reused the resolved block size, added a regression and restored 56/100 positioning. Four search results now fit on the first screen of the probe.
- Verified formatting, strict Clippy, 1,488 Rust tests, 22 tooling tests, the generated tables, S170 through S174, 11 native smoke modes and the local PHP example. The three Test262 selections passed 2000, 91 and 289 cases with zero skips. Static WPT was 197/200 exact and 198/200 with upstream tolerances. The public retest and remaining compatibility gaps are in [the site report](REAL_WEB_BASELINE.md).
