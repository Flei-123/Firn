# lower_errors — error unions to FIR

Purpose: conversion into an error union, `try` (with wrapping of the cause), `catch` handlers
and the arguments behind `f"{e}"`. Called from `lower.rs`; the checked facts come from `../errors/`.

- `mod.rs` hooks and writing a union (`__err` at 0, the value behind it)
- `flow.rs` `try` and `catch`
- `show.rs` address and description for `io.fmt_shape`

Tests: as in `../errors/README.md`.
