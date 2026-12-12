# Navigation

## Browse on Windows

Run `target\release\op_browser.exe` without arguments. The local new tab shows six shortcuts. Enter a domain such as `example.org` or type a phrase in either field. For an ambiguous search, prefix the phrase with `?`. The address bar adds HTTPS for ordinary domains and HTTP for loopback hosts. Explicit URLs, file paths and the command line still work. The native start page makes no background requests. Confirming a search sends the UTF-8 query to DuckDuckGo's HTML service.

| Action | Controls |
| --- | --- |
| Focus the address | Ctrl+L, Ctrl+K, Alt+D or F6 |
| New, close, reopen | Ctrl+T, Ctrl+W or Ctrl+F4, Ctrl+Shift+T |
| Switch | Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 through Ctrl+8, Ctrl+9 for last, or the window menu |
| Open a link in the background | Ctrl+click or middle-click |
| Back, forward, reload | Alt+Left, Alt+Right, F5 or Ctrl+R |
| Return home | Alt+Home or the house button |
| Add or remove a bookmark | Ctrl+D or the star |
| Find in page | Ctrl+F, Enter or F3 for next, Shift for previous, Escape to close |
| Scroll the document | Wheel, right-hand thumb, arrows, Page Up, Page Down, Space, Home and End |

Up to 16 tabs keep their own history, page, scroll offset and address draft. Closing the last tab exits. Reopening uses up to ten recent destinations from this session and loads each afresh. It excludes data documents and never replays a saved form body. Find works within individual painted text runs, up to 5,000 matches. A phrase split across multiple runs can be missed.

The menu shows saved HTTP and HTTPS links. Only explicit bookmarks are persisted, in `%LOCALAPPDATA%\OPBrowser\bookmarks.txt`. A bookmark includes the entire URL, including any query string. The six most recent can appear as shortcuts. The limit is 128 entries. Restart to pick up changes made by another window. There is no session restore on startup.

Open [the local form](../examples/forms/choices.html) to try a meeting point. Click the dropdown or use Tab followed by arrows, Home or End. Space or Enter requests the native menu. It shows at most 1,024 options. Live selection affects form submission and JavaScript reads of value and selectedIndex. Multiple selection, listboxes and programmatic selection setters remain incomplete.

For the original CSS demonstration, open [the engine tour](../examples/browser/engine-tour.html). The offline `--shell-smoke-test` exercises two real workers, history, closing a tab and draft preservation.

## Checkboxes, radio groups and required fields

Open [Boat trip](../examples/forms/choices.html) in the native browser. Click the evening label, choose the audio guide and try submitting without confirming. The first missing field receives a message. Confirm and submit again to see the meeting time and the reminder about headphones. This page works offline.

Tab visits the radio group. Arrow keys move the selection and Space activates a focused choice. Scripted clicks can be canceled. Accepted changes reach both JavaScript and URL-encoded form submission. The engine checks required values and honors novalidate and formnovalidate. Reset, indeterminate state, accent-color and the full validity API are still pending.

## Try a server-rendered page

With PHP CLI installed, start the example server from the repository root.

    php -n -S 127.0.0.1:8765 -t examples/php/routes

Open `http://127.0.0.1:8765/index.php` in OPBrowser. Enter a meeting place and press Enter. The GET result offers a second form. Enter a note and submit it. The POST response shows both values. Reload returns to the first form without sending the note again. The example stores nothing. Stop the local server with Ctrl+C.

To exercise the same workflow automatically, run these Windows commands. The driver starts its own temporary server and shuts it down on exit. Use `--php` with the full path if PHP is outside PATH.

    cargo build -p op_engine --example php_forms
    python tools/php_smoke.py

The example uses [server-side PHP](../examples/php/routes/index.php). OPBrowser receives HTML and never starts a PHP interpreter for a page. Forms support same-origin HTTP(S) targets in the current window, including submitter overrides, canceled events, UTF-8 URL encoding and repeated names. The encoded data limit is 64 KiB. POST redirects are rejected. File upload and multipart remain pending. Checkbox and radio controls submit their live checked state. Select uses DOM option attributes.

### Disclosure controls

Click the first summary or focus it and press Enter. Opening one route segment closes the other segment with the same nonempty name. Collapsed content stays in the DOM. Native toggle events report oldState and newState synchronously. Programmatic updates reflect the open attribute without queued toggle events. A missing summary has no synthetic label yet.

## Page clipboard shortcuts (23 October 2026)

On the document surface, Ctrl+C/X/V operates on the original focused input/textarea selection through native Windows Unicode clipboard APIs and OPBrowser's DOM editor, after cancelable JavaScript keydown. The native address-bar EDIT retains its own Windows clipboard behavior. Cut and paste use original beforeinput/input handling; a page preventing keydown blocks the default. Password copying is disabled; readonly fields can be copied but not edited. ClipboardEvent JavaScript APIs are not implemented.

## Page typing distinct from address-bar input (20 October 2026)

