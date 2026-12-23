<img src="assets/Zankyo.png" width="96" alt="Zankyo">

# Zankyo

[0.1 Pre-Release](https://github.com/Shizoukia/Zankyo/releases) · [Builds](https://github.com/Shizoukia/Zankyo/actions/workflows/build.yml) · [GPL-3.0](LICENSE) · [简体中文](README.md)

A desktop mixer for games, voice chat and music. Set separate levels for your headphones and OBS.

![Zankyo mixer](docs/mixer-en.png)

## Install

Download a package from [Releases](https://github.com/Shizoukia/Zankyo/releases). Check for updates in **Settings → About**. For private releases, sign in with `gh auth login` using an account with repository access.

| System | Package | Audio support |
| --- | --- | --- |
| macOS 14.2+ · Apple Silicon | `Zankyo.pkg` | Includes the Core Audio driver. Installation briefly interrupts audio. Preview builds are not notarized |
| Windows 11 · x64 | `Zankyo-Setup.exe` | Per-app routing. Assign separate [VB-CABLE](https://vb-audio.com/Cable/) lines for OBS and the virtual mic |
| Debian / Ubuntu · amd64 | `sudo apt install ./zankyo_*.deb` | PipeWire with pipewire-pulse or PulseAudio |
| Arch Linux · x86_64 | `sudo pacman -U ./zankyo-*.pkg.tar.zst` | Same as Debian |

## Mix

1. Choose headphones or speakers under Outputs and enable the audio engine. Unassigned apps play through `Global` when available. Assign a cable for Global on Windows.
2. Drag a playing app onto a channel. Click **+** beside Output to add a software channel. On Mac and Linux, channel settings also let you register a system device.
3. The **headphones** control monitoring. The **paper plane** sends audio to Stream. Mic monitoring and streaming start muted independently.

| Goal | Steps |
| --- | --- |
| Hear yourself | Choose your mic and enable its left headphone button. Wear headphones to avoid feedback |
| Stream to OBS | Enable Stream. Add an Audio Input Capture for `Zankyo - Stream` in OBS. Enable the mic’s paper plane to include your voice |
| Voice chat | Choose `Zankyo - Microphone`. To share music, unmute Media in the virtual mic mix |
| Windows input | In OBS or voice chat, choose the assigned cable’s recording endpoint, such as `CABLE Output` |

Mic effects include RNNoise, a noise gate, EQ, compression, limiting, gain and VST3. AEC3 defaults to on with the built-in Mac mic and speakers. If you see input but no processed signal, lower the gate threshold or turn the gate off.

## Build

Use stable Rust. Pushes to `main` and pull requests build all three platforms. Push a tag matching the Cargo version, such as `v0.1.0-pre.1`, to [publish packages and checksums](.github/workflows/build.yml) after tests pass.

| Platform | Requirements | Commands |
| --- | --- | --- |
| macOS | Xcode 26+ | `sh packaging/build-macos.sh` |
| Windows | MSVC, Windows SDK, NSIS | `cargo build --release --locked` then `makensis /INPUTCHARSET UTF8 packaging\zankyo.nsi` |
| Debian | build-essential, pkg-config, libpulse-dev, libxcb1-dev | `sh packaging/linux/build.sh deb` |
| Arch | base-devel, libpulse, libxcb | `sh packaging/linux/build.sh arch` |

## Uninstall

- **macOS**　Stop the engine, disable login startup and remove the driver in Settings → Startup and devices. Quit and delete the app.
- **Windows**　Stop and quit from the tray, then uninstall from Installed apps. Removing settings requires separate confirmation.
- **Linux**　Quit, run `zankyo --cleanup` as your desktop user, then `sudo apt remove zankyo` or `sudo pacman -R zankyo`.
