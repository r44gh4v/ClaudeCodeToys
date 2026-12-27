# 0002. Typed IPC generated with ts-rs, carried by two Tauri commands

Status: accepted. Date: 2026-11-17.

## Context

The frontend and backend must communicate through an explicit, typed, versioned contract, with generated types and a check that fails when they drift. Two generators were considered: tauri-specta, and ts-rs as the fallback while tauri-specta is a prerelease.

## Decision

1. **ts-rs** derives TypeScript from the Rust wire types. tauri-specta's Tauri 2 line was still a release candidate when this was decided.
2. **One declaration per operation.** The `define_api!` macro in `crates/contracts/src/api.rs` takes a list of `name(Args) -> Result` lines and generates the `Request` enum, the `ApiHandler` trait, the dispatcher and the metadata from which the TypeScript `Commands` map is written. Adding a line makes the compiler demand a handler.
3. **Two Tauri commands**: `cct_call(request)` for request and response, `cct_stream(request, channel)` for ordered output from long-running processes. Tauri events are not used for streams.
4. The generated file is committed. A test regenerates it and fails if the committed copy differs.
5. `CONTRACT_VERSION` is exposed by `app_info`. Additive changes raise the minor number; breaking changes raise the major number and update backend and frontend together.

## Alternatives

- **tauri-specta.** Generates per-command functions and typed events directly. Revisit when it is stable; the transport is hidden behind the frontend's `backend` object, so switching would not touch features.
- **One Tauri command per operation.** The usual pattern. It would need each command registered with Tauri and listed in the capability file, and the development bridge would need a parallel routing table. A single dispatcher gives both hosts the same behaviour by construction.

## Consequences

- The frontend never calls `invoke`; it calls `backend.call("name", args)` with both sides checked by the compiler.
- Tauri's per-command permission system sees two commands, not forty. Authorisation therefore lives in the application layer (file policy, the management-command allow-list), where it is tested without Tauri.
- Unit arguments are sent as `null`; optional fields are `nullable` and optional on the TypeScript side.