Windows native toolbar address remains a real separate EDIT child; page HWND WM_CHAR is routed only to the original browser's currently focused HTML input/textarea. Unicode characters, including surrogate-pair emoji, are sent after cancelable keydown, while controls such as Backspace/Delete/Enter work through the existing DOM keyboard path. This prevents typing into a web form from changing the browser address. `examples/forms/index.html` exercises it.

## Native keyboard events gate Tab and Enter defaults (20 October 2026)

Page keydown/keyup now passes through native Windows input -> ordered browser worker -> original cancelable JavaScript DOM KeyboardEvent path. If keydown listeners preventDefault, neither Tab moves focus nor Enter activates a link; keyboard event DOM changes remain. Without cancelation, Tab/Shift+Tab scrolls focused elements into view and Enter runs trusted click/default navigation, updating the address/history. Mouse focus changes update document.activeElement and dispatch focus events before click. Ctrl+L, F5 and entering a URL in the toolbar remain handled separately by native chrome.

## Keyboard focus reveal and browser viewport (20 October 2026)

Tab and Shift+Tab still follow native DOM/tabindex order. Their selected target now scrolls into view through original nested CSS overflow containers and then the Windows root document, without altering hit-test clipping or navigation history. The worker passes optional focus document coordinates only alongside the keyboard-focus repaint. Native Enter hyperlink default activation and the toolbar address field remain unchanged. Focus transitions invoke JS blur/focusout/focus/focusin listeners with normal capture/bubble phases; keydown/keyup support is still pending.

## Keyboard Enter on focused anchors (20 October 2026)

When the page's native Windows window has focus, Tab and Shift+Tab move across valid connected DOM focus targets, and Enter activates the current focused anchor using the original browser trusted cancelable click path. JavaScript can prevent the default hyperlink navigation; href is read after the handler runs. If navigation occurs, the worker treats the new address/history as a loaded page instead of an in-place reflow. Enter in the URL field continues to submit the typed address, not activate the page link. Clicking the viewport restores focus to the page HWND. No automatic offscreen-focus scroll or full keyboard DOM event system yet.

## Native hyperlink default action honors JavaScript cancellation (20 October 2026)

Real Win32 painted-text and linked-image activation now verifies the topmost source-DOM anchor, dispatches one trusted cancelable `click` with the original JavaScript event path, and navigates only when the event is not canceled. This lets client-side click handlers intercept anchors without unwanted full-page navigation. DOM changes from listeners are preserved on canceled clicks. Distinct native controls for Back, Forward and typed-URL navigation are unaffected. Script-initiated `Element.click()` default navigation, clicked anchor mutations, and keyboard activation remain P0 tasks.

The native window connects each tab to an independent engine history. The [navigation example](../examples/navigation/index.html) demonstrates relative links on disk.

## State

NavigationState stores:

- an ordered list of NavigationEntry values;
- the current history index;
- the original request string;
- the normalized loaded address;
- the loaded MIME type.

## Operations

Engine exposes:

- navigate(source): loads/renders and commits a new history entry;
- follow_link(href): resolves against the last successfully loaded document address,
  then performs normal navigation;
- go_back(): reloads the previous historical request;
- go_forward(): reloads the next historical request;
- reload(): reloads the current request without adding a history entry.
- reflow(): rebuilds layout/paint from retained DOM/images without fetching or
  changing history; resize input invokes this on the same worker.

## Invariants

History mutation is commit-after-success. A failed load does not create a broken
history entry or change the current index.

A new navigation after going Back discards the old forward branch, matching normal
browser-session behavior.

Back, forward and reload do not create duplicate entries.

## Native event path

The UI thread handles native shortcuts and the tab strip. Each worker serializes its own engine commands, sends a result on a channel and posts a window wake-up. The startup page has an inert history entry. Hidden tabs retain a frame and can finish loading. Closing a tab drops its receiver path in the UI. An outstanding synchronous fetch may still run until completion or timeout.

Back, Forward and Reload buttons reflect the active tab. A failed navigation leaves the previous page and history intact. The status area shows loading, errors, link targets and the negotiated protocol when hovering over the address icon.

## Current limits

Ordinary clicks open links in the current tab. Inline link spans survive line wrapping. Native hit regions are measured
from painted glyphs, adjusted for scroll and cleared on display replacement.
Relative network links use the final response URL, including redirects on reload;
local pages support relative filesystem links. Unsupported schemes show a load
error and preserve the previous page. They never launch another application.

PNG/JPEG/GIF/BMP images and image links now participate in the same worker/history
path; see [Image Loading](Image-Loading.md) for bounds and
[Inline Layout](Inline-Layout.md) for mixed text/image lines.
CSS and JavaScript remain future work. Fragment-only links reload without anchor
scrolling; HTML base elements and target/download behavior remain future work.
Resizing moves controls immediately and reflows retained page data after a 120 ms
pause. It preserves address edits and pixel scroll within the new bounds, rebuilds
link hit regions and changes no history. See [Page Reflow](Page-Reflow.md).

All standard named/numeric references decode in href attributes before layout,
so links such as `?a=1&amp;b=2` navigate to `?a=1&b=2`.
Back/Forward fetch the historical request again; there is no page cache yet.
