# Generated Code Slices

> Generated from `tools/code_slices.json` and validated against live Rust files.
> This is a curated vertical feature map, **not** an AST/call/data-flow slicer.

## S174 — Open a single select and commit a live choice

Status: **Pointer, keyboard, JS events and form values**.

```text
op_dom::fn dropdown_options
op_layout::fn text_input_atomic
op_engine::fn take_select_menu
op_platform_win::fn select_option
op_engine::fn choose_option
op_js::fn dispatch_dom_choice_events
```

- [`op_dom::fn dropdown_options`](../crates/op_dom/src/lib.rs#L407)
- [`op_layout::fn text_input_atomic`](../crates/op_layout/src/flow.rs#L2366)
- [`op_engine::fn take_select_menu`](../crates/op_engine/src/dropdown.rs#L41)
- [`op_platform_win::fn select_option`](../crates/op_platform_win/src/shell.rs#L294)
- [`op_engine::fn choose_option`](../crates/op_engine/src/dropdown.rs#L65)
- [`op_js::fn dispatch_dom_choice_events`](../crates/op_js/src/runtime/choices.rs#L172)

The native popup displays up to 1024 options. Multiple selection, listboxes and programmatic selection setters remain incomplete.

## S173 — Find a painted match and scroll to it

Status: **Unicode text search, GDI extents and document scrollbar**.

```text
op_browser::fn reply
op_platform_win::fn present_reflow
op_platform_win::fn hits
op_platform_win::fn find_next
op_platform_win::fn scroll_document_delta
op_platform_win::fn thumb
```

- [`op_browser::fn reply`](../crates/op_browser/src/tabs.rs#L408)
- [`op_platform_win::fn present_reflow`](../crates/op_platform_win/src/lib.rs#L472)
- [`op_platform_win::fn hits`](../crates/op_platform_win/src/shell/find.rs#L169)
- [`op_platform_win::fn find_next`](../crates/op_platform_win/src/shell/find.rs#L302)
- [`op_platform_win::fn scroll_document_delta`](../crates/op_platform_win/src/lib.rs#L849)
- [`op_platform_win::fn thumb`](../crates/op_platform_win/src/shell/scroll.rs#L60)

The first 5000 matches within individual text runs are searchable. Nested scrollers do not reveal offscreen matches automatically.

## S172 — Save a bookmark and show it on the local start page

Status: **Explicit local HTTP and HTTPS bookmarks**.

```text
op_browser::fn toggle
op_net::fn resolve_link
op_browser::fn sites
op_platform_win::fn start
```

- [`op_browser::fn toggle`](../crates/op_browser/src/bookmarks.rs#L79)
- [`op_net::fn resolve_link`](../crates/op_net/src/links.rs#L5)
- [`op_browser::fn sites`](../crates/op_browser/src/tabs.rs#L23)
- [`op_platform_win::fn start`](../crates/op_platform_win/src/shell/draw.rs#L335)

Up to 128 complete addresses including query strings. The most recent six can appear on the native start page.

## S171 — Keep document workers and frames with their tabs

Status: **Independent history, drafts and scroll with bounded tabs**.

```text
op_browser::fn create
op_browser::fn page_worker
op_platform_win::fn wake_browser
op_browser::fn reply
op_platform_win::fn restore_frame
```

- [`op_browser::fn create`](../crates/op_browser/src/tabs.rs#L173)
- [`op_browser::fn page_worker`](../crates/op_browser/src/main.rs#L142)
- [`op_platform_win::fn wake_browser`](../crates/op_platform_win/src/shell.rs#L415)
- [`op_browser::fn reply`](../crates/op_browser/src/tabs.rs#L408)
- [`op_platform_win::fn restore_frame`](../crates/op_platform_win/src/shell.rs#L407)

Sixteen tabs per window. Closing drops the command sender and rejects late frames. In-flight synchronous loads may continue until they finish or time out.

## S170 — Submit an address or search from the native window

Status: **Explicit addresses, local paths and confirmed searches**.

```text
op_platform_win::fn intercept
op_browser::fn submit
op_browser::fn open_source
op_browser::fn page_worker
op_engine::fn navigate
```

- [`op_platform_win::fn intercept`](../crates/op_platform_win/src/shell.rs#L534)
- [`op_browser::fn submit`](../crates/op_browser/src/address.rs#L56)
- [`op_browser::fn open_source`](../crates/op_browser/src/tabs.rs#L301)
- [`op_browser::fn page_worker`](../crates/op_browser/src/main.rs#L142)
- [`op_engine::fn navigate`](../crates/op_engine/src/lib.rs#L3137)

Search uses the HTML endpoint of DuckDuckGo. Only user input in the two native fields is eligible for search.

## S169 — Keep a sticky block inside its scrollport

Status: **Block placement and hit geometry move together on nested scroll**.

```text
op_css::fn computed_length
op_layout::fn block_with_display
op_layout::fn constrain_sticky
op_layout::fn resolve_sticky
```

- [`op_css::fn computed_length`](../crates/op_css/src/calc.rs#L44)
- [`op_layout::fn block_with_display`](../crates/op_layout/src/flow.rs#L1576)
- [`op_layout::fn constrain_sticky`](../crates/op_layout/src/flow/sticky.rs#L43)
- [`op_layout::fn resolve_sticky`](../crates/op_layout/src/flow/sticky.rs#L70)

Root window scrolling does not trigger sticky reflow. Inline, table and flex sticky placement remain incomplete.

## S168 — Trim edge margins on a flex line

Status: **Computed logical trim sides affect used dimensions**.

```text
op_css::fn parse_trim
op_css::fn compute_styles
op_layout::fn trim_margins
```

- [`op_css::fn parse_trim`](../crates/op_css/src/computed/margins.rs#L38)
- [`op_css::fn compute_styles`](../crates/op_css/src/computed.rs#L881)
- [`op_layout::fn trim_margins`](../crates/op_layout/src/flow/trim.rs#L84)

Inline-axis trimming is a compatibility extension for the pinned fixtures.

## S167 — Report a missing form value

Status: **Invalid controls can stop submission and receive a native message**.

```text
op_engine::fn dispatch
op_engine::fn allowed
op_js::fn dispatch_dom_invalid_path
op_engine::fn paint
```

- [`op_engine::fn dispatch`](../crates/op_engine/src/submission.rs#L362)
- [`op_engine::fn allowed`](../crates/op_engine/src/submission/validation.rs#L109)
- [`op_js::fn dispatch_dom_invalid_path`](../crates/op_js/src/runtime/choices.rs#L255)
- [`op_engine::fn paint`](../crates/op_engine/src/submission/validation.rs#L157)

Only missing values are checked. Other constraint validity states remain incomplete.

## S166 — Activate and paint a choice control

Status: **Label, mouse and keyboard changes update the live selection**.

```text
op_engine::fn keyboard_event
op_engine::fn activate
op_js::fn click_choice
op_dom::fn is_checked
op_layout::fn atomic
op_layout::fn raster
```

- [`op_engine::fn keyboard_event`](../crates/op_engine/src/lib.rs#L2194)
- [`op_engine::fn activate`](../crates/op_engine/src/submission/choices.rs#L120)
- [`op_js::fn click_choice`](../crates/op_js/src/runtime/choices.rs#L131)
- [`op_dom::fn is_checked`](../crates/op_dom/src/lib.rs#L48)
- [`op_layout::fn atomic`](../crates/op_layout/src/flow/choices.rs#L64)
- [`op_layout::fn raster`](../crates/op_layout/src/flow/choices.rs#L9)

Indeterminate checkboxes and accent-color remain unsupported.

## S165 — Open a named disclosure and update visible children

Status: **Native summary activation synchronizes peers and toggle states**.

```text
op_engine::fn try_click_at
op_dom::fn summary_owner
op_engine::fn activate
op_engine::fn normalize
op_js::fn dispatch_dom_toggle_path
op_dom::fn rendered_children
op_layout::rendered_children
```

- [`op_engine::fn try_click_at`](../crates/op_engine/src/lib.rs#L2588)
- [`op_dom::fn summary_owner`](../crates/op_dom/src/lib.rs#L391)
- [`op_engine::fn activate`](../crates/op_engine/src/details.rs#L76)
- [`op_engine::fn normalize`](../crates/op_engine/src/details.rs#L26)
- [`op_js::fn dispatch_dom_toggle_path`](../crates/op_js/src/runtime.rs#L4776)
- [`op_dom::fn rendered_children`](../crates/op_dom/src/lib.rs#L372)
- [`op_layout::rendered_children`](../crates/op_layout/src/flow.rs#L1767)

A summary must be present. Native toggle dispatch is synchronous.

## S164 — Submit a form and commit a response

Status: **Click and Enter honor cancellation and successful controls on same-origin GET and POST**.

```text
op_engine::fn activate_focused
op_engine::fn dispatch
op_js::fn dispatch_dom_submit_path
op_engine::fn serialize
op_engine::fn submit_form
op_net::fn submit_form
op_engine::fn prepare_loaded
op_engine::fn commit_page
```

- [`op_engine::fn activate_focused`](../crates/op_engine/src/lib.rs#L2354)
- [`op_engine::fn dispatch`](../crates/op_engine/src/submission.rs#L362)
- [`op_js::fn dispatch_dom_submit_path`](../crates/op_js/src/runtime.rs#L4761)
- [`op_engine::fn serialize`](../crates/op_engine/src/submission.rs#L280)
- [`op_engine::fn submit_form`](../crates/op_engine/src/lib.rs#L3114)
- [`op_net::fn submit_form`](../crates/op_net/src/lib.rs#L305)
- [`op_engine::fn prepare_loaded`](../crates/op_engine/src/lib.rs#L3272)
- [`op_engine::fn commit_page`](../crates/op_engine/src/lib.rs#L3148)

URL-encoded data is capped at 64 KiB. No file uploads, cross-origin targets or POST redirects.

## S163 — Measure negotiated document transport

Status: **The native probe reports protocol and timing from the completed response**.

```text
op_engine::fn prepare_source
op_net::fn load_document
op_net::fn load_request
op_net::fn pooled_session
op_net::fn response_protocol
op_engine::fn active_response_timing
op_browser::active_response_timing
```

- [`op_engine::fn prepare_source`](../crates/op_engine/src/lib.rs#L3260)
- [`op_net::fn load_document`](../crates/op_net/src/lib.rs#L323)
- [`op_net::fn load_request`](../crates/op_net/src/http.rs#L656)
- [`op_net::fn pooled_session`](../crates/op_net/src/http.rs#L520)
- [`op_net::fn response_protocol`](../crates/op_net/src/http.rs#L569)
- [`op_engine::fn active_response_timing`](../crates/op_engine/src/lib.rs#L1746)
- [`op_browser::active_response_timing`](../crates/op_browser/src/bin/live_site_probe.rs#L183)

Protocol support depends on Windows, the network route and the server. Missing diagnostics remain unknown.

## S162 — Bind parameters and reuse a tail position

Status: **Eligible named calls retain one activation and charge every instruction**.

```text
op_engine::fn parse_and_execute
op_js::fn compile_function_template
op_js::fn parameter_list
op_js::fn call_user_function
op_js::fn restart_tail
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn compile_function_template`](../crates/op_js/src/bytecode.rs#L1757)
- [`op_js::fn parameter_list`](../crates/op_js/src/bytecode.rs#L510)
- [`op_js::fn call_user_function`](../crates/op_js/src/runtime.rs#L8304)
- [`op_js::fn restart_tail`](../crates/op_js/src/runtime/tail.rs#L6)

Closures, protected calls and functions observing their activation retain normal recursion limits.

## S161 — Consume a user iterator across suspension

Status: **Custom iterators resume and close during normal and abrupt control flow**.

```text
op_engine::fn parse_and_execute
op_js::fn run_frame
op_js::fn iterator_start
op_js::fn iterator_next
op_js::fn iterator_close
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn run_frame`](../crates/op_js/src/runtime.rs#L6729)
- [`op_js::fn iterator_start`](../crates/op_js/src/runtime/iteration.rs#L17)
- [`op_js::fn iterator_next`](../crates/op_js/src/runtime/iteration.rs#L88)
- [`op_js::fn iterator_close`](../crates/op_js/src/runtime/iteration.rs#L191)

Generator catch and finally bodies cannot suspend.

## S160 — Resume generator frames and async requests

Status: **A suspended function retains its lexical environment and stack across yields and idle GC**.

```text
op_engine::fn parse_and_execute
op_js::fn yield_expression
op_js::fn start_generator
op_js::fn call_generator
op_js::fn generator_step
op_js::fn run_frame
op_js::fn drain_microtasks
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn yield_expression`](../crates/op_js/src/parser.rs#L2263)
- [`op_js::fn start_generator`](../crates/op_js/src/runtime/generator.rs#L105)
- [`op_js::fn call_generator`](../crates/op_js/src/runtime/generator.rs#L181)
- [`op_js::fn generator_step`](../crates/op_js/src/runtime/generator.rs#L220)
- [`op_js::fn run_frame`](../crates/op_js/src/runtime.rs#L6729)
- [`op_js::fn drain_microtasks`](../crates/op_js/src/runtime.rs#L3328)

Suspension inside catch and finally and some asynchronous delegation remain unsupported.

## S159 — Namespace aliases and startup imports

Status: **Deferred modules can request live namespace objects through a promise**.

```text
op_engine::fn evaluate_entry
op_js::fn evaluate_linked_module
op_js::fn queue_import
op_js::fn module_namespace
op_js::fn complete_module_request
op_js::fn drain_microtasks
```

- [`op_engine::fn evaluate_entry`](../crates/op_engine/src/scripts/modules.rs#L91)
- [`op_js::fn evaluate_linked_module`](../crates/op_js/src/runtime/modules.rs#L54)
- [`op_js::fn queue_import`](../crates/op_js/src/runtime/modules.rs#L222)
- [`op_js::fn module_namespace`](../crates/op_js/src/runtime/modules.rs#L134)
- [`op_js::fn complete_module_request`](../crates/op_js/src/runtime/modules.rs#L272)
- [`op_js::fn drain_microtasks`](../crates/op_js/src/runtime.rs#L3328)

Dynamic requests run during startup under the existing module fetch policy. General cyclic graphs and top-level await remain open.

## S158 — Document interfaces and observable tree changes

Status: **Scripts share the live node hierarchy and can also create isolated HTML documents**.

```text
op_engine::fn parse_and_execute
op_js::fn install_node_interfaces
op_js::fn call_inert
op_js::fn queue_observers
op_dom::fn set_comment_data
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn install_node_interfaces`](../crates/op_js/src/runtime/node.rs#L127)
- [`op_js::fn call_inert`](../crates/op_js/src/runtime/inert.rs#L606)
- [`op_js::fn queue_observers`](../crates/op_js/src/runtime/observer.rs#L299)
- [`op_dom::fn set_comment_data`](../crates/op_dom/src/lib.rs#L501)

Only supported VM mutations produce observer records. Cross-document transfers, XML factories and general HTML fragment parsing remain open.

## S157 — Script builtins and dynamic calls

Status: **Dynamic code, proxy traps and JSON callbacks use page objects and execution limits**.

```text
op_engine::fn parse_and_execute
op_js::fn call_value
op_js::fn dynamic_eval
op_js::fn call_library
op_js::fn proxy_op
op_js::fn call_json
op_js::fn bigint_constructor
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn call_value`](../crates/op_js/src/runtime.rs#L7860)
- [`op_js::fn dynamic_eval`](../crates/op_js/src/runtime/dynamic.rs#L241)
- [`op_js::fn call_library`](../crates/op_js/src/runtime/standard.rs#L250)
- [`op_js::fn proxy_op`](../crates/op_js/src/runtime/proxy.rs#L112)
- [`op_js::fn call_json`](../crates/op_js/src/runtime/json_methods.rs#L34)
- [`op_js::fn bigint_constructor`](../crates/op_js/src/runtime/bigint.rs#L96)

Dynamic sources are capped at 16 KiB. BigInt uses checked signed 128-bit storage. Proxy internal methods are partial.

## S156 — Collections, numeric views and page GC

Status: **Weak keys are resolved during marking and live views retain the shared backing store**.

```text
op_engine::fn parse_and_execute
op_js::fn call_collection
op_js::fn install_buffers
op_js::fn trace_heap_marks
op_js::fn collect_garbage_with_roots
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn call_collection`](../crates/op_js/src/runtime/collections.rs#L523)
- [`op_js::fn install_buffers`](../crates/op_js/src/runtime/buffers.rs#L221)
- [`op_js::fn trace_heap_marks`](../crates/op_js/src/runtime.rs#L6031)
- [`op_js::fn collect_garbage_with_roots`](../crates/op_js/src/runtime.rs#L6402)

Native collections hold at most 4096 entries per instance. Buffers use at most 1 MiB per allocation and 8 MiB per VM.

## S155 — Modern expressions and class bodies

Status: **Classes, templates, optional calls and spread reach the original bytecode VM**.

```text
op_engine::fn parse_and_execute
op_js::fn optional_chain
op_js::fn tagged_template
op_js::fn class_member
op_js::fn emit_chain
op_js::fn class_expression
op_js::fn expand_items
op_js::fn construct_class
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn optional_chain`](../crates/op_js/src/parser.rs#L2763)
- [`op_js::fn tagged_template`](../crates/op_js/src/parser.rs#L2815)
- [`op_js::fn class_member`](../crates/op_js/src/parser/classes.rs#L273)
- [`op_js::fn emit_chain`](../crates/op_js/src/bytecode.rs#L1222)
- [`op_js::fn class_expression`](../crates/op_js/src/bytecode/classes.rs#L26)
- [`op_js::fn expand_items`](../crates/op_js/src/runtime/lists.rs#L6)
- [`op_js::fn construct_class`](../crates/op_js/src/runtime/classes.rs#L250)

Argument and spread limits apply. Private members and super have partial coverage.

## S154 — Responsive article image under nested overflow clips

Status: **Intrinsic SVG size, real image position, clip and footer verified at three widths**.

```text
op_engine::fn collect_candidates
op_engine::fn fetch_priority
op_layout::fn static_svg_geometry
op_layout::fn image_intrinsic
op_layout::fn resolve_image_size
op_layout::fn block_image
op_layout::fn collect_overflow_clips
op_paint::fn build_display_list
op_layout::fn static_svg_reserves_the_clipped_absolute_image_area_across_widths
```

- [`op_engine::fn collect_candidates`](../crates/op_engine/src/images.rs#L129)
- [`op_engine::fn fetch_priority`](../crates/op_engine/src/images.rs#L104)
- [`op_layout::fn static_svg_geometry`](../crates/op_layout/src/flow.rs#L6990)
- [`op_layout::fn image_intrinsic`](../crates/op_layout/src/flow.rs#L6934)
- [`op_layout::fn resolve_image_size`](../crates/op_layout/src/flow.rs#L7059)
- [`op_layout::fn block_image`](../crates/op_layout/src/flow.rs#L6843)
- [`op_layout::fn collect_overflow_clips`](../crates/op_layout/src/flow.rs#L1510)
- [`op_paint::fn build_display_list`](../crates/op_paint/src/lib.rs#L100)
- [`op_layout::fn static_svg_reserves_the_clipped_absolute_image_area_across_widths`](../crates/op_layout/tests/svg_geometry.rs#L40)

Geometry only for empty or simple static SVGs with a valid viewBox. External image availability still varies.

## S153 — Static modules from parser queue to page mutations

Status: **Live imports, scope, URL identity, filtering, redirect bases, GC, failure handling and script ordering tested**.

```text
op_engine::fn parse_and_execute
op_engine::fn queue_module
op_engine::fn fetch_module
op_net::fn load_module_for_page
op_net::fn load_same_origin
op_net::fn load_module
op_js::fn compile_module
op_js::fn short_circuit
op_js::fn evaluate_module
op_js::fn load_binding
op_engine::fn evaluate_entry
op_engine::fn redirected_entry_resolves_relative_imports_from_its_response_url
op_engine::fn shared_imports_update_the_late_dom_once_and_reset_on_navigation
```

- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_engine::fn queue_module`](../crates/op_engine/src/scripts/modules.rs#L54)
- [`op_engine::fn fetch_module`](../crates/op_engine/src/scripts/modules.rs#L135)
- [`op_net::fn load_module_for_page`](../crates/op_net/src/lib.rs#L207)
- [`op_net::fn load_same_origin`](../crates/op_net/src/http.rs#L284)
- [`op_net::fn load_module`](../crates/op_net/src/scripts.rs#L63)
- [`op_js::fn compile_module`](../crates/op_js/src/parser/modules.rs#L56)
- [`op_js::fn short_circuit`](../crates/op_js/src/bytecode.rs#L1648)
- [`op_js::fn evaluate_module`](../crates/op_js/src/runtime/modules.rs#L43)
- [`op_js::fn load_binding`](../crates/op_js/src/runtime.rs#L11985)
- [`op_engine::fn evaluate_entry`](../crates/op_engine/src/scripts/modules.rs#L91)
- [`op_engine::fn redirected_entry_resolves_relative_imports_from_its_response_url`](../crates/op_engine/tests/module_redirects.rs#L10)
- [`op_engine::fn shared_imports_update_the_late_dom_once_and_reset_on_navigation`](../crates/op_engine/tests/modules.rs#L50)

Acyclic static modules only. No cross-origin module scripts, async entries, dynamic imports, top-level await or full strict mode.

## S152 — Page frame callbacks and synthetic event repaint

Status: **Callback batching, cancellation, microtasks, event dispatch, array operations and native repaint tested**.

```text
op_js::enum TimerKind
op_js::fn splice_array
op_js::fn apply_forwards_this_arguments_and_exceptions_through_normal_calls
op_js::fn run_due_timers
op_js::fn install_mouse_event_constructor
op_js::fn construct_mouse_event
op_js::fn frame_callbacks_share_timestamp_and_defer_nested_requests
op_engine::fn tick_timers
op_engine::fn canceled_frame_stays_silent_and_synthetic_event_repaints_on_next_tick
```

- [`op_js::enum TimerKind`](../crates/op_js/src/runtime.rs#L441)
- [`op_js::fn splice_array`](../crates/op_js/src/runtime.rs#L2969)
- [`op_js::fn apply_forwards_this_arguments_and_exceptions_through_normal_calls`](../crates/op_js/src/runtime/browser_api_tests.rs#L157)
- [`op_js::fn run_due_timers`](../crates/op_js/src/runtime.rs#L3256)
- [`op_js::fn install_mouse_event_constructor`](../crates/op_js/src/runtime/mouse.rs#L6)
- [`op_js::fn construct_mouse_event`](../crates/op_js/src/runtime/mouse.rs#L30)
- [`op_js::fn frame_callbacks_share_timestamp_and_defer_nested_requests`](../crates/op_js/src/runtime/browser_api_tests.rs#L14)
- [`op_engine::fn tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_engine::fn canceled_frame_stays_silent_and_synthetic_event_repaints_on_next_tick`](../crates/op_engine/tests/frame_callbacks.rs#L12)

Frame delivery uses the page timer worker and a nominal 60 Hz interval. Synthetic mouse events are untrusted.

## S151 — Image request priority and bounded WebP decoding

Status: **Priority, cache, visibility, request caps, headers, alpha and optional codec handling tested**.

```text
op_engine::fn collect_candidates
op_engine::fn fetch_priority
op_engine::fn high_priority_respects_hidden_subtrees_cache_and_request_limit
op_engine::fn load_resources
op_net::fn load_image
op_net::fn load
op_image::fn looks_like_webp
op_image::fn optional_webp_codec_obeys_the_pixel_budget
op_engine::fn http_and_data_webp_paint_premultiplied_pixels_or_fall_back_without_a_codec
```

- [`op_engine::fn collect_candidates`](../crates/op_engine/src/images.rs#L129)
- [`op_engine::fn fetch_priority`](../crates/op_engine/src/images.rs#L104)
- [`op_engine::fn high_priority_respects_hidden_subtrees_cache_and_request_limit`](../crates/op_engine/tests/image_priority.rs#L106)
- [`op_engine::fn load_resources`](../crates/op_engine/src/images.rs#L52)
- [`op_net::fn load_image`](../crates/op_net/src/http.rs#L400)
- [`op_net::fn load`](../crates/op_net/src/images.rs#L35)
- [`op_image::fn looks_like_webp`](../crates/op_image/src/lib.rs#L128)
- [`op_image::fn optional_webp_codec_obeys_the_pixel_budget`](../crates/op_image/src/lib.rs#L383)
- [`op_engine::fn http_and_data_webp_paint_premultiplied_pixels_or_fall_back_without_a_codec`](../crates/op_engine/tests/webp.rs#L15)

Only the first frame is decoded. The Microsoft WebP codec must be present on Windows.

## S150 — Declarative search controls and focus-driven menu panels

Status: **Scoped styles, inert templates, SVG circles, positioned panels, responsive focus and link activation tested**.

```text
op_html::fn process_head_token
op_css::fn supported
op_css::fn collect_stylesheet_rules
op_css::fn compute_subtree
op_engine::fn path_icon
op_image::fn circle
op_layout::struct DeferredFlexPositioned
op_layout::fn positioned_element
op_layout::fn flex_atomic
op_engine::fn focus_next
op_browser::fn run
op_engine::fn menu_link_navigates_at_its_painted_position_after_resize
```

- [`op_html::fn process_head_token`](../crates/op_html/src/tree_builder.rs#L1584)
- [`op_css::fn supported`](../crates/op_css/src/style/shadow.rs#L8)
- [`op_css::fn collect_stylesheet_rules`](../crates/op_css/src/style.rs#L310)
- [`op_css::fn compute_subtree`](../crates/op_css/src/computed.rs#L899)
- [`op_engine::fn path_icon`](../crates/op_engine/src/images/inline_svg.rs#L102)
- [`op_image::fn circle`](../crates/op_image/src/svg.rs#L355)
- [`op_layout::struct DeferredFlexPositioned`](../crates/op_layout/src/flow.rs#L353)
- [`op_layout::fn positioned_element`](../crates/op_layout/src/flow.rs#L1186)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_engine::fn focus_next`](../crates/op_engine/src/lib.rs#L2005)
- [`op_browser::fn run`](../crates/op_browser/src/bin/live_site_probe.rs#L117)
- [`op_engine::fn menu_link_navigates_at_its_painted_position_after_resize`](../crates/op_engine/tests/declarative_controls.rs#L156)

Only small open roots without slots or light content. No JavaScript shadow API. Absolute descendants of static flex items are covered, direct absolute flex children are not.

## S149 — Navigation clocks from document loading to JavaScript

Status: **Read-only timestamps, delayed HTTP response, reload and local pages tested**.

```text
op_net::fn load_with_headers
op_net::struct HttpResponseTiming
op_engine::fn prepare_source
op_engine::struct PageTiming
op_engine::fn evaluate_code
op_js::fn set_document_response_timing
op_js::fn install_navigation_timing
op_engine::fn performance_clock_includes_document_fetch_and_resets_on_navigation
```

- [`op_net::fn load_with_headers`](../crates/op_net/src/http.rs#L648)
- [`op_net::struct HttpResponseTiming`](../crates/op_net/src/lib.rs#L48)
- [`op_engine::fn prepare_source`](../crates/op_engine/src/lib.rs#L3260)
- [`op_engine::struct PageTiming`](../crates/op_engine/src/scripts.rs#L460)
- [`op_engine::fn evaluate_code`](../crates/op_engine/src/scripts.rs#L1008)
- [`op_js::fn set_document_response_timing`](../crates/op_js/src/runtime.rs#L1510)
- [`op_js::fn install_navigation_timing`](../crates/op_js/src/runtime.rs#L1526)
- [`op_engine::fn performance_clock_includes_document_fetch_and_resets_on_navigation`](../crates/op_engine/src/lib.rs#L10579)

responseStart uses the WinHTTP header observation. Response times are zero when unavailable.

## S148 — Article feed columns and clipping inside atomic boxes

Status: **Late CSS, floated columns, collapsed filters, nested clips and scrolling tested**.

```text
op_engine::fn load_with_text_budget
op_engine::fn late_stylesheets_reach_paint_without_exceeding_the_request_limit
op_layout::fn flex_element_atomic
op_layout::fn float_block
op_layout::fn finish_atomic
op_layout::struct OverflowOutput
op_layout::fn append_atomic_output
op_layout::fn collect_overflow_clips
op_layout::fn column_flex_item_encloses_floats_before_ancestor_overflow_clipping
op_layout::fn nested_atomic_clips_follow_local_offsets_for_ink_hits_and_scrollbars
```

- [`op_engine::fn load_with_text_budget`](../crates/op_engine/src/styles.rs#L175)
- [`op_engine::fn late_stylesheets_reach_paint_without_exceeding_the_request_limit`](../crates/op_engine/src/styles.rs#L318)
- [`op_layout::fn flex_element_atomic`](../crates/op_layout/src/flow.rs#L3511)
- [`op_layout::fn float_block`](../crates/op_layout/src/flow.rs#L5729)
- [`op_layout::fn finish_atomic`](../crates/op_layout/src/flow.rs#L2072)
- [`op_layout::struct OverflowOutput`](../crates/op_layout/src/lib.rs#L256)
- [`op_layout::fn append_atomic_output`](../crates/op_layout/src/flow.rs#L3655)
- [`op_layout::fn collect_overflow_clips`](../crates/op_layout/src/flow.rs#L1510)
- [`op_layout::fn column_flex_item_encloses_floats_before_ancestor_overflow_clipping`](../crates/op_layout/tests/flex_floats.rs#L31)
- [`op_layout::fn nested_atomic_clips_follow_local_offsets_for_ink_hits_and_scrollbars`](../crates/op_layout/tests/atomic_overflow.rs#L98)

Stylesheet discovery remains time and byte limited. These layout tests do not cover script-driven feeds.

## S147 — Responsive grid navigation from column templates to clicks

Status: **Explicit columns, automatic rows, alignment, clipped cells, nested link activation and breakpoint pixels tested**.

```text
op_css::fn parse_display
op_css::fn parse_columns
op_css::fn grid_columns_for
op_layout::fn block_with_display
op_layout::fn layout_grid
op_layout::fn grid_intrinsic
op_layout::fn size_columns
op_layout::fn place_grid_cell
op_layout::fn finish_atomic
op_layout::fn finish_grid_cell
op_engine::fn linked_svg_and_text_keep_distinct_grid_hit_targets_after_resize
op_engine::fn nested_flex_link_in_grid_uses_final_position_after_breakpoint_changes
op_browser::fn grid_tracks_repaint_at_the_exact_responsive_breakpoint
```

- [`op_css::fn parse_display`](../crates/op_css/src/computed.rs#L2509)
- [`op_css::fn parse_columns`](../crates/op_css/src/computed/grid.rs#L67)
- [`op_css::fn grid_columns_for`](../crates/op_css/src/computed.rs#L760)
- [`op_layout::fn block_with_display`](../crates/op_layout/src/flow.rs#L1576)
- [`op_layout::fn layout_grid`](../crates/op_layout/src/flow/grid.rs#L48)
- [`op_layout::fn grid_intrinsic`](../crates/op_layout/src/flow/grid.rs#L324)
- [`op_layout::fn size_columns`](../crates/op_layout/src/flow/grid/tracks.rs#L15)
- [`op_layout::fn place_grid_cell`](../crates/op_layout/src/flow/grid.rs#L388)
- [`op_layout::fn finish_atomic`](../crates/op_layout/src/flow.rs#L2072)
- [`op_layout::fn finish_grid_cell`](../crates/op_layout/src/flow/grid.rs#L522)
- [`op_engine::fn linked_svg_and_text_keep_distinct_grid_hit_targets_after_resize`](../crates/op_engine/tests/grid_navigation.rs#L267)
- [`op_engine::fn nested_flex_link_in_grid_uses_final_position_after_breakpoint_changes`](../crates/op_engine/src/lib.rs#L9519)
- [`op_browser::fn grid_tracks_repaint_at_the_exact_responsive_breakpoint`](../crates/op_browser/src/main.rs#L700)

Block grids with up to 32 explicit columns in horizontal writing mode. No explicit row tracks, arbitrary line placement, subgrid or general spanning contributions.

## S146 — Inline SVG paths and generated alpha masks in navigation

Status: **Static path rasterization, shared image budgets, linked icons and native pixel coverage tested**.

```text
op_html::fn self_closing_paths_are_siblings_only_in_inline_svg
op_css::fn compute_mask
op_net::fn resolve_image_source
op_engine::fn load_resources
op_engine::fn path_icon
op_image::struct SvgBudget
op_image::fn parse
op_image::fn draw
op_layout::fn tint
op_layout::fn push_flex_icon
op_layout::fn collect_generated
op_layout::fn append_image_hits
op_engine::fn link_with_only_a_generated_image_activates_at_its_top_edge
op_engine::fn generated_icons_activate_their_dom_owner_at_final_coordinates
op_engine::fn redirected_sheet_mask_loads_once_and_repaints_each_link_in_its_own_color
op_browser::fn path_and_mask_icons_preserve_transparent_pixels_on_a_flex_row
```

- [`op_html::fn self_closing_paths_are_siblings_only_in_inline_svg`](../crates/op_html/src/tree_builder.rs#L2219)
- [`op_css::fn compute_mask`](../crates/op_css/src/computed.rs#L4258)
- [`op_net::fn resolve_image_source`](../crates/op_net/src/images.rs#L12)
- [`op_engine::fn load_resources`](../crates/op_engine/src/images.rs#L52)
- [`op_engine::fn path_icon`](../crates/op_engine/src/images/inline_svg.rs#L102)
- [`op_image::struct SvgBudget`](../crates/op_image/src/svg.rs#L25)
- [`op_image::fn parse`](../crates/op_image/src/svg/path.rs#L209)
- [`op_image::fn draw`](../crates/op_image/src/svg/raster.rs#L215)
- [`op_layout::fn tint`](../crates/op_layout/src/masks.rs#L28)
- [`op_layout::fn push_flex_icon`](../crates/op_layout/src/flow/icons.rs#L119)
- [`op_layout::fn collect_generated`](../crates/op_layout/src/flow.rs#L6650)
- [`op_layout::fn append_image_hits`](../crates/op_layout/src/flow.rs#L1473)
- [`op_engine::fn link_with_only_a_generated_image_activates_at_its_top_edge`](../crates/op_engine/src/lib.rs#L9556)
- [`op_engine::fn generated_icons_activate_their_dom_owner_at_final_coordinates`](../crates/op_engine/tests/icon_masks.rs#L206)
- [`op_engine::fn redirected_sheet_mask_loads_once_and_repaints_each_link_in_its_own_color`](../crates/op_engine/tests/icon_masks.rs#L180)
- [`op_browser::fn path_and_mask_icons_preserve_transparent_pixels_on_a_flex_row`](../crates/op_browser/src/main.rs#L757)

Static direct path icons and one top-left alpha tile on explicitly sized generated boxes. Transforms, complex SVG content and general CSS masking remain open.

## S145 — Nested navigation widths and visibility from CSS to keyboard focus

Status: **Automatic menu widths, hidden defaults, signed offsets and native focus changes tested**.

```text
op_css::fn apply_ua_defaults
op_css::fn parse_inset
op_css::fn computed_length
op_layout::fn sole_flow_box
op_layout::fn flex_content_widths
op_layout::fn flex_box_content_widths
op_layout::fn intrinsic_flex_outer_widths
op_layout::fn flex_wrappers_keep_button_and_inline_link_padding_around_labels
op_engine::fn keyboard_focus_order
op_engine::fn native_text_control
op_browser::fn offscreen_skip_link_returns_on_focus_and_hides_on_blur
```

- [`op_css::fn apply_ua_defaults`](../crates/op_css/src/computed.rs#L1885)
- [`op_css::fn parse_inset`](../crates/op_css/src/computed.rs#L2627)
- [`op_css::fn computed_length`](../crates/op_css/src/calc.rs#L44)
- [`op_layout::fn sole_flow_box`](../crates/op_layout/src/flow.rs#L4903)
- [`op_layout::fn flex_content_widths`](../crates/op_layout/src/flow.rs#L4958)
- [`op_layout::fn flex_box_content_widths`](../crates/op_layout/src/flow.rs#L4996)
- [`op_layout::fn intrinsic_flex_outer_widths`](../crates/op_layout/src/flow.rs#L7229)
- [`op_layout::fn flex_wrappers_keep_button_and_inline_link_padding_around_labels`](../crates/op_layout/src/lib.rs#L2978)
- [`op_engine::fn keyboard_focus_order`](../crates/op_engine/src/lib.rs#L847)
- [`op_engine::fn native_text_control`](../crates/op_engine/src/lib.rs#L749)
- [`op_browser::fn offscreen_skip_link_returns_on_focus_and_hides_on_blur`](../crates/op_browser/src/main.rs#L793)

No find-triggered reveal, general percentage math or full intrinsic sizing of mixed and wrapping descendants.

## S144 — Inherited CSS custom properties from a shared scope to paint

Status: **Allocation identity, local overrides, pseudo isolation, cycles and rendered values tested**.

```text
op_css::fn compute_subtree
op_css::fn compute_custom_properties
op_css::fn resolve_custom_values
op_css::fn substitute_declarations
op_css::fn unchanged_custom_properties_share_storage_until_a_local_override
op_css::fn inherited_custom_map_is_reused_along_a_wide_branch
op_engine::fn custom_properties_and_var_reach_native_display_list
op_engine::fn cyclic_custom_properties_use_consumer_fallbacks_in_paint_and_reflow
```

- [`op_css::fn compute_subtree`](../crates/op_css/src/computed.rs#L899)
- [`op_css::fn compute_custom_properties`](../crates/op_css/src/computed.rs#L1359)
- [`op_css::fn resolve_custom_values`](../crates/op_css/src/custom.rs#L24)
- [`op_css::fn substitute_declarations`](../crates/op_css/src/computed.rs#L1417)
- [`op_css::fn unchanged_custom_properties_share_storage_until_a_local_override`](../crates/op_css/src/computed.rs#L6010)
- [`op_css::fn inherited_custom_map_is_reused_along_a_wide_branch`](../crates/op_css/src/computed.rs#L6057)
- [`op_engine::fn custom_properties_and_var_reach_native_display_list`](../crates/op_engine/src/lib.rs#L9045)
- [`op_engine::fn cyclic_custom_properties_use_consumer_fallbacks_in_paint_and_reflow`](../crates/op_engine/src/lib.rs#L8883)

Local changes still materialize and resolve a complete map. Sharing is scoped to a computed style pass.

## S143 — Media queries and stylesheet attributes across a viewport change

Status: **Range, typed calc, bounded late sheets, cached reflow, profiles and native pixels tested**.

```text
op_engine::fn load_with_text_budget
op_engine::fn is_active_stylesheet_link
op_engine::fn late_stylesheets_reach_paint_without_exceeding_the_request_limit
op_css::fn media_may_match_screen
op_css::fn stylesheet_media_matches
op_css::fn parse_stylesheet_at_viewport
op_css::fn matches_query_list
op_css::fn media_length
op_engine::fn refresh_styles
op_engine::fn apply_color_profiles
op_engine::fn media_attributes_and_rules_reflow_without_refetching_linked_css
op_browser::fn fractional_media_breakpoint_repaints_native_pixels_on_resize
```

- [`op_engine::fn load_with_text_budget`](../crates/op_engine/src/styles.rs#L175)
- [`op_engine::fn is_active_stylesheet_link`](../crates/op_engine/src/styles.rs#L256)
- [`op_engine::fn late_stylesheets_reach_paint_without_exceeding_the_request_limit`](../crates/op_engine/src/styles.rs#L318)
- [`op_css::fn media_may_match_screen`](../crates/op_css/src/media.rs#L46)
- [`op_css::fn stylesheet_media_matches`](../crates/op_css/src/style.rs#L378)
- [`op_css::fn parse_stylesheet_at_viewport`](../crates/op_css/src/parser.rs#L13)
- [`op_css::fn matches_query_list`](../crates/op_css/src/media.rs#L68)
- [`op_css::fn media_length`](../crates/op_css/src/calc.rs#L39)
- [`op_engine::fn refresh_styles`](../crates/op_engine/src/lib.rs#L1001)
- [`op_engine::fn apply_color_profiles`](../crates/op_engine/src/styles.rs#L152)
- [`op_engine::fn media_attributes_and_rules_reflow_without_refetching_linked_css`](../crates/op_engine/src/lib.rs#L5809)
- [`op_browser::fn fractional_media_breakpoint_repaints_native_pixels_on_resize`](../crates/op_browser/src/main.rs#L821)

Fixed desktop preferences and 1x raster scale. No scripted media query lists or automatic image refetch on resize.

## S142 — Automatic flex minimums from CSS to native pixels

Status: **Automatic and explicit minima, wrapping, growth, shrinkage, overflow and Windows pixels tested**.

```text
op_css::fn resolve_optional_size_property
op_css::fn automatic_minimum_sizes_remain_distinct_from_explicit_zero
op_layout::fn uses_auto_minimum
op_layout::fn content_minimum
op_layout::fn hypothetical_size
op_layout::fn resolve_flex_line
op_layout::fn flex_zero_basis_growth_shares_space_before_freezing_content_minimums
op_browser::fn flex_column_auto_min_height_preserves_text_lines_in_native_pixels
```

- [`op_css::fn resolve_optional_size_property`](../crates/op_css/src/computed.rs#L3498)
- [`op_css::fn automatic_minimum_sizes_remain_distinct_from_explicit_zero`](../crates/op_css/src/computed.rs#L6700)
- [`op_layout::fn uses_auto_minimum`](../crates/op_layout/src/flow.rs#L532)
- [`op_layout::fn content_minimum`](../crates/op_layout/src/flow.rs#L545)
- [`op_layout::fn hypothetical_size`](../crates/op_layout/src/flow.rs#L636)
- [`op_layout::fn resolve_flex_line`](../crates/op_layout/src/flow.rs#L3152)
- [`op_layout::fn flex_zero_basis_growth_shares_space_before_freezing_content_minimums`](../crates/op_layout/src/lib.rs#L2675)
- [`op_browser::fn flex_column_auto_min_height_preserves_text_lines_in_native_pixels`](../crates/op_browser/src/main.rs#L1049)

Text runs, image widths and block measurements approximate intrinsic sizes. Full aspect ratio transfer and nested intrinsic sizing remain open.

## S141 — Percentage flex gaps and constrained container heights to native pixels

Status: **Independent percentage axes, cyclic gaps, height limits, wrapping and GDI edges tested**.

```text
op_css::struct FlexGap
op_css::fn resolve_flex_gap
op_layout::struct ContentHeight
op_layout::fn gaps
op_layout::fn flex_atomic
op_layout::fn flex_min_height_controls_spacing_without_making_percentage_gaps_definite
op_layout::fn flex_percentage_gaps_follow_physical_axes_before_column_wrapping
op_browser::fn flex_percentage_gaps_use_content_box_dimensions_in_native_pixels
```

- [`op_css::struct FlexGap`](../crates/op_css/src/computed.rs#L474)
- [`op_css::fn resolve_flex_gap`](../crates/op_css/src/computed.rs#L2924)
- [`op_layout::struct ContentHeight`](../crates/op_layout/src/flow.rs#L8038)
- [`op_layout::fn gaps`](../crates/op_layout/src/flow.rs#L515)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn flex_min_height_controls_spacing_without_making_percentage_gaps_definite`](../crates/op_layout/src/lib.rs#L2790)
- [`op_layout::fn flex_percentage_gaps_follow_physical_axes_before_column_wrapping`](../crates/op_layout/src/lib.rs#L2834)
- [`op_browser::fn flex_percentage_gaps_use_content_box_dimensions_in_native_pixels`](../crates/op_browser/src/main.rs#L1080)

Integer pixel layout. Intrinsic sizing of nested items and automatic minimum item sizes remain approximate.

## S140 — Flex row first and last text baselines to Windows pixels

Status: **Cascade, mixed fonts, separate groups, reflow, wrap, nested flex and native backgrounds tested**.

```text
op_css::fn parse_align_items
op_css::fn parse_align_self
op_layout::struct LineBaselines
op_layout::fn flush
op_layout::fn flex_intrinsic_text_widths
op_layout::struct BaselineGroup
op_layout::struct FlexLineMetrics
op_layout::fn flex_atomic
op_layout::fn wrapped_rows_reserve_both_sides_of_each_shared_baseline
op_browser::fn flex_row_baselines_align_text_and_shift_native_backgrounds
```

- [`op_css::fn parse_align_items`](../crates/op_css/src/computed.rs#L2770)
- [`op_css::fn parse_align_self`](../crates/op_css/src/computed.rs#L2802)
- [`op_layout::struct LineBaselines`](../crates/op_layout/src/inline.rs#L342)
- [`op_layout::fn flush`](../crates/op_layout/src/inline.rs#L1024)
- [`op_layout::fn flex_intrinsic_text_widths`](../crates/op_layout/src/flow.rs#L5098)
- [`op_layout::struct BaselineGroup`](../crates/op_layout/src/flow.rs#L652)
- [`op_layout::struct FlexLineMetrics`](../crates/op_layout/src/flow.rs#L683)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn wrapped_rows_reserve_both_sides_of_each_shared_baseline`](../crates/op_layout/src/lib.rs#L2493)
- [`op_browser::fn flex_row_baselines_align_text_and_shift_native_backgrounds`](../crates/op_browser/src/main.rs#L1294)

Horizontal writing mode only. Columns use edge fallback. Baseline content alignment remains open.

## S139 — Flex columns and independent gaps to native Windows pixels

Status: **Column and column-reverse cascade, sizing, wrapping, RTL, auto margins and GDI pixels tested**.

```text
op_css::fn parse_flex_direction
op_css::fn resolve_flex_gap
op_layout::struct FlexConstraints
op_layout::fn flex_atomic
op_layout::fn resolve_flex_line
op_layout::fn reflow_flex_item_to_outer_height
op_layout::fn flex_column_wrap_orders_items_before_sizing_each_line
op_browser::fn flex_columns_paint_vertical_gaps_and_rtl_alignment_in_native_pixels
```

- [`op_css::fn parse_flex_direction`](../crates/op_css/src/computed.rs#L2708)
- [`op_css::fn resolve_flex_gap`](../crates/op_css/src/computed.rs#L2924)
- [`op_layout::struct FlexConstraints`](../crates/op_layout/src/flow.rs#L502)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn resolve_flex_line`](../crates/op_layout/src/flow.rs#L3152)
- [`op_layout::fn reflow_flex_item_to_outer_height`](../crates/op_layout/src/flow.rs#L3294)
- [`op_layout::fn flex_column_wrap_orders_items_before_sizing_each_line`](../crates/op_layout/src/lib.rs#L2946)
- [`op_browser::fn flex_columns_paint_vertical_gaps_and_rtl_alignment_in_native_pixels`](../crates/op_browser/src/main.rs#L1115)

Horizontal writing mode only. See S141 for percentage gaps and height limits.

## S138 — Flex row auto margins to native pixels

Status: **Multiple margins, flex growth, overflow, wrapping, RTL and Windows pixels tested**.

```text
op_layout::fn flex_item_zero_auto_margins
op_layout::fn flex_atomic
op_layout::fn flex_row_auto_margins_consume_free_space_after_growth
op_browser::fn flex_auto_margin_pushes_item_to_edge_in_native_pixels
```

- [`op_layout::fn flex_item_zero_auto_margins`](../crates/op_layout/src/flow.rs#L7732)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn flex_row_auto_margins_consume_free_space_after_growth`](../crates/op_layout/src/lib.rs#L3156)
- [`op_browser::fn flex_auto_margin_pushes_item_to_edge_in_native_pixels`](../crates/op_browser/src/main.rs#L1007)

This slice tests horizontal auto margins. S139 covers the column path.

## S137 — Flex row direction and RTL to native pixels

Status: **CSS cascade, reverse/RTL, justify edges, ordered wrapping and native pixels tested**.

```text
op_css::fn parse_flex_direction
op_css::fn parse_justify_content
op_layout::fn flex_atomic
op_layout::fn flex_row_reverse_respects_rtl_and_justify_edges
op_browser::fn flex_row_reverse_paints_from_the_right
```

- [`op_css::fn parse_flex_direction`](../crates/op_css/src/computed.rs#L2708)
- [`op_css::fn parse_justify_content`](../crates/op_css/src/computed.rs#L2733)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn flex_row_reverse_respects_rtl_and_justify_edges`](../crates/op_layout/src/lib.rs#L3265)
- [`op_browser::fn flex_row_reverse_paints_from_the_right`](../crates/op_browser/src/main.rs#L1161)

Vertical writing modes and complete flex sizing remain open.

## S136 — CSS flex order to visual positions with unchanged DOM

Status: **CSS cascade, stable wrapped layout, DOM order and native pixels tested**.

```text
op_css::fn parse_order
op_layout::fn flex_atomic
op_layout::fn flex_order_is_stable_and_applied_before_wrapping
op_engine::fn flex_order_changes_visual_order_without_reordering_dom_children
op_browser::fn flex_order_changes_native_pixel_positions
```

- [`op_css::fn parse_order`](../crates/op_css/src/computed.rs#L2579)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn flex_order_is_stable_and_applied_before_wrapping`](../crates/op_layout/src/lib.rs#L3348)
- [`op_engine::fn flex_order_changes_visual_order_without_reordering_dom_children`](../crates/op_engine/tests/scripts.rs#L3877)
- [`op_browser::fn flex_order_changes_native_pixel_positions`](../crates/op_browser/src/main.rs#L1187)

Positioned stacking-context ordering and full flex sizing remain open.

## S135 — Reverse wrapped flex rows to native pixels

Status: **CSS cascade, alignment, auto margins, natural heights and Windows pixels tested**.

```text
op_css::fn parse_flex_wrap
op_layout::fn flex_atomic
op_layout::fn flex_wrap_reverse_preserves_order_and_aligns_against_correct_edges
op_browser::fn flex_wrap_reverse_paints_rows_bottom_to_top
```

- [`op_css::fn parse_flex_wrap`](../crates/op_css/src/computed.rs#L2721)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn flex_wrap_reverse_preserves_order_and_aligns_against_correct_edges`](../crates/op_layout/src/lib.rs#L3395)
- [`op_browser::fn flex_wrap_reverse_paints_rows_bottom_to_top`](../crates/op_browser/src/main.rs#L1215)

The pixel test covers horizontal writing mode. S139 exercises wrapped columns.

## S134 — Wrapped flex line distribution to native pixels

Status: **CSS cascade, seven line distributions, overflow fallbacks and native pixels tested**.

```text
op_css::fn parse_align_content
op_layout::fn flex_atomic
op_layout::fn reflow_flex_item_to_outer_height
op_layout::fn flex_align_content_distributes_lines_with_gaps_and_overflow_fallbacks
op_browser::fn flex_align_content_stretches_wrapped_lines_in_native_pixels
```

- [`op_css::fn parse_align_content`](../crates/op_css/src/computed.rs#L2752)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn reflow_flex_item_to_outer_height`](../crates/op_layout/src/flow.rs#L3294)
- [`op_layout::fn flex_align_content_distributes_lines_with_gaps_and_overflow_fallbacks`](../crates/op_layout/src/lib.rs#L3470)
- [`op_browser::fn flex_align_content_stretches_wrapped_lines_in_native_pixels`](../crates/op_browser/src/main.rs#L1241)

See S141 for constrained row heights.

## S133 — Flex row cross-axis CSS to native pixels

Status: **CSS cascade, wrapped geometry, stretch constraints and native GDI pixels tested**.

```text
op_css::fn parse_align_items
op_css::fn parse_align_self
op_layout::fn flex_atomic
op_layout::fn reflow_flex_item_to_outer_height
op_layout::fn flex_cross_alignment_offsets_each_wrapped_line_and_respects_auto_margin
op_browser::fn flex_cross_alignment_and_stretch_paint_native_pixels
```

- [`op_css::fn parse_align_items`](../crates/op_css/src/computed.rs#L2770)
- [`op_css::fn parse_align_self`](../crates/op_css/src/computed.rs#L2802)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn reflow_flex_item_to_outer_height`](../crates/op_layout/src/flow.rs#L3294)
- [`op_layout::fn flex_cross_alignment_offsets_each_wrapped_line_and_respects_auto_margin`](../crates/op_layout/src/lib.rs#L3518)
- [`op_browser::fn flex_cross_alignment_and_stretch_paint_native_pixels`](../crates/op_browser/src/main.rs#L1339)

This slice tests row cross sizing. See S140 for baseline alignment.

## S132 — Document loading to page performance clock

Status: **Delayed local HTTP fetch and reload verified in original engine**.

```text
op_engine::fn prepare_source
op_net::fn load_document
op_engine::fn parse_and_execute
op_js::fn with_instruction_budget_and_time_origin
op_js::BuiltinFunction::PerformanceNow
op_engine::fn performance_clock_includes_document_fetch_and_resets_on_navigation
```

- [`op_engine::fn prepare_source`](../crates/op_engine/src/lib.rs#L3260)
- [`op_net::fn load_document`](../crates/op_net/src/lib.rs#L323)
- [`op_engine::fn parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::fn with_instruction_budget_and_time_origin`](../crates/op_js/src/runtime.rs#L1491)
- [`op_js::BuiltinFunction::PerformanceNow`](../crates/op_js/src/runtime.rs#L1867)
- [`op_engine::fn performance_clock_includes_document_fetch_and_resets_on_navigation`](../crates/op_engine/src/lib.rs#L10579)

Loaded documents only; in-memory pages use VM-creation origin. responseStart and other network milestones are not implemented.

## S127 — Original Pikabu XHR, global Window bindings, parentElement and queued same-window messaging

Status: **Native same-origin GET, real WinHTTP 404, GC, message-event and 16/0 initial Pikabu scripts verified**.

```text
op_engine::sync_dom_tree
op_js::load_binding
op_js::XMLHttpRequest.prototype.send
op_js::OpFetchText
op_engine::dispatch_text_requests
op_net::load_text_response_for_page_with_options
op_js::complete_text_response_request
op_js::window.postMessage
op_js::run_due_timers
op_engine::xhr_real_http_404_reaches_page_callbacks_and_native_paint
```

- [`op_engine::sync_dom_tree`](../crates/op_engine/src/scripts.rs#L165)
- [`op_js::load_binding`](../crates/op_js/src/runtime.rs#L6839)
- [`op_js::XMLHttpRequest.prototype.send`](../crates/op_js/src/xhr.js#L140)
- [`op_js::OpFetchText`](../crates/op_js/src/runtime.rs#L307)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_net::load_text_response_for_page_with_options`](../crates/op_net/src/lib.rs#L243)
- [`op_js::complete_text_response_request`](../crates/op_js/src/runtime.rs#L1950)
- [`op_js::window.postMessage`](../crates/op_js/src/window_message.js#L7)
- [`op_js::run_due_timers`](../crates/op_js/src/runtime.rs#L3256)
- [`op_engine::xhr_real_http_404_reaches_page_callbacks_and_native_paint`](../crates/op_engine/tests/scripts.rs#L3613)

GET/text/json subset only: no POST, sync XHR, streamed progress, cross-origin scripts, full structured clone, true frames or visual site acceptance. 18 Pikabu scripts remain skipped.

## S122 — Native textarea visual-row wheel, scrollbar track and click priority

Status: **First-party renderer DOM wheel/track integration, focused/unfocused caret, scroll limits and Windows startup tested**.

```text
op_platform_win::WM_MOUSEWHEEL
op_browser::NavigationEvent::Scroll
op_engine::scroll_textarea_at
op_engine::textarea_wheel_row
op_engine::TextareaScrollbar
op_engine::click_textarea_scrollbar_at
op_engine::textarea_scrollbar_track_click_jumps_without_dispatching_dom_click
```

- [`op_platform_win::WM_MOUSEWHEEL`](../crates/op_platform_win/src/lib.rs#L695)
- [`op_browser::NavigationEvent::Scroll`](../crates/op_browser/src/main.rs#L89)
- [`op_engine::scroll_textarea_at`](../crates/op_engine/src/lib.rs#L664)
- [`op_engine::textarea_wheel_row`](../crates/op_engine/src/forms.rs#L315)
- [`op_engine::TextareaScrollbar`](../crates/op_engine/src/forms.rs#L339)
- [`op_engine::click_textarea_scrollbar_at`](../crates/op_engine/src/lib.rs#L624)
- [`op_engine::textarea_scrollbar_track_click_jumps_without_dispatching_dom_click`](../crates/op_engine/src/lib.rs#L3528)

No captured scrollbar thumb dragging/touch, standards-grade CSS control clipping, IME/BiDi or grapheme-aware editing.

## S121 — Shared measured textarea visual-line wrapping from DOM to native glyphs, clicks and selections

Status: **Original op_layout/op_engine Unicode visual rows, wrapped caret/selection/click integration and Win32 smoke tested**.

```text
op_layout::fn textarea_visual_lines
op_layout::fn textarea_atomic
op_engine::wrapped_textarea_caret_at_point
op_engine::wrapped_textarea_selection_fragments
op_engine::textarea_soft_wrap_scroll_click_and_unicode_insert_keep_full_dom_value
```

- [`op_layout::fn textarea_visual_lines`](../crates/op_layout/src/lib.rs#L762)
- [`op_layout::fn textarea_atomic`](../crates/op_layout/src/flow.rs#L2220)
- [`op_engine::wrapped_textarea_caret_at_point`](../crates/op_engine/src/forms.rs#L394)
- [`op_engine::wrapped_textarea_selection_fragments`](../crates/op_engine/src/forms.rs#L416)
- [`op_engine::textarea_soft_wrap_scroll_click_and_unicode_insert_keep_full_dom_value`](../crates/op_engine/src/lib.rs#L3685)

Bounded scalar/space-first wrap, not full Unicode bidi/grapheme CSS, IME, textarea wheel scrolling or accurate CSS padding/clipping.

## S120 — CSS-sized atomic textarea, logical row viewport, click and Unicode DOM editing

Status: **First-party layout and native engine regression tests cover fixed CSS hit box, scrolling explicit rows, mouse Unicode editing; workspace and Win32 smoke verified**.

```text
op_html::textarea
op_layout::fn textarea_atomic
op_layout::InlineAtomic
op_engine::reveal_textarea_row
op_engine::text_caret_at
op_engine::textarea_atomic_viewport_follows_caret_and_click_maps_to_scrolled_row
```

- [`op_html::textarea`](../crates/op_html/src/tree_builder.rs#L2181)
- [`op_layout::fn textarea_atomic`](../crates/op_layout/src/flow.rs#L2220)
- [`op_layout::InlineAtomic`](../crates/op_layout/src/inline.rs#L364)
- [`op_engine::reveal_textarea_row`](../crates/op_engine/src/forms.rs#L290)
- [`op_engine::text_caret_at`](../crates/op_engine/src/lib.rs#L441)
- [`op_engine::textarea_atomic_viewport_follows_caret_and_click_maps_to_scrolled_row`](../crates/op_engine/src/lib.rs#L3785)

No shared visual-line wrapping, wheel scrollbars, IME, bidi/grapheme movement or full CSS padding fidelity.

## S116 — HTML input size and textarea cols/rows into measured first-party form hit geometry

Status: **HTML dimension hints feed source-owned atomic controls; original glyph rows and native hit/Unicode/clipboard regressions pass**.

```text
op_html::input
op_layout::fn textarea_atomic
op_layout::fn text_input_atomic
op_layout::form_size_and_cols_hints_change_native_inline_control_width
op_engine::PreparedDocument
```

- [`op_html::input`](../crates/op_html/src/tree_builder.rs#L53)
- [`op_layout::fn textarea_atomic`](../crates/op_layout/src/flow.rs#L2220)
- [`op_layout::fn text_input_atomic`](../crates/op_layout/src/flow.rs#L2366)
- [`op_layout::form_size_and_cols_hints_change_native_inline_control_width`](../crates/op_layout/src/lib.rs#L2193)
- [`op_engine::PreparedDocument`](../crates/op_engine/src/lib.rs#L287)

Atomic sizing works, but full soft-wrap, Unicode shaping, IME and textarea scrollbar behavior are incomplete.

## S115 — Cancelable Ctrl+C/X/V from original DOM to Windows Unicode clipboard and pixels

Status: **Original JS keydown, Unicode scalar selection, Win32 clipboard encoding and DOM edit regressions pass**.

```text
op_browser::keyboard_default_prevented
op_platform_win::write_clipboard_text
op_platform_win::read_clipboard_text
op_engine::selected_clipboard_text
op_engine::DeleteSelection
op_js::sync_native_control_selection
```

- [`op_browser::keyboard_default_prevented`](../crates/op_browser/src/main.rs#L307)
- [`op_platform_win::write_clipboard_text`](../crates/op_platform_win/src/lib.rs#L193)
- [`op_platform_win::read_clipboard_text`](../crates/op_platform_win/src/lib.rs#L230)
- [`op_engine::selected_clipboard_text`](../crates/op_engine/src/lib.rs#L2050)
- [`op_engine::DeleteSelection`](../crates/op_engine/src/forms.rs#L32)
- [`op_js::sync_native_control_selection`](../crates/op_js/src/runtime.rs#L4080)

No ClipboardEvent/custom MIME support, IME, undo or physical OS clipboard roundtrip automated test.

## S114 — Captured Win32 mouse drag to original JS form selection and pixels

Status: **Native capture, browser queue, UTF-16 control editing and rendering tested**.

```text
op_platform_win::NavigationEvent::PointerMove
op_browser::NavigationEvent::PointerMove
op_engine::drag_text_selection_at
op_js::sync_native_control_selection
op_engine::selection_fragments
```

- [`op_platform_win::NavigationEvent::PointerMove`](../crates/op_platform_win/src/lib.rs#L649)
- [`op_browser::NavigationEvent::PointerMove`](../crates/op_browser/src/main.rs#L51)
- [`op_engine::drag_text_selection_at`](../crates/op_engine/src/lib.rs#L2470)
- [`op_js::sync_native_control_selection`](../crates/op_js/src/runtime.rs#L4080)
- [`op_engine::selection_fragments`](../crates/op_engine/src/forms.rs#L525)

Provisional glyph hit geometry, no soft wrapping, bidi/graphemes, IME or clipboard.

## S94 — Original nested-await expressions through receiver-safe JS VM into pixels

Status: **Bounded eager await expressions, GC and actual DOM-to-native-paint integration tested**.

```text
op_js::Await
op_js::split_statement
op_js::CallWithReceiver
op_js::Instruction::Call
op_engine::expression_await_updates_real_native_paint
```

- [`op_js::Await`](../crates/op_js/src/parser.rs#L302)
- [`op_js::split_statement`](../crates/op_js/src/await_lowering.rs#L531)
- [`op_js::CallWithReceiver`](../crates/op_js/src/bytecode.rs#L1448)
- [`op_js::Instruction::Call`](../crates/op_js/src/runtime.rs#L7351)
- [`op_engine::expression_await_updates_real_native_paint`](../crates/op_engine/tests/scripts.rs#L55)

Conditional branches, short-circuit RHS, loops and try/finally await still unsupported; public Reddit blank and YouTube textless.

## S86 — Compound and comma JS expressions into browser DOM

Status: **Original VM, full expression and native DOM integration tested**.

```text
op_js::PlusEqual
op_js::CompoundAssignment
op_js::Sequence
op_js::Dup2
op_js::Dup2
op_engine::parse_and_execute
```

- [`op_js::PlusEqual`](../crates/op_js/src/lexer.rs#L61)
- [`op_js::CompoundAssignment`](../crates/op_js/src/parser.rs#L364)
- [`op_js::Sequence`](../crates/op_js/src/parser.rs#L363)
- [`op_js::Dup2`](../crates/op_js/src/bytecode.rs#L126)
- [`op_js::Dup2`](../crates/op_js/src/runtime.rs#L7615)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)

Only += and -= compound operations; comma operator only in explicitly supported expression contexts; real YouTube still displays no text.

## S85 — Real regex literals through original VM into native DOM

Status: **Bounded regexp subset and parser-DOM integration tested**.

```text
op_js::RegExp
op_js::RegExp
op_js::CreateRegExp
op_js::build_js_regex
op_engine::parse_and_execute
```

- [`op_js::RegExp`](../crates/op_js/src/lexer.rs#L19)
- [`op_js::RegExp`](../crates/op_js/src/parser.rs#L285)
- [`op_js::CreateRegExp`](../crates/op_js/src/bytecode.rs#L86)
- [`op_js::build_js_regex`](../crates/op_js/src/runtime.rs#L2502)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)

A finite automata regular-expression backend is not a full JavaScript RegExp implementation; unsupported patterns and flags reject.

## S84 — Original for-in parsing through real YouTube configuration script

Status: **Own-key VM subset and HTML-to-DOM integration tested**.

```text
op_js::ForIn
op_js::ToForInKeys
op_js::ToForInKeys
op_engine::bounded_js_error_context
op_engine::parse_and_execute
```

- [`op_js::ForIn`](../crates/op_js/src/parser.rs#L58)
- [`op_js::ToForInKeys`](../crates/op_js/src/bytecode.rs#L104)
- [`op_js::ToForInKeys`](../crates/op_js/src/runtime.rs#L7164)
- [`op_engine::bounded_js_error_context`](../crates/op_engine/src/scripts.rs#L615)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)

Own keys only, sorted rather than insertion ordered. Real YouTube for initializer passes parser, but runtime failure and regex/paint gaps remain.

## S83 — Bounded synchronous for-of into live DOM mutations

Status: **Original VM and DOM integration tested; iterable subset**.

```text
op_js::for_statement
op_js::for_of_statement
op_js::ToForOfValues
op_engine::parse_and_execute
```

- [`op_js::for_statement`](../crates/op_js/src/parser.rs#L663)
- [`op_js::for_of_statement`](../crates/op_js/src/bytecode.rs#L258)
- [`op_js::ToForOfValues`](../crates/op_js/src/runtime.rs#L7146)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)

Snapshots arrays, strings and selected DOM lists; no generic iterator protocol or live array mutation semantics.

## S82 — Lazy nullish coalescing into page text

Status: **Original JS semantics and parser-DOM integration tested**.

```text
op_js::QuestionQuestion
op_js::nullish
op_js::JumpIfNullish
op_js::JumpIfNullish
op_engine::parse_and_execute
```

- [`op_js::QuestionQuestion`](../crates/op_js/src/lexer.rs#L111)
- [`op_js::nullish`](../crates/op_js/src/parser.rs#L2391)
- [`op_js::JumpIfNullish`](../crates/op_js/src/bytecode.rs#L136)
- [`op_js::JumpIfNullish`](../crates/op_js/src/runtime.rs#L7670)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)

Five live public sites remain visually incomplete; grammar and expression compatibility are partial.

## S1 — HTML source to visible pixels

Status: **Static pipeline implemented**.

```text
op_net::load_document
op_html::Tokenizer
op_engine::render_html
op_layout::layout
op_paint::build_display_list
op_platform_win::paint_command
```

- [`op_net::load_document`](../crates/op_net/src/lib.rs#L320)
- [`op_html::Tokenizer`](../crates/op_html/src/lib.rs#L56)
- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_layout::layout`](../crates/op_layout/src/flow.rs#L22)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)
- [`op_platform_win::paint_command`](../crates/op_platform_win/src/lib.rs#L1208)

This path lacks complete CSS, forms, DOM scripting and a GPU backend.

## S2 — Navigation and retained layout

Status: **Initial implementation**.

```text
op_engine::navigate
op_engine::reflow
op_platform_win::paint_window
```

- [`op_engine::navigate`](../crates/op_engine/src/lib.rs#L3121)
- [`op_engine::reflow`](../crates/op_engine/src/lib.rs#L3025)
- [`op_platform_win::paint_window`](../crates/op_platform_win/src/lib.rs#L1112)

No full History API or single-page-application lifecycle.

## S3 — Author CSS to painted box

Status: **Partial CSS**.

```text
op_engine::load
op_css::compute_styles
op_layout::layout
op_paint::build_display_list
```

- [`op_engine::load`](../crates/op_engine/src/styles.rs#L171)
- [`op_css::compute_styles`](../crates/op_css/src/lib.rs#L24)
- [`op_layout::layout`](../crates/op_layout/src/flow.rs#L22)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

CSS cascade, first-line and some grouping exist; many CSS properties and layout modes remain partial.

## S4 — Color-managed image to GDI

Status: **Implemented initial raster/ICC slice**.

```text
op_engine::load
op_image::convert_icc_rgb
op_platform_win::paint
```

- [`op_engine::load`](../crates/op_engine/src/images.rs#L27)
- [`op_image::convert_icc_rgb`](../crates/op_image/src/lib.rs#L165)
- [`op_platform_win::paint`](../crates/op_platform_win/src/raster.rs#L121)

Windows WIC performs codec/color conversion; OPBrowser owns resource policy and paint.

## S5 — Original JavaScript engine boundary

Status: **Standalone VM with first bounded page DOM binding**.

```text
op_js::parse_script
op_js::JsRuntime
op_engine::Engine
```

- [`op_js::parse_script`](../crates/op_js/src/lib.rs#L22)
- [`op_js::JsRuntime`](../crates/op_js/src/lib.rs#L28)
- [`op_engine::Engine`](../crates/op_engine/src/lib.rs#L1651)

Classic inline and bounded same-origin external scripts now update textContent by id. Async/defer, document.write, module scripts and full DOM/Web APIs remain unsupported.

## S7 — Classic inline JavaScript to retained DOM and pixels

Status: **M4.6 parser-paused classic page script slice**.

```text
op_html::parse_document_with_script_hook
op_engine::parse_and_execute
op_js::install_dom_snapshot
op_js::DomGetElementById
op_dom::set_text_content
op_css::compute_styles
op_engine::render
op_paint::build_display_list
```

- [`op_html::parse_document_with_script_hook`](../crates/op_html/src/tree_builder.rs#L54)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_js::install_dom_snapshot`](../crates/op_js/src/runtime.rs#L1630)
- [`op_js::DomGetElementById`](../crates/op_js/src/runtime.rs#L227)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_css::compute_styles`](../crates/op_css/src/lib.rs#L24)
- [`op_engine::render`](../crates/op_engine/src/lib.rs#L1080)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Bounded classic execution at script closing tags during DOM construction; basic external scripts now exist but no event loop, general DOM mutations or full HTML5test support.

## S8 — External classic JavaScript through filtered network to DOM

Status: **M4.6 parser-paused same-origin external JS**.

```text
op_engine::parse_and_execute
op_net::resolve_script_source
op_net::load_script_for_page
op_net::load_script
op_js::eval_script
op_dom::set_text_content
op_engine::prepare_source
```

- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_net::resolve_script_source`](../crates/op_net/src/scripts.rs#L14)
- [`op_net::load_script_for_page`](../crates/op_net/src/lib.rs#L194)
- [`op_net::load_script`](../crates/op_net/src/http.rs#L246)
- [`op_js::eval_script`](../crates/op_js/src/runtime.rs#L1462)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_engine::prepare_source`](../crates/op_engine/src/lib.rs#L1867)

Only relative/local and same-origin HTTP(S) classic scripts in source order at parser pauses. Redirect origin checked after retrieval; async/defer/integrity not supported, no browser event loop.

## S9 — Native Win32 click through bubbling DOM listeners to repainted DOM

Status: **M4.5 capture-target-bubble and cancellation events**.

```text
op_platform_win::WM_LBUTTONUP
op_browser::NavigationEvent::Click
op_engine::click_at
op_layout::click_regions
op_engine::dispatch_click
op_js::dispatch_dom_click_path
op_dom::set_text_content
op_engine::compute_styles
```

- [`op_platform_win::WM_LBUTTONUP`](../crates/op_platform_win/src/lib.rs#L526)
- [`op_browser::NavigationEvent::Click`](../crates/op_browser/src/main.rs#L100)
- [`op_engine::click_at`](../crates/op_engine/src/lib.rs#L1917)
- [`op_layout::click_regions`](../crates/op_layout/src/flow.rs#L102)
- [`op_engine::dispatch_click`](../crates/op_engine/src/scripts.rs#L1229)
- [`op_js::dispatch_dom_click_path`](../crates/op_js/src/runtime.rs#L4607)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_engine::compute_styles`](../crates/op_engine/src/lib.rs#L4)

Only id-bearing block regions; capture/target/bubbling and listener cancellation work, but keyboard/default actions and full DOM hit-testing remain absent.

## S10 — Parser-closing classic script through retained DOM

Status: **M4.6 parser-paused classic scripting**.

```text
op_html::parse_document_with_script_hook
op_engine::parse_and_execute
op_engine::ParserScriptRunner
op_js::refresh_dom_snapshot
op_js::eval_script
op_dom::set_text_content
op_engine::prepare_source
```

- [`op_html::parse_document_with_script_hook`](../crates/op_html/src/tree_builder.rs#L54)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_engine::ParserScriptRunner`](../crates/op_engine/src/scripts.rs#L476)
- [`op_js::refresh_dom_snapshot`](../crates/op_js/src/runtime.rs#L3912)
- [`op_js::eval_script`](../crates/op_js/src/runtime.rs#L1462)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_engine::prepare_source`](../crates/op_engine/src/lib.rs#L1867)

Eager tokenization; no document.write reentry, module scripts, independent async event loop or DOM lifecycle events.

## S11 — Bounded defer and async classic JavaScript scheduling

Status: **M4.7 concurrent source fetch with parser polling**.

```text
op_html::parse_document_with_script_hook
op_engine::parse_and_execute
op_engine::prepare_fetch
op_net::load_script_for_page
op_engine::drain_ready
op_engine::evaluate_loaded
op_js::eval_script
op_dom::set_text_content
```

- [`op_html::parse_document_with_script_hook`](../crates/op_html/src/tree_builder.rs#L54)
- [`op_engine::parse_and_execute`](../crates/op_engine/src/scripts.rs#L470)
- [`op_engine::prepare_fetch`](../crates/op_engine/src/scripts.rs#L836)
- [`op_net::load_script_for_page`](../crates/op_net/src/lib.rs#L194)
- [`op_engine::drain_ready`](../crates/op_engine/src/scripts.rs#L498)
- [`op_engine::evaluate_loaded`](../crates/op_engine/src/scripts.rs#L553)
- [`op_js::eval_script`](../crates/op_js/src/runtime.rs#L1462)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)

Concurrent fetch and initial-load JS polling only; no event loop, DOMContentLoaded, module scripts or SRI.

## S12 — Page readyState and DOMContentLoaded/load lifecycle to paint

Status: **M4.8 initial-load DOM lifecycle subset**.

```text
op_html::parse_document_with_script_hook
op_engine::advance_state
op_js::set_document_ready_state
op_engine::dispatch_lifecycle
op_js::dispatch_lifecycle_event
op_dom::set_text_content
op_engine::prepare_source
```

- [`op_html::parse_document_with_script_hook`](../crates/op_html/src/tree_builder.rs#L54)
- [`op_engine::advance_state`](../crates/op_engine/src/scripts.rs#L522)
- [`op_js::set_document_ready_state`](../crates/op_js/src/runtime.rs#L3374)
- [`op_engine::dispatch_lifecycle`](../crates/op_engine/src/scripts.rs#L558)
- [`op_js::dispatch_lifecycle_event`](../crates/op_js/src/runtime.rs#L3768)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_engine::prepare_source`](../crates/op_engine/src/lib.rs#L1867)

Initial-load-only readyState and DOMContentLoaded/load; timers and microtasks exist separately but no Promise or post-presentation async fetch.

## S13 — Retained JavaScript one-shot timeout to native reflow

Status: **M4.9 bounded page-owned timer tasks**.

```text
op_js::SetTimeout
op_js::next_timer_wait
op_browser::recv_timeout
op_engine::tick_timers
op_js::run_due_timers
op_dom::set_text_content
op_engine::render
op_platform_win::present_reflow
```

- [`op_js::SetTimeout`](../crates/op_js/src/runtime.rs#L300)
- [`op_js::next_timer_wait`](../crates/op_js/src/runtime.rs#L3239)
- [`op_browser::recv_timeout`](../crates/op_browser/src/main.rs#L169)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::run_due_timers`](../crates/op_js/src/runtime.rs#L3256)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_engine::render`](../crates/op_engine/src/lib.rs#L1080)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Bounded timeout/interval and queueMicrotask jobs now exist; no Promise jobs, network event tasks or background throttling.

## S14 — Repeating timers and FIFO microtask checkpoints to native paint

Status: **M4.10 bounded intervals and VM microtasks**.

```text
op_js::SetInterval
op_js::QueueMicrotask
op_js::next_timer_wait
op_browser::recv_timeout
op_js::run_due_timers
op_js::drain_microtasks
op_engine::tick_timers
op_dom::set_text_content
op_platform_win::present_reflow
```

- [`op_js::SetInterval`](../crates/op_js/src/runtime.rs#L304)
- [`op_js::QueueMicrotask`](../crates/op_js/src/runtime.rs#L306)
- [`op_js::next_timer_wait`](../crates/op_js/src/runtime.rs#L3239)
- [`op_browser::recv_timeout`](../crates/op_browser/src/main.rs#L169)
- [`op_js::run_due_timers`](../crates/op_js/src/runtime.rs#L3256)
- [`op_js::drain_microtasks`](../crates/op_js/src/runtime.rs#L1998)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Intervals and bounded FIFO microtasks; no Promise resolution jobs or network tasks after initial page paint.

## S15 — Nonstandard text IO callback after first native paint

Status: **M4.11 page-scoped filtered network completion tasks**.

```text
op_js::OpFetchText
op_js::take_text_requests
op_engine::dispatch_text_requests
op_net::load_text_for_page
op_net::load_text
op_engine::tick_timers
op_js::complete_text_request
op_dom::set_text_content
op_platform_win::present_reflow
```

- [`op_js::OpFetchText`](../crates/op_js/src/runtime.rs#L307)
- [`op_js::take_text_requests`](../crates/op_js/src/runtime.rs#L1939)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_net::load_text_for_page`](../crates/op_net/src/lib.rs#L222)
- [`op_net::load_text`](../crates/op_net/src/http.rs#L337)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::complete_text_request`](../crates/op_js/src/runtime.rs#L1949)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Nonstandard callback IO only, same-origin/64 KiB/8 requests; no Promise, fetch, CORS, streams or cancellation.

## S16 — Self-hosted Promise and fetch text GET to native pixels

Status: **M4.12 bounded same-origin Promise/Response text GET**.

```text
op_js::install_dom_snapshot
op_js::OpFetchText
op_js::take_text_requests
op_engine::dispatch_text_requests
op_net::load_text_for_page
op_engine::tick_timers
op_js::complete_text_request
op_js::drain_microtasks
op_dom::set_text_content
op_platform_win::present_reflow
```

- [`op_js::install_dom_snapshot`](../crates/op_js/src/runtime.rs#L1630)
- [`op_js::OpFetchText`](../crates/op_js/src/runtime.rs#L307)
- [`op_js::take_text_requests`](../crates/op_js/src/runtime.rs#L1939)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_net::load_text_for_page`](../crates/op_net/src/lib.rs#L222)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::complete_text_request`](../crates/op_js/src/runtime.rs#L1949)
- [`op_js::drain_microtasks`](../crates/op_js/src/runtime.rs#L1998)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Self-hosted Promise reactions, same-origin GET, synthetic 200/OK text-only Response; HTTP failures reject, no CORS, headers, streaming or abort.

## S17 — HTTP response metadata through own JS Headers to native pixels

Status: **M4.13 GET status and headers metadata**.

```text
op_net::load_text
op_net::LoadedTextResponse
op_net::load_text_response_for_page
op_engine::dispatch_text_requests
op_engine::tick_timers
op_js::TextResponse
op_js::complete_text_response_request
op_js::HeadersGet
op_js::drain_microtasks
op_dom::set_text_content
op_platform_win::present_reflow
```

- [`op_net::load_text`](../crates/op_net/src/http.rs#L337)
- [`op_net::LoadedTextResponse`](../crates/op_net/src/lib.rs#L76)
- [`op_net::load_text_response_for_page`](../crates/op_net/src/lib.rs#L228)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::TextResponse`](../crates/op_js/src/runtime.rs#L482)
- [`op_js::complete_text_response_request`](../crates/op_js/src/runtime.rs#L1950)
- [`op_js::HeadersGet`](../crates/op_js/src/runtime.rs#L309)
- [`op_js::drain_microtasks`](../crates/op_js/src/runtime.rs#L1998)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Bounded same-origin GET text; status/reason/headers/final URL with Set-Cookie hidden. No CORS, streams or public Headers constructor.

## S18 — Request Headers and guarded pre-connect redirect flow

Status: **M4.14 bounded GET request fields and origin checks**.

```text
op_js::read_headers_init
op_js::HeadersConstructor
op_js::allowed_request_headers
op_engine::dispatch_text_requests
op_net::load_text_response_for_page_with_options
op_net::load_text_with_options
op_net::load_with_headers
op_net::resolve_link
op_engine::tick_timers
op_js::complete_text_response_request
op_dom::set_text_content
op_platform_win::present_reflow
```

- [`op_js::read_headers_init`](../crates/op_js/src/runtime.rs#L3110)
- [`op_js::HeadersConstructor`](../crates/op_js/src/runtime.rs#L308)
- [`op_js::allowed_request_headers`](../crates/op_js/src/runtime.rs#L3209)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_net::load_text_response_for_page_with_options`](../crates/op_net/src/lib.rs#L243)
- [`op_net::load_text_with_options`](../crates/op_net/src/http.rs#L341)
- [`op_net::load_with_headers`](../crates/op_net/src/http.rs#L295)
- [`op_net::resolve_link`](../crates/op_net/src/links.rs#L5)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::complete_text_response_request`](../crates/op_js/src/runtime.rs#L1950)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Same-origin GET text only, restricted request headers and <=5 checked redirect hops; no CORS, stream, credentials or POST.

## S19 — JSON parser through Promise reactions to native repaint

Status: **M4.15 bounded JSON and array-like Promise combinators**.

```text
op_js::parse
op_js::JsonParse
op_js::json_to_value
op_js::fn stringify
op_engine::dispatch_text_requests
op_engine::tick_timers
op_js::complete_text_response_request
op_js::drain_microtasks
op_dom::set_text_content
op_platform_win::present_reflow
```

- [`op_js::parse`](../crates/op_js/src/json.rs#L17)
- [`op_js::JsonParse`](../crates/op_js/src/runtime.rs#L314)
- [`op_js::json_to_value`](../crates/op_js/src/runtime.rs#L3037)
- [`op_js::fn stringify`](../crates/op_js/src/runtime/json_methods.rs#L338)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::complete_text_response_request`](../crates/op_js/src/runtime.rs#L1950)
- [`op_js::drain_microtasks`](../crates/op_js/src/runtime.rs#L1998)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_platform_win::present_reflow`](../crates/op_platform_win/src/lib.rs#L472)

Bounded JSON parse/serialize, array-like combinators; no toJSON/reviver/replacer or true iterable protocol.

## S55 — Original flex basis, weighted shrinking and shorthand to native pixels

Status: **R2c row flex-shrink, flex-basis, shorthand cascade and min-width redistribution**.

```text
op_css::parse_flex_shorthand
op_css::parse_flex_basis
op_layout::fn flex_atomic
op_layout::fn reflow_flex_item_to_outer_width
op_platform_win::render_display_list_to_bgra
```

- [`op_css::parse_flex_shorthand`](../crates/op_css/src/computed.rs#L2101)
- [`op_css::parse_flex_basis`](../crates/op_css/src/computed.rs#L2132)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_layout::fn reflow_flex_item_to_outer_width`](../crates/op_layout/src/flow.rs#L3328)
- [`op_platform_win::render_display_list_to_bgra`](../crates/op_platform_win/src/lib.rs#L139)

The shrink weights use outer sizes. Automatic minimum sizes and intrinsic constraints remain approximate.

## S54 — Original CSS flex-grow and justify-content to GDI pixel coordinates

Status: **R2b positive weighted flex growth and six main-axis justification values**.

```text
op_css::parse_flex_grow
op_css::parse_justify_content
op_layout::fn flex_atomic
op_paint::build_display_list
op_platform_win::render_display_list_to_bgra
```

- [`op_css::parse_flex_grow`](../crates/op_css/src/computed.rs#L2119)
- [`op_css::parse_justify_content`](../crates/op_css/src/computed.rs#L2053)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)
- [`op_platform_win::render_display_list_to_bgra`](../crates/op_platform_win/src/lib.rs#L139)

Coverage here focuses on positive growth and row justification. See S139 for column sizing.

## S53 — Computed flex-wrap and gap to original multi-row GDI pixels

Status: **R2a bounded row-direction flex-wrap and non-negative CSS gap shorthand**.

```text
op_css::parse_flex_wrap
op_css::parse_flex_gap
op_layout::fn flex_atomic
op_paint::build_display_list
op_platform_win::render_display_list_to_bgra
```

- [`op_css::parse_flex_wrap`](../crates/op_css/src/computed.rs#L2046)
- [`op_css::parse_flex_gap`](../crates/op_css/src/computed.rs#L2930)
- [`op_layout::fn flex_atomic`](../crates/op_layout/src/flow.rs#L2784)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)
- [`op_platform_win::render_display_list_to_bgra`](../crates/op_platform_win/src/lib.rs#L139)

See S141 for percentage gaps. Complete intrinsic sizing remains open.

## S52 — Captured Win32 scrollbar thumb movement to nested original scrollTop

Status: **R1.2c capture, busy-worker pointer coalescing, original layout mapping and clamped scrollTop**.

```text
op_platform_win::navigation_event
op_browser::queue_thumb_event
op_engine::start_scrollbar_drag_at
op_engine::move_scrollbar_drag_to
op_layout::scroll_top_for_thumb_drag
```

- [`op_platform_win::navigation_event`](../crates/op_platform_win/src/lib.rs#L574)
- [`op_browser::queue_thumb_event`](../crates/op_browser/src/main.rs#L39)
- [`op_engine::start_scrollbar_drag_at`](../crates/op_engine/src/lib.rs#L1918)
- [`op_engine::move_scrollbar_drag_to`](../crates/op_engine/src/lib.rs#L1954)
- [`op_layout::scroll_top_for_thumb_drag`](../crates/op_layout/src/lib.rs#L466)

Vertical overlay thumb dragging only, no horizontal axes, reserved gutter or complete complex clipping.

## S51 — Original vertical scrollbar geometry through GDI pixels and track hit testing

Status: **R1.2b native vertical overlay scrollbar pixels and track click routing**.

```text
op_layout::scrollbar_geometry
op_layout::scroll_top_at_track_point
op_paint::build_display_list
op_platform_win::paint_command
op_platform_win::scrollbar_at_document_point
op_engine::click_at
```

- [`op_layout::scrollbar_geometry`](../crates/op_layout/src/lib.rs#L340)
- [`op_layout::scroll_top_at_track_point`](../crates/op_layout/src/lib.rs#L480)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)
- [`op_platform_win::paint_command`](../crates/op_platform_win/src/lib.rs#L1208)
- [`op_platform_win::scrollbar_at_document_point`](../crates/op_platform_win/src/lib.rs#L968)
- [`op_engine::click_at`](../crates/op_engine/src/lib.rs#L1917)

Vertical overlay scrollbars only; no drag, horizontal overflow-x/y, reserved gutters or complete complex positioned clipping.

## S50 — Layout-derived scroll maxima to bounded JavaScript scrollTop after rendering

Status: **R1.2a post-layout JS and no-script vertical scroll reconciliation**.

```text
op_layout::max_scroll_top
op_engine::render
op_js::sync_dom_scroll_limits
op_js::set_dom_scroll_top
op_engine::reflow
```

- [`op_layout::max_scroll_top`](../crates/op_layout/src/flow.rs#L1881)
- [`op_engine::render`](../crates/op_engine/src/lib.rs#L1080)
- [`op_js::sync_dom_scroll_limits`](../crates/op_js/src/runtime.rs#L4116)
- [`op_js::set_dom_scroll_top`](../crates/op_js/src/runtime.rs#L4131)
- [`op_engine::reflow`](../crates/op_engine/src/lib.rs#L3025)

JS range readback synchronizes after render/reflow, not synchronously in parser-time scripts; vertical normal-flow only, no scrollbars/overflow-x/y.

## S49 — Conservative original JS object and captured-environment reachability at idle page checkpoints

Status: **G1.0 read-only root tracer and engine memory-report integration; no GC**.

```text
op_js::trace_heap_reachability
op_js::TraceWork
op_js::trace_js_value
op_engine::active_script_heap_reachability
```

- [`op_js::trace_heap_reachability`](../crates/op_js/src/runtime.rs#L6005)
- [`op_js::TraceWork`](../crates/op_js/src/runtime.rs#L775)
- [`op_js::trace_js_value`](../crates/op_js/src/runtime.rs#L781)
- [`op_engine::active_script_heap_reachability`](../crates/op_engine/src/lib.rs#L1798)

Read-only conservative mark at idle checkpoint; no native activation stack roots, arena sweeping, generation-safe slots, or automatic GC.

## S48 — Original JS scrollTop and nested Win32 wheel to GDI pixels and scroll-aware hit targets

Status: **R1.1 vertical scroll offsets, programmatic and nested native wheel with document fallback**.

```text
op_js::set_dom_scroll_top
op_layout::layout_document_with_scrolling
op_layout::ScrollContainer
op_engine::scroll_at
op_paint::clip_commands_since
op_platform_win::NavigationEvent
op_browser::LoadResult
```

- [`op_js::set_dom_scroll_top`](../crates/op_js/src/runtime.rs#L4131)
- [`op_layout::layout_document_with_scrolling`](../crates/op_layout/src/lib.rs#L655)
- [`op_layout::ScrollContainer`](../crates/op_layout/src/flow.rs#L1980)
- [`op_engine::scroll_at`](../crates/op_engine/src/lib.rs#L2814)
- [`op_paint::clip_commands_since`](../crates/op_paint/src/lib.rs#L243)
- [`op_platform_win::NavigationEvent`](../crates/op_platform_win/src/lib.rs#L68)
- [`op_browser::LoadResult`](../crates/op_browser/src/main.rs#L20)

Bounded vertical-only scrolling; no visible scrollbars, horizontal overflow longhands, full JS max-scroll clamping or broad overflow WPT conformance.

## S47 — Original CSS overflow hidden/clip through layout, paint, GDI pixels and native clicks

Status: **R1.0 verified nested GDI clipping and clipped native click hit testing**.

```text
op_css::parse_overflow
op_layout::collect_overflow_clips
op_layout::ClipRect
op_paint::clip_commands_since
op_platform_win::paint_command
op_engine::click_at
```

- [`op_css::parse_overflow`](../crates/op_css/src/computed.rs#L2271)
- [`op_layout::collect_overflow_clips`](../crates/op_layout/src/flow.rs#L135)
- [`op_layout::ClipRect`](../crates/op_layout/src/lib.rs#L206)
- [`op_paint::clip_commands_since`](../crates/op_paint/src/lib.rs#L243)
- [`op_platform_win::paint_command`](../crates/op_platform_win/src/lib.rs#L1208)
- [`op_engine::click_at`](../crates/op_engine/src/lib.rs#L1917)

Only overflow hidden/clip block descendant clipping; no scrollTop/wheel/nested offsets, axis longhands or comprehensive positioned/inline clipping.

## S46 — Original VM object/environment allocation observability before garbage collection

Status: **M4.35 non-collecting heap_usage diagnostic and explicit GC design**.

```text
op_js::heap_usage
op_js::allocate_object_with_function
op_js::allocate_environment
op_engine::execute_retained
```

- [`op_js::heap_usage`](../crates/op_js/src/runtime.rs#L6670)
- [`op_js::allocate_object_with_function`](../crates/op_js/src/runtime.rs#L1697)
- [`op_js::allocate_environment`](../crates/op_js/src/runtime.rs#L7223)
- [`op_engine::execute_retained`](../crates/op_engine/src/scripts.rs#L1037)

Append-only arenas; diagnostic counts include unreachable slots; no collection, no long-session memory plateau.

## S45 — Parser documentElement and pre-dispatch propagation through original WPT

Status: **M4.35 pinned original WPT DOM/Events v8 21/21 attempted PASS 3 SKIP**.

```text
op_engine::sync_dom_tree
op_js::set_dom_document_element_node
op_js::dispatch_custom_event_inner
op_js::finish_event_dispatch
op_engine::instrument
op_paint::PaintCommand
```

- [`op_engine::sync_dom_tree`](../crates/op_engine/src/scripts.rs#L165)
- [`op_js::set_dom_document_element_node`](../crates/op_js/src/runtime.rs#L4465)
- [`op_js::dispatch_custom_event_inner`](../crates/op_js/src/runtime.rs#L4989)
- [`op_js::finish_event_dispatch`](../crates/op_js/src/runtime.rs#L3812)
- [`op_engine::instrument`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L32)
- [`op_paint::PaintCommand`](../crates/op_paint/src/lib.rs#L37)

Narrow pinned original synchronous WPT selection; not representative DOM/Event/visual readiness.

## S44 — Real pinned WPT Events source through original Function.call and native render verdict

Status: **M4.34 original v7 16/16 selected attempted PASS, 3 explicit SKIP**.

```text
op_engine::instrument
op_js::FunctionCall
op_js::call_value
op_js::DomInitEvent
op_js::finish_event_dispatch
op_js::get_property
op_engine::run
op_paint::PaintCommand
```

- [`op_engine::instrument`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L32)
- [`op_js::FunctionCall`](../crates/op_js/src/runtime.rs#L224)
- [`op_js::call_value`](../crates/op_js/src/runtime.rs#L1989)
- [`op_js::DomInitEvent`](../crates/op_js/src/runtime.rs#L274)
- [`op_js::finish_event_dispatch`](../crates/op_js/src/runtime.rs#L3812)
- [`op_js::get_property`](../crates/op_js/src/runtime.rs#L2908)
- [`op_engine::run`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L101)
- [`op_paint::PaintCommand`](../crates/op_paint/src/lib.rs#L37)

Manually selected synchronous WPT smoke only; 19 pinned files, 16 attempted, 3 explicit SKIP; not full conformance.

## S43 — Original EventTarget constructor and handleEvent listeners to native paint

Status: **M4.33a-b standalone EventTarget, shared prototype and callback object delivery**.

```text
op_js::EventTargetConstructor
op_js::is_global_event_target
op_js::dispatch_global_custom_event
op_js::call_isolated_registered_listener
op_js::deliver_lifecycle_listeners
op_js::deliver_element_listeners
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::EventTargetConstructor`](../crates/op_js/src/runtime.rs#L290)
- [`op_js::is_global_event_target`](../crates/op_js/src/runtime.rs#L3617)
- [`op_js::dispatch_global_custom_event`](../crates/op_js/src/runtime.rs#L3611)
- [`op_js::call_isolated_registered_listener`](../crates/op_js/src/runtime.rs#L3741)
- [`op_js::deliver_lifecycle_listeners`](../crates/op_js/src/runtime.rs#L3647)
- [`op_js::deliver_element_listeners`](../crates/op_js/src/runtime.rs#L4913)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Bounded original EventTarget prototype and callback objects; no full WebIDL descriptors, Event subclasses, Shadow DOM or broad pinned WPT Events conformance.

## S42 — Trusted original layout-hit-tested click versus programmatic Element.click through native pixels

Status: **M4.32b original click trust marker and EventInit.composed/readonly flags**.

```text
op_engine::click_at
op_js::dispatch_dom_click_path_with_trust
op_js::DomEventConstructor
op_js::dispatch_lifecycle_event
op_js::dispatch_abort_signal_event
op_js::set_property
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_engine::click_at`](../crates/op_engine/src/lib.rs#L1917)
- [`op_js::dispatch_dom_click_path_with_trust`](../crates/op_js/src/runtime.rs#L4679)
- [`op_js::DomEventConstructor`](../crates/op_js/src/runtime.rs#L261)
- [`op_js::dispatch_lifecycle_event`](../crates/op_js/src/runtime.rs#L3768)
- [`op_js::dispatch_abort_signal_event`](../crates/op_js/src/runtime.rs#L3574)
- [`op_js::set_property`](../crates/op_js/src/runtime.rs#L2957)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Light-DOM events only; no Shadow DOM retargeting, trusted default activation, WebIDL property descriptors or broad WPT Events conformance.

## S41 — Event composedPath and cancelBubble during original DOM dispatch through native paint

Status: **M4.32a active event path snapshots, cleanup and legacy propagation alias**.

```text
op_js::install_element_event_path
op_js::install_global_event_path
op_js::EventComposedPath
op_js::dispatch_custom_event_inner
op_js::dispatch_dom_click_path
op_js::finish_event_dispatch
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::install_element_event_path`](../crates/op_js/src/runtime.rs#L4900)
- [`op_js::install_global_event_path`](../crates/op_js/src/runtime.rs#L3809)
- [`op_js::EventComposedPath`](../crates/op_js/src/runtime.rs#L286)
- [`op_js::dispatch_custom_event_inner`](../crates/op_js/src/runtime.rs#L4989)
- [`op_js::dispatch_dom_click_path`](../crates/op_js/src/runtime.rs#L4607)
- [`op_js::finish_event_dispatch`](../crates/op_js/src/runtime.rs#L3812)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Bounded connected light-DOM paths only; no Shadow DOM composed retargeting, full Event WebIDL descriptors or broad WPT Events conformance.

## S40 — Chronological onclick and lifecycle property handler delivery to original native paint

Status: **M4.31 owned EventTarget property slots share normal registration order**.

```text
op_js::lifecycle_handler_property
op_js::deliver_lifecycle_listeners
op_js::deliver_lifecycle_target
op_js::deliver_element_listeners
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::lifecycle_handler_property`](../crates/op_js/src/runtime.rs#L3626)
- [`op_js::deliver_lifecycle_listeners`](../crates/op_js/src/runtime.rs#L3647)
- [`op_js::deliver_lifecycle_target`](../crates/op_js/src/runtime.rs#L3753)
- [`op_js::deliver_element_listeners`](../crates/op_js/src/runtime.rs#L4913)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Bounded original property handler ordering; no complete WHATWG EventTarget/HTML activation or broad WPT Events coverage.

## S39 — Stable EventTarget callback registration identity through original DOM/native paint

Status: **M4.31 listener tokens distinguish a removed/readded function during dispatch**.

```text
op_js::version_listener_options
op_js::deliver_element_listeners
op_js::deliver_lifecycle_listeners
op_js::bind_dom_node
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::version_listener_options`](../crates/op_js/src/runtime.rs#L3466)
- [`op_js::deliver_element_listeners`](../crates/op_js/src/runtime.rs#L4913)
- [`op_js::deliver_lifecycle_listeners`](../crates/op_js/src/runtime.rs#L3647)
- [`op_js::bind_dom_node`](../crates/op_js/src/runtime.rs#L4246)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Original JS function callbacks only; no listener object interface or full WPT/DOM EventTarget conformance.

## S38 — AbortSignal cancels Promise fetch queues and late network callbacks to original paint

Status: **M4.30c-d original native-signal fetch rejection and late network suppression**.

```text
op_js::abort_signal
op_js::take_text_requests
op_engine::dispatch_text_requests
op_js::complete_text_response_request
op_engine::tick_timers
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::abort_signal`](../crates/op_js/src/runtime.rs#L3275)
- [`op_js::take_text_requests`](../crates/op_js/src/runtime.rs#L1939)
- [`op_engine::dispatch_text_requests`](../crates/op_engine/src/lib.rs#L2954)
- [`op_js::complete_text_response_request`](../crates/op_js/src/runtime.rs#L1950)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Buffered same-origin GET; JS callbacks canceled and late completions dropped but blocking WinHTTP work may finish; no streaming, CORS or non-GET.

## S37 — DOMException AbortSignal timeout/any composition via page-owned task loop

Status: **M4.30b-d original DOMException, bounded timeout scheduler and signal followers**.

```text
op_js::new_dom_exception
op_js::new_abort_signal
op_js::abort_signal
op_js::next_timer_wait
op_js::run_due_timers
op_engine::tick_timers
op_js::deliver_lifecycle_listeners
```

- [`op_js::new_dom_exception`](../crates/op_js/src/runtime.rs#L3274)
- [`op_js::new_abort_signal`](../crates/op_js/src/runtime.rs#L3432)
- [`op_js::abort_signal`](../crates/op_js/src/runtime.rs#L3275)
- [`op_js::next_timer_wait`](../crates/op_js/src/runtime.rs#L3239)
- [`op_js::run_due_timers`](../crates/op_js/src/runtime.rs#L3256)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_js::deliver_lifecycle_listeners`](../crates/op_js/src/runtime.rs#L3647)

No generic iterable AbortSignal.any, timeout >60 seconds, or broad WebIDL DOMException conformance.

## S36 — AbortController signal listener cancellation through original DOM and native paint

Status: **M4.30a bounded native AbortController/AbortSignal and listener options.signal**.

```text
op_js::new_abort_signal
op_js::listener_abort_signal
op_js::remove_aborted_signal_listeners
op_js::dispatch_abort_signal_event
op_js::deliver_element_listeners
op_js::deliver_lifecycle_listeners
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::new_abort_signal`](../crates/op_js/src/runtime.rs#L3432)
- [`op_js::listener_abort_signal`](../crates/op_js/src/runtime.rs#L3473)
- [`op_js::remove_aborted_signal_listeners`](../crates/op_js/src/runtime.rs#L3491)
- [`op_js::dispatch_abort_signal_event`](../crates/op_js/src/runtime.rs#L3574)
- [`op_js::deliver_element_listeners`](../crates/op_js/src/runtime.rs#L4913)
- [`op_js::deliver_lifecycle_listeners`](../crates/op_js/src/runtime.rs#L3647)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

No DOMException default reason, AbortSignal.timeout/any, signal cancellation of fetch/timers, or broad WPT Events conformance.

## S35 — Connected Element event capture/target/bubble through document/window to native paint

Status: **M4.29b bounded original Element global propagation and native click handling**.

```text
op_engine::sync_dom_tree
op_js::element_event_path
op_js::path_reaches_document
op_js::deliver_element_global_capture
op_js::dispatch_custom_event_inner
op_js::dispatch_dom_click_path
op_js::has_dom_click_path_listener
op_engine::dispatch_click
op_paint::build_display_list
```

- [`op_engine::sync_dom_tree`](../crates/op_engine/src/scripts.rs#L165)
- [`op_js::element_event_path`](../crates/op_js/src/runtime.rs#L4170)
- [`op_js::path_reaches_document`](../crates/op_js/src/runtime.rs#L4160)
- [`op_js::deliver_element_global_capture`](../crates/op_js/src/runtime.rs#L4612)
- [`op_js::dispatch_custom_event_inner`](../crates/op_js/src/runtime.rs#L4989)
- [`op_js::dispatch_dom_click_path`](../crates/op_js/src/runtime.rs#L4607)
- [`op_js::has_dom_click_path_listener`](../crates/op_js/src/runtime.rs#L4651)
- [`op_engine::dispatch_click`](../crates/op_engine/src/scripts.rs#L1229)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

64-element ancestry budget, no Shadow DOM, default activation, AbortSignal or broad WPT conformance.

## S34 — Document/window lifecycle and custom EventTarget through original native paint

Status: **M4.29a original document/window listener options, dispatchEvent and error isolation**.

```text
op_js::deliver_lifecycle_listeners
op_js::dispatch_lifecycle_event
op_js::dispatch_global_custom_event
op_js::call_isolated_event_handler
op_engine::apply_dom_operations
op_dom::set_text_content
op_paint::build_display_list
```

- [`op_js::deliver_lifecycle_listeners`](../crates/op_js/src/runtime.rs#L3647)
- [`op_js::dispatch_lifecycle_event`](../crates/op_js/src/runtime.rs#L3768)
- [`op_js::dispatch_global_custom_event`](../crates/op_js/src/runtime.rs#L3611)
- [`op_js::call_isolated_event_handler`](../crates/op_js/src/runtime.rs#L3705)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Element event paths do not yet include document/window; no AbortSignal or official asynchronous WPT harness.

## S33 — Element event listener once/passive error isolation to native pixels

Status: **M4.28b bounded original Element addEventListener options and diagnostics**.

```text
op_js::DomListenerOptions
op_js::deliver_element_listeners
op_js::call_isolated_event_handler
op_engine::active_event_listener_errors
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::DomListenerOptions`](../crates/op_js/src/runtime.rs#L657)
- [`op_js::deliver_element_listeners`](../crates/op_js/src/runtime.rs#L4913)
- [`op_js::call_isolated_event_handler`](../crates/op_js/src/runtime.rs#L3705)
- [`op_engine::active_event_listener_errors`](../crates/op_engine/src/lib.rs#L1807)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Element listener dictionaries only. No AbortSignal or document/window options, official async WPT harness or broad event conformance.

## S32 — Immediate event propagation stop through native DOM pixels

Status: **M4.28a bounded stopImmediatePropagation in original JS**.

```text
op_js::dispatch_dom_click_path
op_js::dispatch_custom_event_inner
op_js::event_immediate_stopped
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_js::dispatch_dom_click_path`](../crates/op_js/src/runtime.rs#L4607)
- [`op_js::dispatch_custom_event_inner`](../crates/op_js/src/runtime.rs#L4989)
- [`op_js::event_immediate_stopped`](../crates/op_js/src/runtime.rs#L3707)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Immediate-stop control only; once/passive and listener exception isolation remain incomplete. External WPT baseline unchanged.

## S31 — Compound DOM selector chains and typed Event dispatch to native repaint

Status: **M4.27 bounded original selectors and EventTarget with pinned WPT Events v5**.

```text
op_js::selector_chain_matches
op_js::query_descendants
op_js::dispatch_custom_event
op_engine::apply_dom_operations
op_dom::append_child
op_paint::build_display_list
```

- [`op_js::selector_chain_matches`](../crates/op_js/src/runtime.rs#L5359)
- [`op_js::query_descendants`](../crates/op_js/src/runtime.rs#L5378)
- [`op_js::dispatch_custom_event`](../crates/op_js/src/runtime.rs#L4944)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::append_child`](../crates/op_dom/src/lib.rs#L227)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Bounded partial Selectors and EventTarget only; pinned WPT DOM/Events v5 is 12 chosen attempted/pass and 3 skips, not a conformance rate.

## S30 — JS in and scoped DOM selectors with programmatic click to native repaint

Status: **M4.26 original VM selectors and event dispatch with WPT DOM v4**.

```text
op_js::comparison
op_js::binary_with_coercion
op_js::query_descendants
op_js::dispatch_dom_click_path
op_engine::apply_dom_operations
op_dom::append_child
op_paint::build_display_list
```

- [`op_js::comparison`](../crates/op_js/src/parser.rs#L2530)
- [`op_js::binary_with_coercion`](../crates/op_js/src/runtime.rs#L2739)
- [`op_js::query_descendants`](../crates/op_js/src/runtime.rs#L5378)
- [`op_js::dispatch_dom_click_path`](../crates/op_js/src/runtime.rs#L4607)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::append_child`](../crates/op_dom/src/lib.rs#L227)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Partial in, simple selectors, static query lists, bounded click only. 11 pinned manually chosen WPT files pass; 3 SKIP. Not full WPT.

## S29 — Live DOM tag search and pinned multi-test WPT DOM smoke to native pixels

Status: **M4.25 bounded tag collection and fail-sticky testharness shim**.

```text
op_engine::instrument
op_engine::run
op_engine::set_html_page
op_js::call_builtin
op_js::elements_by_tag
op_engine::apply_dom_operations
op_paint::build_display_list
```

- [`op_engine::instrument`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L32)
- [`op_engine::run`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L101)
- [`op_engine::set_html_page`](../crates/op_engine/src/lib.rs#L1872)
- [`op_js::call_builtin`](../crates/op_js/src/runtime.rs#L7930)
- [`op_js::elements_by_tag`](../crates/op_js/src/runtime.rs#L2720)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Ten manually selected original source WPT fixtures, 11 test callbacks, 3 skips; partial live tag collections, not full DOM.

## S28 — Live HTMLCollection and original pinned WPT DOM fixtures through native pixels

Status: **M4.24 limited WPT DOM smoke v2 and retained Element.children**.

```text
op_engine::instrument
op_engine::run
op_js::get_property
op_js::dom_html_collection_object
op_engine::apply_dom_operations
op_dom::remove_child
op_paint::build_display_list
```

- [`op_engine::instrument`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L32)
- [`op_engine::run`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L101)
- [`op_js::get_property`](../crates/op_js/src/runtime.rs#L2908)
- [`op_js::dom_html_collection_object`](../crates/op_js/src/runtime.rs#L5334)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::remove_child`](../crates/op_dom/src/lib.rs#L319)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Seven manually scoped real WPT DOM fixtures, three explicit skips; no official WPT compliance score.

## S27 — Pinned upstream WPT DOM fixture through original JS and native paint

Status: **M4.23 fixed original WPT file with scoped synchronous harness adapter**.

```text
op_engine::instrument
op_engine::run
op_engine::set_html_page
op_js::get_property
op_engine::apply_dom_operations
op_dom::remove_child
op_paint::build_display_list
```

- [`op_engine::instrument`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L32)
- [`op_engine::run`](../crates/op_engine/src/bin/wpt_dom_probe.rs#L101)
- [`op_engine::set_html_page`](../crates/op_engine/src/lib.rs#L1872)
- [`op_js::get_property`](../crates/op_js/src/runtime.rs#L2908)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::remove_child`](../crates/op_dom/src/lib.rs#L319)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Exactly one original upstream WPT file attempted; limited harness, three explicit skips, not a full WPT score.

## S26 — Live NodeList and DOMTokenList style mutations to native pixels

Status: **M4.22 retained JS DOM references, ordered operations and CSS recascade**.

```text
op_engine::render_html
op_js::get_property
op_js::call_builtin
op_engine::apply_dom_operations
op_dom::replace_child
op_css::compute_styles
op_paint::build_display_list
```

- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_js::get_property`](../crates/op_js/src/runtime.rs#L2908)
- [`op_js::call_builtin`](../crates/op_js/src/runtime.rs#L7930)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::replace_child`](../crates/op_dom/src/lib.rs#L300)
- [`op_css::compute_styles`](../crates/op_css/src/lib.rs#L24)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Limited bounded live NodeList, DOMTokenList and CSSStyleDeclaration only, not broad WPT DOM/CSSOM compliance.

## S25 — DOM removal and attributes trigger style recascade and native paint

Status: **M4.21 actual DOM and CSS update**.

```text
op_engine::render_html
op_js::call_builtin
op_js::take_dom_operations
op_engine::apply_dom_operations
op_dom::insert_before
op_css::collect_author_styles_with_linked
op_css::compute_styles
op_paint::build_display_list
```

- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_js::call_builtin`](../crates/op_js/src/runtime.rs#L7930)
- [`op_js::take_dom_operations`](../crates/op_js/src/runtime.rs#L4597)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::insert_before`](../crates/op_dom/src/lib.rs#L228)
- [`op_css::collect_author_styles_with_linked`](../crates/op_css/src/lib.rs#L32)
- [`op_css::compute_styles`](../crates/op_css/src/lib.rs#L24)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Initial bounded DOM subset, not full WPT or CSSOM.

## S24 — DOM element creation and attachment through original VM to native paint

Status: **M4.20 original VM pending DOM operations and authoritative tree**.

```text
op_engine::render_html
op_js::call_builtin
op_js::take_dom_operations
op_engine::apply_dom_operations
op_dom::append_child
op_css::compute_styles
op_layout::layout_document_with_backgrounds_and_resources
op_paint::build_display_list
```

- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_js::call_builtin`](../crates/op_js/src/runtime.rs#L7930)
- [`op_js::take_dom_operations`](../crates/op_js/src/runtime.rs#L4597)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_dom::append_child`](../crates/op_dom/src/lib.rs#L227)
- [`op_css::compute_styles`](../crates/op_css/src/lib.rs#L24)
- [`op_layout::layout_document_with_backgrounds_and_resources`](../crates/op_layout/src/lib.rs#L635)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Initial bounded createElement/appendChild/id/textContent only, with missing general DOM methods.

## S23 — Native standard String and Array methods to DOM text repaint

Status: **M4.19 original VM builtins / SyntaxError**.

```text
op_engine::render_html
op_js::install_standard_primitives
op_js::call_builtin
op_js::get_property
op_dom::set_text_content
op_paint::build_display_list
```

- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_js::install_standard_primitives`](../crates/op_js/src/runtime.rs#L1407)
- [`op_js::call_builtin`](../crates/op_js/src/runtime.rs#L7930)
- [`op_js::get_property`](../crates/op_js/src/runtime.rs#L2908)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

Existing text DOM only; no insertion, lone UTF-16 surrogates or generic array-like methods.

## S22 — Page script typeof and ternary through native DOM repaint

Status: **M4.18 original JS syntax and standard static helpers**.

```text
op_js::tokenize
op_js::conditional
op_js::compile_program
op_engine::render_html
op_js::typeof_value
op_js::call_builtin
op_dom::set_text_content
op_paint::build_display_list
```

- [`op_js::tokenize`](../crates/op_js/src/lexer.rs#L119)
- [`op_js::conditional`](../crates/op_js/src/parser.rs#L892)
- [`op_js::compile_program`](../crates/op_js/src/bytecode.rs#L166)
- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_js::typeof_value`](../crates/op_js/src/runtime.rs#L2597)
- [`op_js::call_builtin`](../crates/op_js/src/runtime.rs#L7930)
- [`op_dom::set_text_content`](../crates/op_dom/src/lib.rs#L469)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)

No complete modern ECMAScript, DOM or test harness support; v2 65/179 attempted with 110 explicit SKIP.

## S21 — Browser page boxed primitive and ToPrimitive to native paint

Status: **M4.17 implemented; Test262 Runtime v1 82/91**.

```text
op_engine::render_html
op_js::install_standard_primitives
op_js::box_primitive
op_js::construct_value
op_js::coerce_to_primitive
op_js::binary_with_coercion
op_js::apply_binary
op_paint::build_display_list
op_js::evaluate
```

- [`op_engine::render_html`](../crates/op_engine/src/lib.rs#L1838)
- [`op_js::install_standard_primitives`](../crates/op_js/src/runtime.rs#L1407)
- [`op_js::box_primitive`](../crates/op_js/src/runtime.rs#L2536)
- [`op_js::construct_value`](../crates/op_js/src/runtime.rs#L7434)
- [`op_js::coerce_to_primitive`](../crates/op_js/src/runtime.rs#L2555)
- [`op_js::binary_with_coercion`](../crates/op_js/src/runtime.rs#L2739)
- [`op_js::apply_binary`](../crates/op_js/src/runtime.rs#L2858)
- [`op_paint::build_display_list`](../crates/op_paint/src/lib.rs#L100)
- [`op_js::evaluate`](../crates/op_js/src/bin/test262_runtime_probe.rs#L200)

91-case legacy arithmetic/equality suite; no strict mode, eval, Date, Symbol, or modern ES full semantics.

## S6 — WPT image comparison and reporting

Status: **Strict and opt-in fuzzy reports**.

```text
op_browser::different_pixels
op_browser::within_wpt_fuzzy
op_platform_win::render_display_list_to_bgra
```

- [`op_browser::different_pixels`](../crates/op_browser/src/bin/wpt_probe.rs#L200)
- [`op_browser::within_wpt_fuzzy`](../crates/op_browser/src/bin/wpt_probe.rs#L133)
- [`op_platform_win::render_display_list_to_bgra`](../crates/op_platform_win/src/lib.rs#L139)

Strict Static: 197/200; metadata-aware Static: 198/200; two Rec.2020 fixtures remain known mismatches.

## S68 — All-collection GC pauses and native DOM stress

Status: **G3 partial: bounded pause histogram, timer/DOM profiles, native arena occupancy**.

```text
op_js::collect_if_needed_at_idle
op_js::JsGcPauseHistogram
op_engine::active_script_gc_telemetry
op_engine::active_document_node_slots
op_engine::main
```

- [`op_js::collect_if_needed_at_idle`](../crates/op_js/src/runtime.rs#L6582)
- [`op_js::JsGcPauseHistogram`](../crates/op_js/src/runtime.rs#L701)
- [`op_engine::active_script_gc_telemetry`](../crates/op_engine/src/lib.rs#L1786)
- [`op_engine::active_document_node_slots`](../crates/op_engine/src/lib.rs#L1761)
- [`op_engine::main`](../crates/op_engine/src/bin/gc_stress_probe.rs#L107)

Percentiles are bucket upper bounds. Native Document nodes are not reclaimed; no 30-minute Windows plateau or real-network/navigation proof.

## S69 — Native DOM binding and recoverable staging quota

Status: **G3 partial: preserve connectivity, canonical native tree edges and bounded uncommitted identities**.

```text
op_js::allocate_virtual_dom_node
op_engine::apply_dom_operations
op_js::bind_dom_node
op_js::collect_if_needed_at_idle
```

- [`op_js::allocate_virtual_dom_node`](../crates/op_js/src/runtime.rs#L4509)
- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_js::bind_dom_node`](../crates/op_js/src/runtime.rs#L4246)
- [`op_js::collect_if_needed_at_idle`](../crates/op_js/src/runtime.rs#L6582)

Authoritative native Document storage remains append-only; staging quota recovery does not reclaim the native arena.

## S70 — Native DOM tracing, generational recycling and weak cache cleanup

Status: **G3 partial: JS-validated native tree sweeping with parser lifetime barrier**.

```text
op_engine::apply_dom_operations
op_engine::collect_at_idle
op_js::native_dom_roots
op_dom::collect_garbage
op_js::forget_collected_native_nodes
op_engine::prune_native_resources
op_engine::main
```

- [`op_engine::apply_dom_operations`](../crates/op_engine/src/scripts.rs#L239)
- [`op_engine::collect_at_idle`](../crates/op_engine/src/scripts.rs#L430)
- [`op_js::native_dom_roots`](../crates/op_js/src/runtime.rs#L4531)
- [`op_dom::collect_garbage`](../crates/op_dom/src/lib.rs#L554)
- [`op_js::forget_collected_native_nodes`](../crates/op_js/src/runtime.rs#L4548)
- [`op_engine::prune_native_resources`](../crates/op_engine/src/lib.rs#L1020)
- [`op_engine::main`](../crates/op_engine/src/bin/gc_stress_probe.rs#L107)

Preserves complete retained native components; no mid-parser or in-flight native JS collection. Short synthetic Linux profile is not the 30-minute Windows/full browsing gate. Native pauses exclude subsequent metadata/cache pruning.

## S74 — Opt-in live public websites through original browser render path

Status: **Diagnostics implemented, modern web conformance NOT established**.

```text
op_browser::run
op_engine::navigate
op_engine::tick_timers
op_platform_win::render_display_list_to_bgra
op_browser::bmp_from_bgra
```

- [`op_browser::run`](../crates/op_browser/src/bin/live_site_probe.rs#L117)
- [`op_engine::navigate`](../crates/op_engine/src/lib.rs#L3121)
- [`op_engine::tick_timers`](../crates/op_engine/src/lib.rs#L3026)
- [`op_platform_win::render_display_list_to_bgra`](../crates/op_platform_win/src/lib.rs#L139)
- [`op_browser::bmp_from_bgra`](../crates/op_browser/src/bin/live_site_probe.rs#L68)

Only anonymous direct navigation, 1-second settles, screenshots and aggregate counters. Live-site content changes, sites may block automated loading, and this is not an interaction or visual-fidelity pass.

## S75 — Public-site JavaScript diagnostics drive conforming bitwise operators

Status: **Bounded per-page diagnostics implemented; bitwise expression subset tested, sites remain incomplete**.

```text
op_engine::ParserScriptRunner
op_engine::active_script_diagnostics
op_browser::script_diag_
op_js::Caret
op_js::bitwise_xor
op_js::to_int32
op_js::apply_binary
```

- [`op_engine::ParserScriptRunner`](../crates/op_engine/src/scripts.rs#L476)
- [`op_engine::active_script_diagnostics`](../crates/op_engine/src/lib.rs#L1755)
- [`op_browser::script_diag_`](../crates/op_browser/src/bin/live_site_probe.rs#L242)
- [`op_js::Caret`](../crates/op_js/src/lexer.rs#L100)
- [`op_js::bitwise_xor`](../crates/op_js/src/parser.rs#L2491)
- [`op_js::to_int32`](../crates/op_js/src/runtime.rs#L14370)
- [`op_js::apply_binary`](../crates/op_js/src/runtime.rs#L2858)

Only initial parser-script diagnostics are enumerated; callbacks/timers require broader tracing. Successful parsing of individual bitwise operators does not imply the modern Google/Pikabu scripts now work.

See [CODE_SLICES.md](CODE_SLICES.md) for full engineering notes.
