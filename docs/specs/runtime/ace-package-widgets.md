# ACE package widget projection

The AV desktop package bridge and the A2Vue package SFC generator consume the
checked AGE view tree. The interactive Widgets Gallery previews use their
original page sources. The desktop bridge projects these previews to Iced
controls. A2Vue projects the same source tags to Vue and DOM controls.

| Source controls | Behavior |
|---|---|
| `accordion`, `accordion-item`, `accordion-trigger`, `accordion-content` | A single-selection group opens at most one item. Opening another item closes the previous one. A collapsible group can close its active item. |
| `collapsible`, `collapsible-trigger`, `collapsible-content` | The trigger updates the open value. The content is visible while open. The trigger exposes the same expanded state. |
| `scroll` and bounded elements with `overflow-y-auto`, `overflow-x-auto` or `overflow-auto` | The viewport scrolls on its declared axes. Moving inside the viewport moves its own content. |
| `pagination` navigation and item slots | Navigation uses the declared numbered items and previous/next controls. The current page starts at 1 by default, respects the last page derived from the total and page size, and is reflected on the matching visible page item. The existing ellipsis stays in place. |
| `progress` | The value is readable and the visible fraction uses the declared maximum, defaulting to 100. |
| `slider` | The value uses the declared minimum, maximum and step. Pointer and keyboard updates respect those bounds. The default range and step are 0 to 100 and 1. |

AV keeps the preview state with the live package session and widget instance.
A routed Vue page keeps its state for the duration of its mount. Closing a
session and reopening its original entry restores its initial controls.

For the Windows Iced preview window, UI Automation exposes disclosure states,
pagination's current page, the read-only progress value and the slider's
current value and range. Closed disclosure contents leave the focus order and
accessibility tree. Actions are revalidated against the active session and
its current controls. The equivalent Vue state uses DOM
ARIA and the native HTML range and progress properties.

The VM [PaginationControl](../ui/pagination.md) is a separate higher-level
package. [ACE route-page loading](ace-route-page-loading.md) defines the
package page lifetime.

## Routed layout previews and built-in controls

The layout previews use the authored view tree. Grid columns, gaps and spans
resolve against the current viewport. Responsive visibility applies before
native controls enter the focus list. A hidden native subtree and a display
element with no text value preserve the alignment of following AV observations.
Fixed native preview sizes respect an authored minimum size. Native containers
apply negative margins before sibling painting in source order.

Literal composite pages use the registered controls of the destination
renderer after AGE checks the view. The Iced page keeps disclosure and input
state with its own session. Select displays the authored placeholder before
a choice and after a new page mount. The Vue page keeps those states in its
mounted controls. A sidebar used as a preview occupies a viewport inside its
page, so it does not capture the shell's navigation.

The literal `/navigationmenu` page uses the authored menu, trigger, content
and links. Arrow keys move between top-level controls and into open content.
Escape closes the content and restores focus to its trigger. Closed content
leaves the focus order. Iced keeps the menu state in the routed page session
and rejects actions from a released session. A2Vue uses the registered Vue
NavigationMenu controls and preserves each `href`. Activating a same-page
fragment in a Vue hash-routed app keeps the current route and updates the
fragment. Leaving the page releases the mounted controls in both hosts.

Checked Iced `input` and `textarea` controls submit text through the active
page session and frame revision. Multiline editor buffers belong to their
native widget trees and are released with those widgets.

Native editors have distinct keys per page session, widget instance and
source element. Closing a page releases those native editors and its public
ImageSurface tickets. Checked local image references resolve within the
canonical front public directory. An unresolved or out-of-root reference
shows the missing-image state. ImageSurface consumes a media ticket for a
public raster. The Vue product copies public files into its build.

## Checked editor, menubar, dialog, tree and file-dialog controls (PLAN-120)

A checked `code_editor` (also accepted as `code-editor`) owns one native
editor per source element. Its identity is the element key (`key` attribute
or loop key) passed through `code_editor::storage_key`; the `code_editor_*`
builtins address the same registry entry, so a handler reads back the text of
the editor the frame rendered. `content` seeds the registry text on each
build, deduplicated against the last external value: re-pushing the same
content leaves a live edit alone, while a changed content or a new
`code_editor_set_text` value replaces the buffer. A content change delivers
the element's `oninput` target as an editor-change input; only editor elements
accept that input kind, and an ordinary click on the same target stays a
stale action. Cursor changes deliver `oncursor` without payload. A missing
editor key makes `code_editor_text` fail by name (`no editor registered for
key`) instead of returning empty text; `code_editor_set_text` may create the
instance before the element is built, which is how a new tab seeds its
buffer. Closing the session discards late input.

The declarative `menubar` family renders as a trigger button and a popover of
its items. The trigger toggles its own menu; an outside press closes the menu
whose popover dismisses, and any checked click (including an editor cursor
change, which is routed as a click) closes every menu of the instance.
`menubar-item` and `menubar-checkbox-item` are buttons (the checkbox item
prefixes its tick from the current evaluated `checked` value);
`menubar-separator` draws a separator. An item click dispatches its authored
`onclick` through the checked event target.

`alert-dialog` and `dialog` render as modals over the window. An alert dialog
does not dismiss on an outside press; a `dialog` closes through its `onclose`
target on an outside press unless `closeOnOutside: false`, while Escape still
publishes `onclose` in both cases. `alert-dialog-action` and
`alert-dialog-cancel` are buttons that dispatch their `onclick`; the
remaining dialog content stays in place.

