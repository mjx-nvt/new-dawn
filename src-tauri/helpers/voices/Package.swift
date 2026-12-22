// swift-tools-version: 6.0
// Who spoke (D-094): `newdawn-voices`, built by build.rs. FluidAudio is the pinned submodule
// beside this file (v0.18.8), compiled from source with only its diarizer switched on: no TTS, and
// none of its prebuilt binaries (its NeMo text engine is a download this app never needs).
import PackageDescription

let package = Package(
    name: "newdawn-voices",
    platforms: [.macOS("14.2")],
    targets: [
        .target(
            name: "FluidAudio",
            dependencies: ["FastClusterWrapper", "MachTaskSelfWrapper"],
            path: "FluidAudio/Sources/FluidAudio",
            exclude: ["ASR/Parakeet/Unified/benchmark.md"],
            swiftSettings: [.define("Diarizer")]
        ),
        .target(
            name: "FastClusterWrapper",
            path: "FluidAudio/Sources/FastClusterWrapper",
            publicHeadersPath: "include"
        ),
        .target(
            name: "MachTaskSelfWrapper",
            path: "FluidAudio/Sources/MachTaskSelfWrapper",
            publicHeadersPath: "include"
        ),
        .executableTarget(name: "newdawn-voices", dependencies: ["FluidAudio"], path: "Sources"),
    ]
)
