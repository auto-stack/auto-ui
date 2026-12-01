# DataTableView

DataTableView renders a controlled page of text rows. The caller owns columns, rows, selection, ordering, page and data loading. See the [standalone demo](../../examples/data-table-view/) and [Database Studio](../../examples/ui/026-database/).

Copy the sibling data-table-view and pagination directories together. For Vue, declare both in the application's pac.at so the generator emits both components. For VM, the widget-scoped use resolves DataTableView, which imports the sibling PaginationControl.

```at
dep data_table_view { path: "../../packages/data-table-view" }
dep pagination { path: "../../packages/pagination" }
```

```at
use data_table_view.table_data: DataTableColumn, DataTableCell, DataTableRow

// Inside the consuming widget. Adjust the path relative to the widget file.
use { package: data_table_view from "../../../../packages/data-table-view" }

DataTableView (columns: .columns, rows: .rows, selectedId: .selected,
    sortKey: .sort_key, sortDirection: .sort_direction, page: .page,
    pageSize: .page_size, total: .total, revision: .revision, scopeId: .scope,
    onsortRequested: .Sort($event), onselectionRequested: .Select($event),
    onpageRequested: .Page($event)) {}
```

A column has key, label, align (left, center, or right) and sortable. A row has id, disabled, and a list of cell records with key and text. Missing cells display an em dash. Use stable nonempty row IDs and unique nonempty column keys. The first column provides the row's selection button. Use status ready, loading, empty, or error. Error text comes from errorMessage. Page numbering starts at 1. To expose page sizes, set showPageSize and supply positive pageSizes.

Each request is a JSON string with instanceToken, scopeId, baseRevision and seq. Sort adds key and direction (asc/desc), selection adds rowId, and paging adds page and pageSize. Handle the request in the owner, check its identity against the current scope and revision, then publish the updated props. A new sort starts ascending and selecting the active sort header toggles direction.

Run the demo with auto run -r vm or auto run -r vue in its project directory.
