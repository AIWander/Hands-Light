# Hands-Light Security Model

## Invariants

1. Caller-supplied `confirm`, `force`, `approved`, `allow_raw`, or equivalent
   values are rejected and never grant authority.
2. Only positively allowlisted stored action IDs execute. Unknown actions are
   `unknown_blocked`.
3. Raw keyboard/mouse input is disabled by default and is never caller-enabled.
4. Every mutation checks cancellation, deadline, and conflicting physical
   input before execution and at batch boundaries.
5. Close and destructive shortcuts are consequential regardless of wording.
6. Consequential tickets are not consumable by MCP or by this executable. A
   future OS-isolated interactive broker is required and is not in this repo.
7. Verification and partial state are recorded even when an action stops.

## Stored action policy

Policy rows bind `action_id`, stable target, operation, allowed parameter keys,
risk, and policy version. The slice seeds safe fixture launch/focus/state/value
and save-shortcut rows; fixture close is consequential; raw input is
`unknown_blocked`. Risk is never accepted as a tool argument.

Safe close means: MCP may request `window.fixture.close`, but the server only
returns a short-lived bound ticket. No MCP tool, command-line mode, or
in-process method in this repository can approve, claim, consume, or execute
that ticket. The ticket names a future OS-isolated interactive broker whose
design is deliberately outside the current product.

## Input conflict and raw fallback

`GetLastInputInfo` establishes the physical-input baseline. A changed input tick
during an operation cancels the remaining batch and records `user_input_conflict`.
Automation-generated UIA ValuePattern calls and named fixture commands do not
weaken this gate. The CLI-only self-test constructs an in-process deterministic
test server and forces the same stop path through a private atomic test flag;
neither that mode nor the flag is reachable through MCP. Production remains
strictly bound to the live physical-input baseline.

Raw input is an internal adapter with no public coordinate/key-sequence schema.
Only the stored safe `ui.fixture.editor.set_value` row permits it, and only
after UIA ValuePattern fails. The fallback focuses the stable edit, checks the
live input tick before entry and between bounded SendInput chunks, sends Ctrl+A
plus UTF-16 input, and verifies the final UIA value. A private deterministic
self-test fault can force the UIA failure; no MCP field exposes that fault or
selects raw input. The self-test also calls native GetLastInputInfo and
`conflicting_input` directly in addition to deterministic conflict simulation.

## Evidence and privacy

Evidence stores stable IDs, outcomes, hashes, and minimal values required for
verification. It does not log arbitrary desktop OCR, secrets, keystrokes, or
credentials. Screenshots stay local under the runtime evidence directory.

Windows.Media.Ocr processes only the server-owned fixture PNG and returns local
backend/text evidence. No `reqwest`, cloud OCR, arbitrary OCR path tool, or
caller-selected OCR backend is linked or exposed. Template matching and a
discardable worker for hung UIA calls remain later work.