A `dialog` that binds nothing (its evaluated `open` is not `true` and the
element carries no `onclose` handler) and has a `dialog-trigger` child is
trigger-driven instead (PLAN-132): its subtree stays registered while closed, the
trigger stays in the flow and toggles the host-side open state (keyed like a
sheet), `dialog-content` is a viewport-centred modal panel, and
`dialog-close` is a button that toggles the same state. Nothing is dispatched
on close; the bound form above keeps its `onclose` contract.

The `TreeView` and `FileDialog` package components mount as child widget
instances. The parent supplies their declared props: `nodes`, `expanded`,
`selected` and `on_toggle`/`on_select` for TreeView; `open`, `selectionMode`,
`defaultFileName`, `initialDirectory` and `onaccepted`/`oncancelled`/`onerror`
for FileDialog. A row or chevron click and a dialog key or button dispatch the
package's authored handler; its outbound result reaches the parent handler
named by the event property. Removing the instance discards events from the
released child session.

The checked FileDialog keeps the package's own mailbox contract: the component
writes `fd_command` JSON from its authored handlers and reads `fd_view`/
`fd_event` back. The Iced host owns one dialog model per mounted instance,
parses each new `fd_command`, and writes the projection and one pending
terminal event into the instance's model before the next composition; the
package's timer tick then delivers `accepted`/`cancelled`/`error` as its
declared outbound event. A remounted instance starts a fresh model and a
released instance discards its mailbox. The host reads and writes those
modeled scalar fields through the checked session's child-instance state
access; that access is a host capability, not a language surface. The package's
authored command stream is authoritative: the host does not sample the parent
`open` prop itself, because the package's own tick derives open and cancel
commands from that prop.

