# Hands-Light Build Plan

## Design lock

- Pin donor revisions and own shared schemas in `hands-light-core`.
- Keep one executable boundary and a ten-tool MCP surface.
- Persist server-owned policy, evidence, and handoff records.
- Default-deny raw input and unknown actions.

## Vertical slice

1. Build the harmless Win32 fixture and stable object/action registry.
2. Implement window/UIA discovery, read/set, focus, shortcut, and capture.
3. Implement MCP stdio, deadlines, concurrent cancellation, conflict stops,
   evidence, partial state, and non-consumable future-broker handoff tickets.
4. Run fixture self-test without browser/network/credential dependencies.

## Target matrix

| Product | Host | Target | Toolchain | Test scope |
|---|---|---|---|---|
| Hands-Light reference | Windows ARM64 | `aarch64-pc-windows-msvc` | Native Rust/MSVC ARM64 toolchain | unit tests, fixture self-test, native UIA/raw fallback/OCR/GetLastInputInfo, PE `0xAA64` inspection |
| Hands-Light cross-target | Windows ARM64 | `x86_64-pc-windows-msvc` | Separate Rust/MSVC x64 target | cross-build, unit tests and fixture self-test under Windows x64 emulation, PE `0x8664` inspection |

All Cargo commands run through per-target `.bat` wrappers. ARM64 uses
`C:\temp\rust-build-staged\hands-light-arm64`; x64 separately uses
`C:\temp\rust-build-staged\hands-light-x64`. Artifacts stage only under the
matching `dist\<target>\` directory as `.new`. No running CPC process is
restarted and no binary is copied to `C:\CPC\servers`.

## DoD-Core

- MCP initialize and exact ten-tool `tools/list` contract.
- Stored policy positive allowlist and adversarial caller flag rejection.
- Bound, expiring handoff ticket with a mechanical assertion that this repo has
  no approval/claim/consumption execution surface.
- Fixture launch, enumeration/focus, UIA discovery/read/set, named shortcut,
  screenshot/hash, and state verification.
- Native UIA set-value plus stored-policy guarded Unicode SendInput fallback
  forced only by internal deterministic fault injection.
- Windows.Media.Ocr returns non-empty expected fixture text from the
  server-owned PNG, with no `reqwest` dependency.
- Timeout, pre-cancellation, partial state, direct native GetLastInputInfo probe,
  and simulated conflict abort.
- `cargo tree` denial of chromiumoxide, browser-mcp, reqwest, keyring, Workflow,
  and credential crates.
- Native ARM64 release artifacts, PE `0xAA64`, and SHA-256 proof first; x64
  artifacts and PE `0x8664` are separate cross-target proof.

## Deliberately staged

Template matching, raw mouse fallback, hung-UIA worker isolation,
move/resize/snap fixture assertions, the future OS-isolated approval broker, and
production installer/signing remain later bounded coverage. Native OCR and the
internal raw keyboard set-value fallback are proven by the ARM64 self-test.
