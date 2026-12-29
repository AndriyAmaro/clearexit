# Security Exceptions (Documented Risk Acceptances)

A security gate that is red forever teaches everyone to ignore it. Instead of silencing findings, ClearExit documents each accepted one here, with the exploitability analysis and the exit condition. Anything not listed here fails CI.

## RUST-1 · `RUSTSEC-2026-0387` crypto-bigint timing (cargo, via soroban-sdk)

Timing variability in constant-time operations. Contracts run as deterministic `wasm32v1-none` inside Soroban hosts; no attacker-observable local timing channel exists in that execution model, and no patched 0.5.x release exists. Ignored in `.cargo/audit.toml`; revisit on the next soroban-sdk bump.

## RUST-2 · `RUSTSEC-2026-0620` curve25519-dalek AVX-512 backend (cargo)

Incorrect scalar multiplication only when the AVX-512 backend is explicitly enabled on x86_64 (cfg or `target-cpu=native`). Our release target is `wasm32v1-none`, which compiles the serial backend; the affected code cannot enter the deployed WASMs. Ignored in `.cargo/audit.toml`.
