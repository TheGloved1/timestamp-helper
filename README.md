# Timestamp Helper for Sunbird

A Rust/WASM Sunbird plugin that makes Discord timestamp markup easier to create and insert.

The design plan is kept in the local `plans/` directory and is intentionally ignored by Git.

Features include a composer timestamp button, a timestamp preview dialog, quick time presets,
Discord timestamp format selection, direct insertion into the Discord composer, system clipboard
copying, local/UTC/fixed-offset timezones, and optional backtick time shortcuts.

## Build

Install the Rust `wasm32-unknown-unknown` target once, then run:

```sh
./build.sh
```

The installable component is written to `packed/timestamp-helper.wasm`.
