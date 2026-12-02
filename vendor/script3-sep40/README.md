# Script3 SEP-40 interface and test WASM

The interface, test bindings, and WASM are copied verbatim from [Script3 v1.4.0](https://github.com/script3/sep-40-oracle/tree/ffd0fae7562bc51041e8ab270a125bf9f56ae7a6/sep-40). The accompanying MIT license is unchanged.

The local Cargo manifest compiles the interface against workspace Soroban SDK 29, so both the checker and its contracts share the same Rust SDK types. Script3's upstream workspace uses SDK 25.0.1. The independently built WASM is executed unchanged. Its SHA-256 is `6571dab599a3bc2ee3877d78c1ab8edcfa9eda212e500a67ccbc132decb658cf`.