A2Vue emits the same control tags into the checked application SFC: the
editor and alert dialog as element literals, the menubar family (`menubar`,
`menubar-menu`, `menubar-trigger`, `menubar-content`, `menubar-item`,
`menubar-checkbox-item`, `menubar-separator`, `menubar-label`), `toolbar`,
`badge`, `popover`, and the `TreeView`/`FileDialog` component slots, under one
application-level Store binding. The generated project also installs the
browser face of `widget.host/1` (`src/lib/widgetHost.ts`,
`globalThis.__a2xWidgetHost`) with a virtual project tree over
`__AUTO_UI_FILES`; `code_editor` elements mount CodeMirror and register with
`editorBridge` (`globalThis.__a2xEditorHost`). `text` cells and string children
resolve `${.model.field}` templates (dot paths, `st_`-prefixed store fields)
against the owner model at render time; unresolved paths render empty and
loop-variable forms are not expanded (narrower than Aura's full resolver).
The FileDialog mailbox is driven in the browser by the generated view's
`pumpFileDialogs` (100 ms) with the Iced host's read-path projection schema;
`accepted`/`cancelled` reach the parent through the same site channel, while
the overwrite-confirmation and invalid-command error arms remain desktop-only
(named hold). Menubar menus close on item activation, an outside press and
Escape. The V-04 gate asserts mount, menubar dismissal, save-dialog confirm
(files written through the virtual host) and cancel.

### Browser APE resource host on CodeMirror (PLAN-1201, SD-02)

`editorBridge.ts` (`globalThis.__a2xEditorHost.ape`) and both Vue CodeMirror mounts (`checked_widget_view.js` and `CodeEditor.vue`, resolving `editorKey` or `data-editor-key`) support bounded `editor.syntax/v1` `resource` packages when configured via `globalThis.__AUTO_UI_APE` or `ape.configure(...)` (zero network requests when disabled, empty, or unmatched suffix). Catalog and payload URLs enforce same-origin (`location.origin`, rejecting `..`/`\`/`:`) before cache lookup, verify SHA-256 (`crypto.subtle.digest`) and resource limits (8 KiB / 64 rules / 128 KiB doc / 4096 tokens), map UTF-8 byte tokens to both UTF-16 and CodeMirror's 1-unit-per-newline coordinates (`utf8TokensToUtf16Ranges` / `utf8TokensToCm6Ranges`, verified against non-BMP surrogate pairs, combining marks, and CRLF), and apply `.ape-tok-*` decorations via `StateEffect`/`StateField` with generation staleness checks so edits, selection, and undo survive updates, rollbacks, and uninstalls. `source` and `abc` payloads are rejected with named `ape.compatibility`.

## Chart geometry and interaction

Checked package views can render SVG chart geometry built from the current
widget model. Each mounted chart keeps its pointer and legend state within its
own widget instance. Child event bindings deliver the declared payload to
their parent instance. Pointer leave clears the transient hit and keeps the
legend selection. A disconnected view discards late input.

A `mouse-area` with a finite, positive `coords: WxH` uses that logical extent
for pointer coordinates. Each host scales pointer coordinates from its hit
box to the declared extent. In Iced, an absolute mouse area pinned to every
edge at zero fills its enclosing stack along any axis without an explicit
size. For a moving pointer with logical coordinates and no explicit size,
the hit rectangle uses the SVG's centered aspect-preserving fit. Moving into
the surrounding margin leaves that hit rectangle. In an absolutely positioned
Vue element with `coords`,
arbitrary pixel width, height and edge-offset utilities are resolved against
the declared extent. This keeps the FlowDiagram hit boxes and tooltip aligned
with its SVG view box when the browser resizes the widget.

An AreaChart or BarChart with no rows produces no data geometry. A subsequent
nonempty input regenerates the paths or bars. The DonutChart empty state keeps
its neutral ring, and LineChart draws no series for an empty input.

A checked Iced route shell receives a bounded window viewport. Its authored
scroll surfaces, including `sidebar_content`, constrain the viewport and
let their contents scroll. The shell's responsive visibility controls apply
to the sidebar and mobile navigation.

## Gallery trees and File Manager controls

The original `/filetree` page publishes nested nodes and their badge labels.
Each branch owns its expansion state. The original `/treeview` page receives
controlled expansion and selection values and publishes the checked node ID.
Closing and reopening either page restores its authored defaults. Events
from an earlier mount are discarded.

The native File Manager uses a window-bounded fullscreen root, with authored
scroll regions and a responsive grid. Vue keeps the checked model and its
event targets for each mounted instance. Child widgets publish typed actions
to their current parent. Focus requests apply to the control in the committed
frame.

The standalone Windows Iced host uses the original pointer-message time and
the Windows double-click interval. The modal overlay handles each press
before the underlying view receives any unconsumed press. A queued double
click can survive a selection redraw if it still identifies the same keyed
item, instance and checked action.

## Carousel in the gallery

A mounted Carousel keeps its own position. Previous and Next advance within its item range. A vertical track responds to vertical drags and keeps its position on a horizontal drag. Looping wraps at the bounds. Leaving the route releases the mounted state, and reopening the page restores its authored starting position.

The generated Vue `/carousel` route uses the original gallery pages and authored item data. Dragging and arrow keys follow the declared axis. The loop option governs how the track moves at its bounds. At both wide and narrow widths, the viewport clips the track to its visible area. Leaving and reopening the route mounts a fresh Carousel at its authored starting position.

## Controlled media and playback (PLAN-116)

The checked Iced package projects a `video` control into its media engine.
Time, duration, playback state, end and error reports go to the current
binding for the same continuously mounted source. A source change or a
disappearing binding discards reports from the earlier binding, including
after the same source is mounted again. The desktop engine waits for the
requested file to load before publishing its time, duration, and playback
state. It attributes end and error events to the corresponding load request.
After natural end, the current binding still receives its pause response.
Clearing the authored source stops playback and discards outstanding reports.
Restoring the same source starts a fresh load.
A `progress` control with `onseek`
sends a seek fraction. The display-only control shows its current value
relative to its declared maximum.

A video control without an authored `key` owns one media runtime. The runtime
is created when the control is first prepared for rendering and released, in
the engine's documented teardown order, when the last widget state that drew
to it is dropped, as on closing the session. A page that replaces another
page at the same tree position keeps that widget state and therefore its
runtime; the engine is then reused for the new source. A control
with a `key` shares one runtime with every mount of the same key in the
session and keeps it across mounts; that runtime is not released when the
session closes. In the Vue checked widget view a `video` control is the HTML
`video` element driven by `src`, `controls`, `paused`, `muted`, `volume`,
`rate`, `position` and its label; media events are not reported back to the
model there.

On the Iced host, a `video` control with `controls` renders a host control bar
above the video surface, at the top of the video area: play/pause, a clickable
progress track, the elapsed and total time, and a mute toggle. The bar's
commands drive the media engine
directly. They are applied after the authored downlink of the frame and do not
overwrite the applied authored values, so a later change of the authored
`paused`, `position` or `muted` still takes over through the ordinary
difference. The displayed time and progress come from the engine snapshot
published during rendering and can lag one view rebuild. The channel is keyed
by the authored `key`, otherwise by the source, and is dropped lazily when a
later lookup finds no control referencing it. A click on the track seeks to the
clicked fraction of the declared duration; an unknown duration seeks to zero.
Two controls without an authored `key` that share one source share that
channel: the first prepared control consumes the commands and the displayed
snapshot follows the last publisher. An authored `key` separates them.

The host environment variable `AUTO_MEDIA_ORIGIN_MAP` (`from=to;from=to`,
opt-in) rewrites the origin of a `video` source on the checked package view
of the Iced host: a source that starts with `from` is served from `to` with
the rest of the path. Without the variable sources are unchanged. The same
variable also applies to `video` on the component-face renderer, which
predates this behavior.

## Fill-height child in a fixed centered column (PLAN-115)

The Iced host has a scroll fallback for a fixed-height column with
`justify-center` or `justify-end` and `overflow-hidden`: the content goes
into a scrollable that shrinks to its content, so short content is centered
vertically and long content scrolls. The fallback assumes that no child of
the column has a fill height (`h-full`); a fill-height child resolves to zero
height inside the shrinking scroll content. When the column has a fill-height
child, such as `<video class="w-full h-full">`, the fallback is not applied:
the fixed-height container gives its height to the child directly and the
column is not scrollable. The decision looks only at the
column's own direct children and is not carried over to another column.

## Checked widget views on a route (PLAN-115)

A checked widget view carries route commands and route parameters. A route
command handler gets a navigation hook that runs from the committed root
model after the handler's own work; route parameters seed the root model
before `Init`. This replaces the earlier `sfc-widget-route` boundary, under
which a checked widget view with route commands or parameters was rejected.
On the Vue host an entry that imports a shared store takes the checked
widget lane, because the plain Vue lane compiles handler bodies with a
replay scenario that a shared-store consumer does not admit.

A `use back.api` contract forms a `back::api` package unit and the checked
package view runs with that backend session. Its `auto:back:` requests go to
the session through the same path and query validation, same-origin only.

## Local Web ports on a checked route page (PLAN-216, SD-02)

A routed page imports a Web function with `use.web <fn>[, <fn>] from
"<path>"`. The import stays as written. AutoUI resolves it for the Web target
before the page compiles and hands AutoLang one binding per (module, written
path, name); the language owns the call and its checks.

- A `.at` path selects its Web adapter, `X.web.at` over `X.at`, which is the
  rule the ext copy already uses. An explicit `X.web.at` path is valid.
  The Web resolver rejects direct and forwarded references to desktop-only
  `.vm.at` files, including mixed-case spellings. Direct imports report
  `ace.web-port`. A forwarding-only port reports `source.use-web.signature`
  with the rejected path and reason. A port also loaded as a local unit
  can report `ace.web-port`. A desktop file alone cannot satisfy a Web import.
  A function the selected port declares is a local binding and the
  port file joins the page closure as a sibling unit. A name the port forwards
  to a Web module, or a `.ts`/`.js` path written directly, is a host binding
  whose signature is read from the module's export: `export [async] function`
  or `export const … =>`, with `string`, `boolean` and `number` parameters and
  results and `Promise<T>` for an export the page must `.wait`. The host
  binding needs a named export. The local name of a default declaration
  does not supply one. Other named exports in the same file remain
  available, including declarations after a semicolon-free statement on
  the previous line. Strings and comments cannot supply exports.
- The path is project-root relative, then `src/front`. An absolute path or `..`
  is a page diagnostic (`ace.web-port`), and so is a missing file. A name the
  port neither declares nor forwards, a missing or re-exported export, or a
  signature a checked call cannot carry (optional or rest parameters, another
  type, a missing annotation) stays unbound and the binder names it
  (`source.use-web.signature`). A conflicting name and a wrong argument list
  keep the binder's own diagnostics. Each rejection is its page's diagnostic;
  the sibling pages are generated.
- A page that declares a function import is emitted through the checked widget
  lane whatever else it contains, because only that lane emits the call. Its
  SFC imports each bound export from the ext copy (`@/ext/<path>`). The Vue
  project copies the export module to `src/ext/<path>` on the full and on the
  incremental build alike, so an edited module reaches the page without a
  clean build, and a clean build of the same sources is byte-identical.
- The SFC registers each export under its call symbol
  (`globalThis.__a2xWebImports`) for the life of its component instance and
  releases it when its last mounted user leaves. A call after that is the
  runtime's named trap.
- A synchronous call returns its value. An awaited call suspends its handler
  the way an HTTP read does, but it is neither cancelled nor retried: the
  export already runs. A Web wait is user-paced (a picked file), so while it
  is parked a sibling transition may replace the page model or move the shared
  Store. The waiting transition is not cancelled by that. It adopts the
  current owners when its reply arrives and carries over what it changed
  before waiting, so the reply lands on the page the user sees now. A
  transition that left the Store as it found it commits on the Store's current
  value; one that wrote Store fields keeps its base and is still dropped when
  the Store moved. An owner whose widget definition changed, or a destroyed
  page, is never resumed.

### Checked document hosts and pane anchors

A checked `doc-surface` renders a `div` marked `data-auto-tag="doc-surface"`
and `data-auto-doc-lifecycle="1"`.
Its application adapter owns the contents. A bubbling `auto-doc-surface-mounted`
event announces the attached host. Before removal, `auto-doc-surface-unmounted`
bubbles from that same host. Both are `CustomEvent` instances with the
declared URL in `detail.url`. Changing the URL replaces the host. Redrawing
the same site and URL keeps its DOM and sends no lifecycle events. An adapter
called during an awaited transition can subscribe then return, since the new
model and any conditional host become visible only after the handler finishes.

The Web adapter resolves same-origin requests against the mounted page,
including when the application serves its assets and API through the same
loopback proxy. A host release announces the end of that DOM instance.
Closing a server-side document session belongs to the consuming application.
The host does not infer a session ID or an API path from the document URL.
V3 checks mounted frame count, original content and server state separately.

Checked book components use the [AutoDown reading contract](../ui/autodown-reading.md).
Only a page containing `autodown` imports the engine renderer. Its DOM selection
handler sends one serialized selection to the owning component. Replacing
the component or leaving the route releases its renderer and event listener.

Each checked `scroll-pane` marks its own DOM boundary with `data-scroll-pane="1"`.
The controller appears as `data-scroll-ctl`. The last matching `scroll-anchor`
in that pane, excluding inner panes, is the destination of `anchor-target`.
After a mount or update the pane reveals the destination on its scrolling
axis, moving only enough to bring it into view. An oversized child aligns
at the start. A missing target can arrive on a later render. The pane applies
each controller, target and `anchor-revision` combination once until any of
the three changes. Redrawing leaves manual scrolling alone. Advancing the
revision explicitly requests the same target again.

On the checked desktop a declared pane uses the same axis and anchor
properties. Each marked child belongs to its nearest pane. An inner pane
without a controller isolates its children from an outer controller. The
desktop renderer resolves the request from the laid-out bounds of the child.

## Source normalizations before the checked compile (PLAN-115)

AutoUI normalizes authored front sources before the checked compile. The AGE
language is not changed by them.
- An optional model field `var x ?T = None` stays optional and is checked
  natively; `x == None` / `x != None` and field reads on a narrowed optional
  are accepted without rewriting it into a list.
- A store handler's `let x = if <cond> { "<literal>" } else { <value> }`
  becomes a typed local followed by a statement-level `if`. A by-value read of
  a string field or a string payload in a store handler is cloned.
- A `button` whose label is a bare identifier becomes an interpolated label.
- Store model fields written as bracket lists are typed as `List<T>` for the
  package face.

Closing a session releases its model and event bindings. A scripted click
can survive a model update when its action structure still matches. Pointer
actions are validated against their captured frame revision and current
binding. Script settlement counts actions submitted by the script.

Checked desktop package sessions use a 64 MiB slot budget. The ordinary AV
runtime keeps its own default budget. When the checked AV host has no native
open-file dialog effect, the player treats the empty result as cancellation.
Vue keeps the browser's local file picker.

## Checked package forwarding, input binding, and SSE streams (PLAN-110)

For checked packages that use HTTP, child-to-parent root forwards queued during
a child dispatch or worker completion are drained by `LivePackage` and replayed
through `PackageStateEngine` against the root instance, publishing the final
root frame without intermediate child frames. Skipped pass-through unit handlers
preserve their authored constant literal payloads and literal kinds (`"42"`
stays text, `7` stays an integer, `true` stays a boolean) when routed directly.

Checked `input` controls with `value: .field` carry their bound field name in
`PackageAction` and write the typed text back through `dispatch_input` before
running `oninput` (allowing `oninput` handlers that take no text parameter).
Plain HTTP write calls (`POST`/`PUT`/`PATCH`) send `application/json` content
type for request bodies, while empty `GET` requests keep the plain content type.

When a backend declares `~Stream` endpoints, the desktop host opens one HTTP/1.1
SSE reader thread per endpoint and queues parsed events into `StreamHub`. Events
are dispatched **only** when explicitly mapped via `--stream-route
Variant=RootMessage`; unmapped variants are skipped without dispatching and
counted in `streams[].skipped`. If a stream event arrives while an HTTP
transition is in flight, it is re-queued at the head of the queue rather than
dropped. On the A2Vue lane, store composables subscribe via `EventSource` to a
backend `~Stream` endpoint whenever the store's handlers match that stream's
enum variants.

## Gallery control projections and script activation (PLAN-131)

The checked AGE component view projects the gallery control families that the
Windows AV/Iced window needs for the W1 gallery pages. Each projection renders a
real control, registers a control for keyboard, pointer and script access, and
records its state in the window evidence under `widget_state`.

The renderer walks the view with one shared text cursor: the AV texts are
consumed in view order, one per text leaf. Every text leaf is consumed exactly
once per render — rendered, read as a label (reading a label consumes the whole
subtree), or skipped with its subtree; a view condition that cannot be evaluated
consumes both branches. The cursor counts its `next()` calls, so a leaf taken
twice shows up even though the exhausted iterator hides it. The session evidence
reports `text_cursor: {provided, taken, calls, leaves, ok}`, where `ok` means
`taken == calls == leaves`: fewer calls mean an unconsumed leaf, more calls mean
a leaf taken twice, and both shift the texts that follow. Pages whose view
contains a `for` loop report `leaves: null`, because the row count depends on
data; for them only `taken == provided` is checked. The unit test
`every_provided_text_is_consumed_once_on_the_example_sources` asserts the exact
count on the in-repo example sources. The label of a
control is its bare label or its `text:` literal, whichever the page uses; a
`text:` bound to a field renders blank. A `button` (and any element rendered as
a dispatching button) whose text sits in its children renders those children as
the button's content instead of a separate label, so the text is shown once. A
`radiogroup` item carries no text of its own: the group keeps the page's own
structure and replaces each `radioitem` with a radio, so the `label (text:, for:)`
beside it is what the user reads. `select`, `slider` and `progress` use fixed
labels.

- **Toggle family**: `checkbox`, `switch` and `toggle` keep one boolean per
  element in `widget_state.checks`. `radiogroup` keeps the selected item index
  per group in `widget_state.radios` (its `default` value selects the initial
  item). `togglegroup` keeps the pressed item indexes per group in
  `widget_state.expanded`; `type: "multiple"` keeps every pressed item, any
  other mode keeps one and re-pressing the pressed item keeps it pressed (that
  item still carries a press action, so it does not look disabled). The group's
  `value:` literal selects the item pressed before any interaction. A `disabled`
  control still occupies its index but has no action.
- **Overlay family**: an overlay root whose panel is not a literal native panel
  (`dialog`, `alert-dialog` with a bound `open:`, `hovercard`, `tooltip`,
  `context-menu`) renders its `*-trigger` as a button that opens or closes the
  overlay (`widget_state.overlays`, keyed by the root span) and mounts the
  `*-content` children only while it is open. The page tag `hovercard` matches
  children named `hover-card-*`. A literal panel (`popover`, `sheet`, `drawer`,
  `dropdown-menu`, `datepicker`) keeps the native panel primitive and records
  `widget_state.disclosure`. Content that is not mounted still consumes its text
  leaves, including the leaves inside a `button`, so the texts after it stay
  aligned; a `for` loop inside unmounted content is the exception, because its
  row count is not known there.
- **Selection family**: `select` keeps the native pick list and registers one
  control that advances the selection to the next option, wrapping around.
  Options are collected recursively, because pages nest them in `select-group`
  or `scroll`, from the first `select-content` child; only items with a literal
  `text:` are listed, and the pick list and the control count the same options. A `select` with no option still occupies its
  index without an action. The selected index is reported in
  `widget_state.selected`. `calendar` renders a static month grid (a fixed
  "November 2026", 30 days) and is display only.
- **Input family**: `input` and `textarea` register an input control; typed text
  lives in `widget_state.inputs`, keyed by the element span.
- **Navigation**: `tabs` renders each `tabs-trigger` as a control that selects
  its panel (`widget_state.pages`, keyed by the `tabs` root) and mounts only the
  active `tabs-content`; panels are matched to triggers by position, not by
  `value`. `collapsible` finds its trigger and content even when a page nests
  them inside a group container.
- **Display family**: `badge`, `alert`, `card` and its parts, `skeleton`,
  `avatar-fallback` and `aspect-ratio` render as styled containers and have no
  action.

An authored `onclick` on any element, in any letter case, is collected as an
event button and dispatched through the AV event queue. An element without its
own arm renders as one dispatching button whose children are its content; its
event-button label is the first literal text found in it. A tag with its own arm
(`button`, `checkbox`) dispatches through that arm. A page with an authored
button and a preview card renders through the control view. When an overlay or a
collapsible binds `open: .field`, the control reads the field's live model
value. If its trigger (the trigger itself or a button inside it) also carries an
authored `onclick`, the trigger renders as authored and the overlay follows the
model field; without a bound field an authored trigger stays a host toggle and
its handler does not run.

Two script steps of `ace_node_desktop_window` drive these controls through the
same `State::apply` path as a keyboard or pointer activation, so a replay does
not inject operating-system input:

- `tick:control:instance:index` applies the action of the `index`-th control in
  source order. Opening an overlay mounts its controls, so the indexes of the
  controls after it shift; a script addresses content controls on a later tick.
  A disabled control or one without an action records
  `script control <instance>:<index> has no dispatching target` and leaves the
  state unchanged. A control that dispatches an AV event settles only after the
  event is taken from the queue.
- `tick:typecontrol:instance:index:text` writes `text` into the `index`-th input
  control. A control that is not an input records
  `script typecontrol <instance>:<index> is not an input control`.

Named limits: a control bound with `open: .field` whose trigger has no authored
handler toggles only the host-side binding in `widget_state.bindings`; the
component lane has no model-field write-back (only the package lane writes typed
input back). A handler whose body calls a foreign function such as `toast()` is
not compiled into the AV lane, so its button reports that no `on <handler>`
handler is declared. This is why the `toast` and `sonner` pages have
display-only receipts, and why the `Cancel` and `Continue` buttons of
`alert-dialog` do not dispatch: the page clears `show` in the same handler as
the toast call, so once opened there the dialog cannot be closed again. Closing
it needs the language side to admit `toast` as a host operation.


## Base-style projection, host canvas and edge sheets (PLAN-132, SD-03)

Checked package widgets and widget-tree controls take their default look
from one versioned rule table, `auto_ui_compiler::style::base_defaults`
([ace base style parity](../ui/ace-base-style-parity.md)). An element that
declares `style` or `class` replaces the default as a whole; `row`/`col`
keep their structural flex direction. A button is disabled only by its
`disabled` prop; a button with no click target still renders as a button.
The `text` prop is the element's label on every tag.

Host canvas of the standalone desktop window:

- The root view fills the client area with the theme background. The host
  adds no inset of its own; a page's own padding is preserved.
- Text elements do not take margin classes; the package view strips them
  so a heading keeps its font size. Vertical rhythm comes from the
  column's default spacing.

Edge sheets and drawers:

- The sheet content is a popover placed on the viewport edge named by
  `side` (`top`, `right`, `bottom`, `left`; `right` by default).
  `direction` and `placement` remain aliases. A drawer also accepts `side`
  and defaults to the bottom edge.
- A left or right panel is full height and 384 logical pixels wide; a top
  or bottom panel is full width. The panel has its own background and a
  dividing border.
- The scrim covers the client area. A click on the scrim or Escape closes
  the sheet. The trigger keeps the variant and size preset of the button
  inside it.
- Open state lives with the widget tree's disclosure state. The package
  view keeps its own table keyed by the session, instance and element
  path.

Three Iced renderers read the same table: the package view, the widget
tree and the composite panel path. The same source can reach a different
one depending on the entry, so a change to defaults must cover all three.
The `tools/parity_report.py` script in `examples/ui/ace-base-style-parity`
stitches Vue (left) and Iced (right) captures and reports their
differences; use a 1600×1100 logical viewport.

## Native code editor syntax extensions

The Windows native code editor can route an `ape:<suffix>` language hint (including `.toml`, `.json` and `.py`) to the local APE catalog identified by `AUTO_APE_ROOT`. A background worker prepares each selected generation once per language and annotates document snapshots, tracking per-language reads, activations, compile microseconds, highlight calls and last highlight microseconds. Rendering accepts output for the current editor instance, document revision and package generation. UTF-8 ranges are projected onto visible editor lines using cosmic-text line boundaries, including CR and CRLF. Colors come from the active editor theme across all nine `auto_ape::Category` variants (`keyword`, `constant`, `number`, `string`, `comment`, `function`, `type`, `variable`, `punctuation`).

Version publication discards retired replies and cached overlays, including those held by inactive tabs, and drops retired worker-owned providers (including compiled Tree-sitter `HighlightConfiguration` instances) on update or uninstall. The code editor keeps ownership of its buffer, selection and undo stack. While no provider or accepted result is available, the editor draws the text in its base style. An `ape-av` build admits Auto source and ABC providers through the same extension point; an `ape-ts` (`highlight-treesitter`) build additionally admits `treesitter_query` packs bound to built-in host parsers (`json` ABI 14, `python` ABI 15) via `auto-ui-tool ape` without changing the default `ts-off/ts-on` shipping configuration.

For `PLAN-1199` publisher-trust and ABC isolation, a dedicated `auto-ape-watch` thread polls `catalog.json` updates, flips `AtomicBool` cancellation flags (`CancelFlag`) for any retired or revoked generation, publishes the new `Catalog` (including `policy_version`), and discards retired tab slots. Worker execution stores `Arc<ActiveProvider>`, passes the generation's `CancelFlag` into `highlight_with_cancel`, re-checks `published.is_active(generation)` before emitting results, records `cancelled_runs`, `budget_rejections`, and `dropped_providers` in `Stats`, and drops retired `Arc<ActiveProvider>` instances on revocation or replacement without disrupting editor text or editing.

## Native Rust editor selection and source markers (PLAN-168)

For a live `code_editor` instance, `code_editor_selection` returns the ordered, half-open endpoints of the user's nonempty selection. Each endpoint is a zero-based document line and a UTF-8 byte offset within that line. Forward and reverse selections have the same endpoints. An absent instance or an empty selection returns `None`.

`code_editor_set_range_highlight` paints a single half-open document range independently of search matches or the user's caret and selection. The range must use valid UTF-8 boundaries and be nonempty. Passing `None` clears it. Invalid input or an absent instance returns `false`. Editing the document invalidates its marker, and a disposed instance's marker is unavailable to subsequent users of the same key. The visible part of the range follows wrapping and folding.

## Native Rust editor IME undo and redo (PLAN-166)

IME preedit updates the composition display. A nonempty commit in an editable `code_editor` creates one undo transaction for the entire string, including any replaced text. An empty commit clears the composition without editing the buffer. A commit that changes the text publishes one delta. Both Ctrl+Z and programmatic undo reverse the latest transaction and preserve earlier edits such as a preceding newline. Ctrl+Y, Ctrl+Shift+Z and programmatic redo reapply the same transaction. When undoing a selection replacement immediately, the editor restores the previous caret and selection. Redo collapses the selection at the end of the committed text.

## ACE desktop launcher package-lane routing (PLAN-146)

When `auto-ui-tool` runs the ACE Iced desktop entry (`--internal-vm-exec-ace` or `AUTO_UI_ENGINE=ace|a2r|ac`), the launcher resolves the entry to a normalized absolute path (stripping Windows `\\?\` verbatim prefixes) and routes it to the checked package lane (`prepare_checked_back_topology` -> `run_ace_node_desktop_app_entry_with_access` -> `NodeDesktopBridge::load_app`) if any of three package-intent criteria holds at the entry's actual product root:

- **Top-level sibling units**: another `.at` file exists directly beside the entry in `entry.parent()` (nested subdirectories such as `src/front/components/` alone are not counted recursively).
- **Checked backend API**: `auto_lang_core::config::resolve_back_api` resolves `src/back/api.at`, `back/api.at`, or a declared external backend `api.at` at the actual product root.
- **Photo-root declaration**: the product root's `pac.at` parses cleanly and declares top-level `photo_root:` with a string value, including an empty string `""` whose directory is supplied by `AUTO_PHOTO_ROOT` (or yields an honest empty gallery when unset).

Entries that match none of these criteria keep the single-source ACE lane (`run_ace_node_desktop_entry_with_access`), including standalone files placed outside a parent package's frontend layout. Malformed `pac.at` manifests, non-string or path-escaping (`..`, Windows root-relative/drive-relative paths, non-directory files or paths beneath files, symlink/junction escapes along the deepest existing ancestor) `photo_root` values, missing declared external backend `api.at`, unknown `AUTO_UI_BACK_TOPOLOGY` values, and `split` topology without a resolved `api.at` are refused by name without falling back to the legacy VM.

Under `merged` topology (default), the launcher clears `AUTO_UI_CHECKED_BACK_SPLIT` (zero TCP), registers checked photos under `checked-desktop` only when `pac.at` declares `photo_root` (or for manifest-less runs with `AUTO_PHOTO_ROOT` set), aligns the photo URL base with `resolve_http_base_url("/")`, and attaches an in-process photo-only session when no `api.at` exists. Under `split` topology, the launcher binds an ephemeral loopback `back_proxy` carrying both the `checked-desktop` backend session and (when applicable) `NativePhotoApp` under the same `checked-desktop` identity; `PackageImages` gives an active `AUTO_UI_CHECKED_BACK_SPLIT` base precedence over ambient `AUTO_HTTP_BASE`/`AUTO_HTTP_PORT` and preserves the `/apps/checked-desktop/` prefix when joining relative `/api/...` paths. An RAII topology guard tears down the split app/session thread, unregisters in-process checked photos, and restores `AUTO_UI_CHECKED_BACK_SPLIT` when the launch exits or fails. An opt-in `AUTO_UI_ACE_ENTRY_TRACE` file path records JSONL routing, topology, and stage milestones across child spawns whose stdout/stderr are closed by the desktop host, reporting `photo_registered: true` only after topology preparation succeeds.

An app with its own `api: "rust"` declaration uses the same strictly assembled Rust routes as its HTTP backend. The merged topology dispatches these routes inside the app process with no listener. The split topology exposes the same routes through the checked loopback proxy. Both dispatchers release each response through the library that allocated it. Startup rejects unbound modules and streaming endpoints before loading the library. The generated library's receipt cannot authorize reuse of a separate HTTP service.

For an independently started service, the explicit `AUTO_UI_BACK_TOPOLOGY=service`
entry requires the project's backend `api.at` contract and an `AUTO_HTTP_BASE`
such as `http://127.0.0.1:17825`. The host accepts only an HTTP loopback IP
with an explicit nonzero port and no path, then checks that the listener is
reachable within two seconds. The caller owns the service and its build.
The host neither loads a library nor starts a proxy on this path. It uses
the verified base for the current session and restores the preceding value
on exit. This reachability check does not establish a service's build identity.

An app can declare `desktop_api: "av"` to use its checked AV backend for ACE desktop while retaining its HTTP generation settings. AutoTerm uses this to share PTY handles and terminal widget queues with the desktop host. A declared external backend uses the external backend path.

## APE 插件声明式面板、状态栏与自动设置表单挂载（PLAN-1210, SD-02）

- **`ApeUiMountRegistry`（`code_editor/core/ape.rs`）**：消费已提交 `Catalog` 中的 `ui.panel/v1`（按 `left`/`right`/`bottom` 定位）、`ui.status/v1`（按 `priority` 降序排列）与 `ui.settings/v1`（调用 `auto_ape::derive_settings_form` 生成表单），挂载前强制验证 `ui.render` 权限与 `UiNode` 受检边界。
- **主题级联与卸载归零**：`ThemeProjection` 统一承载宿主明暗/表面/前景/强调色令牌，主题切换后 `snapshot_json` 同步刷新；插件卸载或撤销后重算挂载表，对应面板、状态栏条目与设置表单槽位即时归零，无残留布局或实例泄漏。

## 浏览器端 ABC WASM／Web Worker 执行与 WebCrypto Ed25519 验签（PLAN-1212, SD-02）

- **WebCrypto Ed25519 与同源准入（`vue.rs` `editorBridge.ts`）**：`verifyApeEd25519` 通过 `crypto.subtle.verify('Ed25519', ...)` 在浏览器端完成原象验签；`prepareApeAbcProvider` 强制同源校验（`resolveSameOriginApeUrl`）、禁重定向、`APE_MAX_ABC_BYTES = 256 KiB` 上限与 SHA-256 校验。
- **Web Worker 硬超时隔离**：`runAbcInWorker` 在无 DOM、无网络写权限的隔离 `Worker` 中实例化 `auto_ape_wasm.wasm` 并调用 `ape_alloc`/`ape_run_abc_syntax`/`ape_free`，超时（默认 `APE_WORKER_TIMEOUT_MS = 50 ms`）或异常触发 `worker.terminate()` 强杀并释放 `Blob` URL，主线程零阻塞；`source` 载荷仍返回 `ape.compatibility` 拒绝。


## Checked terminal controls (UI-280)

A terminal needs a nonempty pane key. The checked desktop projects the provider's
grid, cursor, palette and shortcuts through the Terminal view. Each input notice
consumes one VT fragment for that key. A refresh can preserve a queued event
only when its session, instance, pane key and enabled authored action still
match. Ambiguous or retired bindings cannot receive it. The static Rust UI
uses an empty string notification for a single string handler. The consumer
must drain the pane queues and avoid writing the notification as input.

The RQ host preserves Ctrl and Ctrl+Shift letter chords as key events. Plain
text and IME commits keep their text paths. Ctrl+C reaches the terminal and
Ctrl+Shift+C copies the selection. On Linux the clipboard owner remains live
after the write. Terminal drawing omits trailing blank glyphs while preserving
cell geometry, selection and backgrounds.

## Linux terminal scrollback (UI-281)

Linux terminal views anchor the Iced scrollable at the bottom on both local
and remote frames. An offset of zero follows the live rows as history grows.
A pending scroll request uses the engine's distance from the bottom in rows
multiplied by the cell height. The viewport observer still reads top-relative
geometry to compute the gap below the viewport. A pane must supply current
row snapshots when sampling history, including before the next dirty read.
AutoTerm supplies this refresh from d758db8. This contract is local to
terminal views.

## Default display text selection in ACE components and checked packages (PLAN-293, SD-02)

- **Single-consumption cursor preserved**: ordinary display text (`text`, `th`/`td`, `label`, headings, `codeblock`, bare `ComponentViewItem::Text`) defaults to selectable (`selectable: true`) in `ace_native`, `ace_node_desktop/widgets.rs`, `ace_node_desktop/package_view.rs`, `ace_package_sfc.rs`, and `checked_widget_view.js`, while preserving the exact single-consumption AV text-cursor invariant (`every_provided_text_is_consumed_once_on_the_example_sources`, including skipping `el`'s text leaves on conditional style evaluation failure).
- **Explicit `false` and interactive isolation**: `ace_widget_props::optional_flag` and `package_view::selectable_prop` distinguish omitted from explicit `false`. Explicit `selectable: false` on a leaf or wrapper (`label (selectable: false) { text ... }`) propagates `false` downward; button children (`button`, `sidebar_menu_button`, `tabs-trigger`, `alert-dialog-action`, `alert-dialog-cancel`, clickable `mouse-area`/`row`) never enable display text selection so button clicks fire once.
- **Checked Web `label (for:)` and scoped shortcuts**: `checked_widget_view.js` maps `label` to native `<label>`, forwards `for`, guards `<label for>` click so finishing a text drag does not steal focus while a short tap still activates the associated control, and installs one idempotent per-`Document` handler (`installCheckedDisplayTextSelection`) for active-block `Ctrl/Cmd+A` and first-`Escape` selection clearing without interfering with inputs, editors, or IME composition. Full behavioral contract lives in [text-selection.md](../ui/text-selection.md).
