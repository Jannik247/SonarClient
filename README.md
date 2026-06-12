# SonarClient

SonarClient is a personal Minecraft launcher for Windows, built with Tauri, React, and Rust.

The goal is to provide a fast desktop launcher for managing owned Microsoft/Minecraft accounts, local game profiles, and separate Minecraft instances for Vanilla and Fabric.

## Features

- Microsoft account login through the official browser flow
- Local launcher profiles for Vanilla and Fabric
- Multi-account selection
- Quickplay server list from the local Minecraft server list
- Native Windows desktop app with a lightweight Tauri backend
- NSIS installer build for Windows

## Notes

SonarClient is an independent hobby project and is not affiliated with Mojang Studios, Microsoft, Xbox, or Minecraft.

The launcher is intended for legitimate use with Minecraft accounts that own Minecraft: Java Edition. It does not bypass Microsoft, Xbox, or Minecraft authentication.

## Development

```bat
npm install
npm run tauri:dev
```

## Build

```bat
npm run tauri:build
```

If `link.exe` is missing, run the build from a Visual Studio Developer Command Prompt.
