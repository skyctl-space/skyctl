# SVBONY camera SDK

The library is not in the repository: `vendor/sdk-manifest.json` pins it and `scripts/fetch-vendor-sdks.sh` downloads it from the vendor release (ADR 0043).
`NOTICE-SVBONY-SDK.txt` travels in the package `skyctl-driver-svbony`. The SDK's header is not kept here (no licence text); the driver declares what it calls
(`crates/camera/src/svbony.rs`).
