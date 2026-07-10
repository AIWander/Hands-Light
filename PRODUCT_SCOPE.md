# Hands-Light Product Scope

## Product boundary

Hands-Light is one independent Rust MCP server and executable,
`hands-light.exe`, for native Windows applications and the Windows desktop. The
first/reference target is native `aarch64-pc-windows-msvc`; the
`x86_64-pc-windows-msvc` build remains a separate cross-target.

Included:

- health and capability status;
- stable-ID application launch;
- window enumeration, focus, move, resize, snap, minimize, maximize, restore,
  and policy-gated close;
- UI Automation discovery, value reads, focus, safe value changes, and named
  keyboard shortcuts;
- safe raw keyboard/mouse fallback only when a stored policy permits it;
- window/screen capture with evidence hashing;
- native Windows.Media.Ocr over server-owned captures;
- template matching behind the capture boundary in a later coverage phase;
- verification, deadlines, cancellation, partial-state evidence, and
  conflicting-live-input detection;
- non-consumable consequential-action tickets naming a future OS-isolated
  interactive broker that is not present in this repository.

Excluded:

- Chrome/CDP and every browser-specific tool;
- network capture, API replay, website learning, connectors, and credentials;
- Workflow recording, scheduling, watches, and generic pipelines;
- CPC Volumes, extraction, breadcrumbs, or memory behavior;
- generic shell, filesystem, git, and development tools.

## Vertical-slice completion

The harmless fixture proves server startup, MCP discovery, process launch,
window enumeration/focus, UIA edit discovery/read/set, a named save shortcut,
screenshot evidence, native Windows.Media.Ocr, a stored-policy UIA-to-guarded-
SendInput fallback with Unicode verification, the real GetLastInputInfo path,
deadline/cancellation behavior, and a deterministic conflicting-input abort.
Destructive shortcuts and close cannot run from MCP arguments. Template
matching and hung-UIA worker isolation remain later work.
