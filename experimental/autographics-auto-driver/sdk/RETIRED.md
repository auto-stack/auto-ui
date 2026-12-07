# Retired Legacy Vendored SDK (`K-02` / `C-08` / `UK-06`)

The legacy 681-file vendored SDK snapshot under `experimental/autographics-auto-driver/sdk/frozen/` (and its matching `.sdk-source/` working copy) has been retired by **PLAN-987** (2026-12-07).

- All active AutoUI / AutoGraphics / AGE builds resolve the live workspace crates directly via sibling path dependencies without vendored `auto-vm` / `trans` snapshots.
- Closes `K-02`, `C-08`, and `UK-06`.
