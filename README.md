# Hands-Light

Hands-Light is a separate Windows MCP server for native application and desktop
control. ARM64 is the first/reference build; x64 remains a separate cross-target.
It contains no browser, network-capture, connector-learning,
credential, Workflow, CPC-memory, shell, filesystem, or development tools.

The first vertical slice exposes ten stable MCP tools and a harmless Win32/UIA
fixture. Mutation-capable calls resolve a stored server-side action policy.
Caller flags such as `confirm`, `force`, or `approved` never grant authority.

Build and test only through the checked-in wrappers:

```bat
scripts\lint-arm64.bat
scripts\test-arm64.bat
scripts\build-arm64.bat
scripts\audit-deps-arm64.bat
scripts\self-test-arm64.bat
```

The separate x64 cross-target remains available:

```bat
scripts\test-x64.bat
scripts\build-x64.bat
scripts\self-test-x64.bat
```

ARM64 artifacts stage under `dist\aarch64-pc-windows-msvc\`; x64 artifacts
stage separately under `dist\x86_64-pc-windows-msvc\`, always as `.new` files.
Nothing is installed or deployed automatically. Consequential tickets name a
future OS-isolated broker; this repo has no approval execution mode.
