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
