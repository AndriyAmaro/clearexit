# Security Exceptions (Documented Risk Acceptances)

A security gate that is red forever teaches everyone to ignore it. Instead of silencing findings, ClearExit documents each accepted one here, with the exploitability analysis and the exit condition. Anything not listed here fails CI.

## WEB-1 · `toml` parser advisories via `@stellar/stellar-sdk@14` (npm, high)

- Finding: `npm audit` reports high-severity advisories in the `toml` package (`<=5.0.0`: prototype pollution, uncontrolled recursion, DoS via crafted TOML), pulled in by `@stellar/stellar-sdk` 14.x. The only vendor fix is stellar-sdk 17.x, a breaking upgrade (entry points, `URL` migration, `Buffer` to `Uint8Array` returns).
- Why accepted until after the hackathon: the dashboard is a static browser SPA. It never parses TOML: there is no `StellarToml`, federation, or TOML input anywhere in `web/src` (grep it). The vulnerable parser has no reachable input surface in the shipped artifact; the advisories require feeding attacker-controlled TOML to the parser.
- Gate behavior: the web job fails on **critical** findings and publishes the full audit; this high is tracked here, not hidden.
- Exit condition: upgrade `@stellar/stellar-sdk` to the current major after the submission deadline, re-run the live dashboard audit (`tools/check.py` section for the browser paths plus the on-camera audit in the demo video), then delete this entry.

## RUST-1 · `RUSTSEC-2026-0387` crypto-bigint timing (cargo, via soroban-sdk)

Timing variability in constant-time operations. Contracts run as deterministic `wasm32v1-none` inside Soroban hosts; no attacker-observable local timing channel exists in that execution model, and no patched 0.5.x release exists. Ignored in `.cargo/audit.toml`; revisit on the next soroban-sdk bump.

## RUST-2 · `RUSTSEC-2026-0620` curve25519-dalek AVX-512 backend (cargo)

Incorrect scalar multiplication only when the AVX-512 backend is explicitly enabled on x86_64 (cfg or `target-cpu=native`). Our release target is `wasm32v1-none`, which compiles the serial backend; the affected code cannot enter the deployed WASMs. Ignored in `.cargo/audit.toml`.
