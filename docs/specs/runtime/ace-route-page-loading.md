# ACE route-page loading

The ACE package desktop bridge and Vue project generator consume the AGE
route rows from the app widget. A route such as `"/book/:id" -> use book_detail`
resolves the module alias `book_detail` in the application's package. Both
hosts discover the project's authored front modules and recurse through
`src/front/pages/`. The module's primary view widget can use a different
name. The page and its imported helper modules share the checked package
binding. Each routed shell has one `outlet`.

When Vue compiles a page separately from the shell, a Store owned by
the shell does not require a new consumer on an independent page. Pages
that import the Store by module or by the `use store:` alias share the
application instance across navigation. A missing or ambiguous Store
import remains a page diagnostic. A package with no checked consumer
still fails Store admission.

Routed pages with string message payloads use checked widget transitions.
The generated browser widget host shares storage keys with declarative
preference bindings via localStorage. When the browser denies writes,
the host retains those values in memory for the current document only.
A host supplied by the embedding application retains precedence.

## Navigation and page lifetime

The shell starts at `/`. A `link (to: "...")` or
`sidebar_menu_button (to: "...")` navigates to the destination. A page can
call `router.push(...)`. In a checked Iced widget the destination is a text
expression evaluated where the statement runs, including access to message
payloads, model fields and locals. `router.back()` revisits the preceding
history entry.

The Iced host consumes navigation requests in statement execution order
after the checked handler and its frame succeed. A skipped branch or a
failed transition emits no request. A handler may mutate the model or call
a Store before requesting navigation. The page releases its mount when the
host applies the request. The Vue route generator also supports standalone
back actions and push paths formed from text segments and integer fields.
Routed A2Vue Store consumers use the checked transition and issue its
navigation requests after the Store and frame commit.
The checked A2Vue shell can read a theme name from its local text model field
and choose the mode with a local boolean selector. The resolved palette is
applied to that shell's theme container and inherited by its routed pages.

A page uses the path's parameter bindings for its own `router.param("id")`
reads. Integer fields receive the checked signed 32-bit value. The route
preparation also handles `router.param("id").to_int()` for those fields. The target
instance runs `Init` when mounted. Its later handlers read the same bindings
and retain that instance's model state while it is mounted.

Navigating to a different path releases the previous instance, including
when two paths use the same page module. Revisiting a path mounts a fresh
instance. The AV event carries the session identity that produced it, and
the Vue outlet keys its component by path. A released page cannot navigate
the active app. An Iced bridge with an active session refuses another open
with `ace.desktop.session-already-open`. Its existing shell, page, and Store
continue to own their state. Closing and reopening the app resets navigation
and creates a new initial page.

When a route page opened from an Iced control is left and the source page
is mounted again, Iced restores focus if the new frame still offers the
same activation and payload. Each bridge reports frames for its own
session. A closed bridge has no active frame.
Checked A2Vue routes use the originating control's checked action and payload
to restore focus when that route returns. A removed or ambiguous control does
not receive focus. The application router owns the return state.

Iced and A2Vue application mounts own the checked Stores used by their shells
and routed pages. A replacement page reads the current Store before `Init` and
initializes its own model. Removing the page revokes its Store access,
including any outstanding transition. Closing the shell releases the
application's Store values.

The checked Vue host accepts both URL-only JSON reads and typed text
GET requests. Both are read-only for retry purposes. POST, PUT, PATCH
and DELETE remain non-retryable. A write with a required body must
provide a string payload. The same-origin rules apply to all methods.

## Declared backend APIs

Routed project entry points bind referenced `back.api` imports to the project's
declared endpoints and response types. The checked transport supports GET and
DELETE query values, POST JSON bodies, and declared integer path parameters.
The checked response decoder converts the JSON values to the declared model
types, including records, lists of records, and optional records.

