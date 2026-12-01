# DataTableView

Source: PLAN-127 r3 (SD-01 and SD-02) and r4 (SD-03). See the [package and demo instructions](../../../packages/data-table-view/README.md).

## Controlled page and requests

The AutoUI data-table-view package exposes DataTableView for VM/Iced and generated Vue. Column records contain key, label, alignment and sortable. Row records contain stable id, disabled and a list of key/text cells. Keys and row IDs are nonempty and unique within their respective inputs. Missing cells display an em dash. The renderer exposes invalid configuration, loading, empty and error states. Duplicate identities produce a named error and expose no actions for the ambiguous data.

The caller owns the data, current page, total count, page size, selection and sorting. It passes only the rows for the current 1-based page. Supply display text for numeric and date values and sort the full typed result before slicing. DataTableView uses PaginationControl and wraps its 1-based request in the table envelope. The navigator consumes positive page sizes. It can show configured page-size choices.

Sort, selection and page requests are JSON strings containing instanceToken, scopeId, baseRevision and seq. Sort adds key and direction, selection adds rowId, and paging adds page and pageSize. A newly selected sort key starts ascending. Activating the current ascending key requests descending. The caller publishes updated sort and rows together. Unknown or unsortable columns and disabled rows do not emit requests.

The token is unique to the mounted instance and stable during ordinary redraws. Action bindings are invalidated when the displayed action inputs change, including changes made without incrementing revision. Only current actions emit, and the caller validates requests against its current scope and revision. The current selection is projected by ID. The first cell is a focusable selection control, separate from the sort controls. Arrow Up/Down and Home/End move focus among enabled rows. Enter and Space activate the focused control.

## Table layout

Render a record as one horizontal row. Align each column header and its values to the same column and alignment. Keep long values inside their cells. The Vue renderer exposes clipped values in full on hover and lets users scroll horizontally within the table when a narrow pane cannot fit the columns. Pagination stays outside that viewport so navigation and page-size controls remain available without scrolling the columns. DataTableView opts in to wrapping its PaginationControl when space is constrained.

## Release gate

A package consumer declares both dependency roots for Vue generation and includes both sibling package directories when relocating. DataTableView coexists with the existing datatable registration. The first application integration is the Database Studio Data tab. The application applies typed field ordering and a stable record-ID tie break before pagination. Search, table selection and a new sort reset to page 1. The application retains its Schema and SQL views and customer edit actions.

The release checks cover Windows native VM and generated Vue in a Windows browser. Keep Playwright and browser MCP results separate. Verify caller readbacks, old-node rejection paired with a current-node positive, lifecycle, narrow light/dark UI and absence of the prior table's rows after a scope failure. Track Linux native VM and Linux Vue in the AutoUI Linux validation backlog under DEBT-014. The package uses ordinary paging.
