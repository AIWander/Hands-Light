# Hands-Light Architecture

## Authority and pinned donors

Joseph's 2026-07-09 product boundary is authoritative. Donor code is read-only
reference material and is not modified.

| Donor | Exact revision | Used for | Reuse rule |
|---|---|---|---|
| `AIWander/uia-mcp` v1.0.0 | `9662d9e74eecf4b3431ca81c91ff565960d6687e` | COM/UIA discovery, ValuePattern, Win32 window/input patterns | Reimplement the bounded subset in `hands-light-windows`; do not link the donor server/tool registry |
| `AIWander/vision-core` v0.3.0 | `8b443004c625b8d5426e2b535f1001046fbebe05` | bounded Windows.Media.Ocr implementation and local capture concepts | Copy the bounded Windows OCR path without linking vision-core or its `reqwest` dependency; no cloud analysis linkage |
| `AIWander/AI-Hands` | canonical clean donor inspected at `74d417d7a38a227e305b054f2a153f5a2a9b77fc` | action ladders, UIA/vision coverage census | concepts only; no browser/meta server dependency |

Floating tags and `main` are not build inputs. A donor revision change requires a
design review, a TOOL_COVERAGE update, and a new Hands-Light version.

## Workspace and ownership

| Crate | Owner | Public responsibility |
|---|---|---|
| `hands-light-core` | Hands-Light | shared types v1, stable action policy, risk resolution, deadlines, cancellation, evidence and handoff schemas |
| `hands-light-windows` | Hands-Light | Win32/UIA/window/input/capture adapters; no protocol code |
| `hands-light-server` | Hands-Light | MCP stdio transport, ten-tool surface, orchestration and audit; no approval execution mode |
| `hands-light-fixture` | Hands-Light tests | harmless Win32 window with Edit and observable saved-state controls |

`hands-light-core` owns and versions all shared wire/persistence types. No types
are imported from AutoCon. Schema version `1` is persisted in every policy,
ticket, and evidence record; incompatible changes require a migration and a
major schema increment.

## Public MCP tools

| Tool | Mutates | Stable inputs | Result |
|---|---:|---|---|
| `health` | no | none | version, target, donor pins, subsystem and raw-input state |
| `app_launch` | yes | `action_id` | PID and verified fixture window |
| `window_list` | no | `scope` | stable window IDs and geometry |
| `window_action` | maybe | stored `action_id` | verified state or handoff ticket |
| `ui_query` | no | stable `object_id` | UIA element metadata |
| `ui_read` | no | stable `object_id` | UIA ValuePattern/Text value |
| `ui_action` | yes | stored `action_id`, typed parameters | verified value/focus/shortcut outcome |
| `capture` | no | stable `object_id`, expectation | PNG path, SHA-256, verification |
| `batch` | maybe | bounded tool steps, token, deadline | ordered outcomes and partial state |
| `cancel` | yes | opaque cancellation token | token marked cancelled |

There are no public raw HWNDs, arbitrary executable paths, UIA selectors, mouse
coordinates, key sequences, or caller-selected risk modes in the slice.

## Persistence

The runtime root is `%LOCALAPPDATA%\Hands-Light` unless
`HANDS_LIGHT_DATA_DIR` is set for tests.

- `action_policy.json`: `schema_version`, `policy_version`, and immutable stable
  action rows containing target, operation, risk, and allowed parameter keys.
- `evidence.jsonl`: append-only `EvidenceRecord` rows with run/tool/action IDs,
  timestamps, outcome, verification, partial state, and optional artifact hash.
- `tickets/<ticket>.json`: pending handoff state bound to action, normalized
  parameter hash, request payload, and expiry. It names a future OS-isolated
  interactive broker; this repository cannot claim or consume it.

Policy is seeded by the executable and then read from disk. Unknown action IDs
resolve to `unknown_blocked`. A caller cannot add or edit policy through MCP.

## Lifecycle

The stdio process accepts JSON-RPC `initialize`, `tools/list`, and concurrent
`tools/call` requests. Tool calls use shared cancellation state and serialize
stdout responses. Mutation flows are:

`arguments -> prohibited-authority-key check -> stored action lookup -> risk ->
deadline/cancel/input-conflict checks -> action -> verification -> evidence`.

Consequential actions stop before mutation and issue a non-consumable handoff
ticket. MCP has no approval primitive, `hands-light.exe` has no approve mode,
and this repository contains no ticket-consumption path. A future OS-isolated
interactive broker must be designed and proven separately before any
post-approval mutation exists.

## Platform and fallback proof

ARM64 is the first/reference build and runs natively on the current machine.
x64 remains independently staged and may run under Windows emulation. Health
reports compile-time architecture and target. The native self-test exercises
UIA, the real GetLastInputInfo adapter, guarded Unicode SendInput after an
internal deterministic UIA fault, and Windows.Media.Ocr over the server-owned
fixture capture. Raw input is enabled only by the stored safe set-value row and
is never caller-selectable. Template matching and hung-UIA worker isolation are
not yet proven.