Each Iced application mount owns a backend session. Its shell and routed pages
use that session. Page replacement releases the page's reference. Closing the
application releases the session, and reopening initializes a fresh backend.
Checked A2Vue widgets use the application's same-origin API with the active
widget request signal.
An unhandled request failure leaves the previous checked frame in place and
shows a request error in its mounted view. Showing or clearing the error
preserves the current route page instance and its local state. A read-only
request can be retried through the same checked action. A transition that has
sent a write is not offered for replay.

## Diagnostics and consumers

A matched route with a missing module or a module that cannot produce a
checked page presents `ace.route.page`. It names the path or pattern,
module, and failure. A path without a matching declaration presents
`ace.route.no-match`. The shell and valid sibling page links remain usable.

The desktop entry is `NodeDesktopBridge::load_package`. The Vue product
uses `generate_routed_package_sfcs` to publish the shell, page SFCs and their
route mapping. The AutoUI Vue tool uses this product when
`AUTO_UI_ACE_VUE=1` and a routed front is present. A project without routes
continues through its existing entry path.

The [VM page loading contract](vm-route-page-loading.md) records the
corresponding VM behavior. The [Reader](../../../examples/ui/018-book-reader)
and [Kanban](../../../examples/ui/022-kanban) projects use this routing
capability within PLAN-105's whole-app integration, including their store,
backend and list dependencies.

## Desktop verification

The ACE desktop tool resolves `N:clickpagemsg:0:Open` against a named
enabled action in the current page frame at tick N. A missing target
appears in the evidence errors. A verifier that observes an asynchronous
surface can append one final `M:await-page:0:Leave` at a strictly later
tick. The verifier must set `AUTO_UI_EVIDENCE_PATH`, redirect stdin,
write the declared message followed by one LF, and close the pipe.
For that verification process the pipe is reserved for the confirmation.
Extra data, a different message and an empty confirmation are refused.
The host waits for outstanding HTTP work, finds the enabled checked
`onclick` binding on the current page and queues its activation once.
Completion requires consumption in the originating page session, even
when the action closes that session. Use the recorded transitions and
page errors to verify the outcome of the action.

Desktop module discovery can reuse active module indices under
`AUTO_AV_CACHE_DIR`. The index is tied to the scoped input bytes,
compiler identity, capabilities and order of source imports. Resolution
of package names, versions, manifests and files runs again on every hit.
A changed source, corrupt index or environment-dependent scope falls back
to ordinary discovery. Widget package declarations still use the checked
component registry. Route parameters still participate in page compilation.

### Prepared AV verification

For a checked AV project, the tool accepts `--prepare-av-routes <app.at> /
<concrete-route> ...` with `AUTO_UI_ENGINE=ace`, `AUTO_AV_LAZY=0` and a
fresh absolute `AUTO_AV_CACHE_DIR`. Preparation compiles all handlers in
the shell and selected pages. It records the actual table, checked
navigation bindings, exact source identities and package keys in
`av-routes-v1.json`. Save the SHA-256 printed by preparation separately.

A verifier pins that digest in `AUTO_UI_AV_ROUTES_SHA256` using the
same project, active cache and eager mode, a prepared desktop provider
and the checked loopback service. It validates the input paths, file
bytes and route table identity before restoring any package. It then
uses the AV program verifier for each required package. Missing, changed
or inadmissible programs and paths outside the prepared set cannot
trigger compilation. The verification flow reads prepared programs
through the normal managed store, which owns its lock and journal files.

The first page and the shell can verify concurrently. The optional
`AUTO_UI_AV_PREFETCH` names one additional exact path in the manifest.
Only its program admission starts ahead of navigation. Page instances,
Store attachment, HTTP effects and document lifetimes still begin at
the actual route activation.

Within that one shell the verified root program may be used again when
returning to `/`. Each return gets a new session, model and child-message
mailbox. Only the application Store retains its mounted state. A verifier
using the final page click can finish the normal close grace period after
another draw with an empty navigation queue and all inputs settled.
