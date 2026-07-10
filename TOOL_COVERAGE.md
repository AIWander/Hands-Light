# Hands-Light Tool Coverage

## Public slice

The public surface is exactly ten tools. Each is defined once in the MCP schema
and once in the dispatch table.

| Tool | Capability | Slice status |
|---|---|---|
| `health` | status/capabilities | implemented |
| `app_launch` | stable fixture launch | implemented |
| `window_list` | enumerate/identify | implemented |
| `window_action` | focus/minimize/maximize/restore/close handoff | implemented |
| `ui_query` | UIA discovery | implemented |
| `ui_read` | UIA value read | implemented |
| `ui_action` | UIA set/focus/named shortcut | implemented |
| `capture` | local screenshot/hash/verification | implemented |
| `batch` | bounded steps/partial state | implemented |
| `cancel` | cancellation token | implemented |

## Donor-function disposition

| Donor family | Hands-Light disposition |
|---|---|
| UIA state/find/read/click/type/focus/key/shortcut/scroll/batch | consolidated into `ui_query`, `ui_read`, `ui_action`, `batch` |
| UIA window list/move/resize/snap/state/app launch | consolidated into `window_list`, `window_action`, `app_launch` |
| local screenshot/OCR/template/diff/user-input detection | `capture` boundary; screenshot, native Windows.Media.Ocr, and conflict detection implemented; template/diff adapters remain staged |
| deprecated Hands combo aliases | excluded |
| all browser/CDP/network/API/credential/Workflow tools | excluded by product boundary |

Mechanical public check is performed by the MCP contract test:

```text
expected=10 actual=10 missing=0 extra=0 duplicate=0
```

The ARM64 reference slice proves native Windows.Media.Ocr through the locked
`capture` contract. Template matching and image-diff adapters remain explicit
next-phase work.
