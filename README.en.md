# Zankyo

[简体中文](README.md)　English

Zankyo is a desktop mixer for Windows, macOS and Linux. Give games, voice chat and music their own channels, then decide what you hear in your headphones and what your audience hears on stream.

If your game drowns out a teammate, move the balance slider toward Chat. The game gets quieter in your headphones while the stream mix stays the same.

![Zankyo mixer showing separate monitor and stream faders](docs/mixer-en.png)

## First launch

Upgrading from Audio Manager? Choose Stop and quit in its tray or menu bar before opening Zankyo. Your devices and scenes carry over. If you used Start at login, turn it off and back on in Zankyo to update the launch path.

On Windows x64, use Zankyo-Setup.exe. The standard package installs the mixer without any kernel drivers. Windows 11 is recommended for WASAPI process loopback. Drag a playing app from Unassigned onto a channel. Without Global, unassigned apps play directly.

On Apple Silicon running macOS 14.2 or later, open Zankyo.pkg to install the app and Core Audio driver. Audio will briefly stop during installation. The app and driver are locally signed. The package has not been notarized.

The setup guide walks you through three steps. Everyday mixing works without installing a system service.

1. Pick a language and the headphones or speakers you want to listen through. Leave the mic empty if you only need app audio.
2. Test the sources you need. Choose Test mic and speak. On a Mac, you can also play audio in an app and choose Test app audio. Allow access if prompted. The meter shows the signal locally. Zankyo saves no recording.
3. Choose your headphones or speakers under Outputs → Monitor and start the engine. When Global is available, the engine makes it the default output. Apps using the system default pass through the master mix to your selected device. The System default monitor option uses the previous default device. Stopping the engine restores the original output unless you changed it manually.

### Linux x86_64

Use PipeWire with pipewire-pulse and WirePlumber, or a PulseAudio server. Run the command for your distribution in the download directory.

```sh
sudo apt install ./zankyo_0.1.0-1_amd64.deb
sudo pacman -U ./zankyo-0.1.0-1-x86_64.pkg.tar.zst
```

Launch Zankyo as your desktop user, select your headphones and start the engine. Global, Game, Chat, Media, Aux and Microphone appear as playback and recording devices. Enable streaming to add Stream. Custom system devices follow their channel names. Devices last until cleanup or an audio server restart. Starting the engine recreates missing devices.

Assigning a playing app creates a temporary `Zankyo - App …` device for its stream. Removing the assignment releases the device. The server must allow moving the stream. Exclusive ALSA playback bypasses the mixer. Apps pinned to hardware can select the system default or a named virtual output.

### VB-CABLE on Windows

For OBS or voice chat, install the cables you need from [VB-Audio](https://vb-audio.com/Cable/). Open Outputs → VB-CABLE. Assign one role per detected cable. Assignments are saved with scenes. This example uses three cables.

| Cable | Role | External app |
| --- | --- | --- |
| CABLE | Virtual microphone | Choose CABLE Output as the TeamSpeak input |
| CABLE-A | Stream (OBS) | Turn on Stream and select CABLE-A Output as an OBS audio input |
| CABLE-B | Global | Monitor through physical headphones or speakers. The engine sets the default output to CABLE-B Input |

Each cable can have one role at a time. On Windows the plus button adds a software channel. Drag a playing app to it to mix its audio. Built-in channels can also use existing cables. If Hi-Fi Cable is detected, it can be assigned separately. Set both ends to 48 kHz.

In Outputs → VB-CABLE, click Rename next to the cable, edit the name and click Apply. Zankyo tries to change the Windows display names for playback and recording, verifies each change and attempts to roll back on failure. If unavailable, rename each endpoint in Windows Sound settings. The device IDs, driver name and signature stay intact. Some apps append the vendor name. Names are independent of scenes and remain with the third-party driver after uninstalling Zankyo.

### Native devices

The Zankyo device names below apply to Linux, Mac and Windows packages with the native driver. The Windows driver still needs a WDK build and Microsoft signing. With VB-CABLE, use the corresponding endpoints above.

Choose Zankyo - Game, Chat, Media or Aux in individual apps for separate faders. You can also drag apps using the default output from Unassigned to a channel. Apps explicitly set to a physical output bypass Global. Search, add or remove multiple inputs in the mic panel or Quick setup.

**Mac audio permissions**　Turning off Microphone capture releases the microphone and virtual recording devices while preserving your selections. Playback-only mixing uses Core Audio taps and may prompt for system audio recording permission. Microphone access is needed for active voice sends, monitoring and the setup mic test. macOS controls the privacy indicators.

You can skip setup and reopen it under Startup and devices in Settings. Use the power button at the top right to start or stop the engine. Click the status label beside it to see the active stream count.

## Adjust your mix

**The left fader controls your headphones or speakers. The right fader controls your stream.** On a mic track the left side lets you hear your own voice and the right side sends it to OBS. New faders start at 100%. Mic monitoring and streaming start muted. Use Quick setup on the Master card to select your monitor and main mic or toggle streaming to `Zankyo - Stream`.

On MacBooks, speaker echo cancellation defaults to on for each mic. It uses the built-in speaker output as a reference and runs before mic effects. Choose `Zankyo - Microphone` in your chat app. Selecting the physical mic directly bypasses processing. Headphones and external mics are unaffected, as is music you deliberately mix into the virtual mic.

On Mac, update the driver using the new installer. When Global is the default output, system volume and mute affect only the main local monitor. The stream, virtual microphone and raw loopback keep their own levels.

### Manage channels

- Click the plus under Output to create a software channel immediately. Name it, drag apps onto it and configure effects. Custom channels on Windows use software routing only.
- On Mac and Linux, switch between Software routing and System device in channel settings. Up to 16 custom system devices can be added. Both playback and recording endpoints follow the channel name. Software routing uses no device slots.
- Click the plus under Input for another microphone. Each track has its own inputs, capture switch, effects and sends. Processed voices can share `Zankyo - Microphone`. Muting all microphones preserves individual capture settings.
- Drag channels within a sidebar group or right-click to move or delete them. Once you have custom channels, choose Delete multiple in the mixer, check cards or use Select all, then click Delete. Built-in channels and the main microphone stay in place.

Click the percentage on the Chat side of the balance slider to favor chat with a 35% Game and 65% Chat split. Actual loudness depends on the apps. Choose Center to reset.

Drag from the dot below one card to the dot below another or click both dots in turn. You can link multiple pairs. Drag a card header to move it. Master always stays first.

## Share your processed voice

Put on headphones, select a physical input under Mic, apply the Voice preset and turn on Monitor my voice. Compare the input and processed meters as you speak. You can turn off monitoring without interrupting other sends.

The stream mix includes system audio from Global. Turn on Stream in the mixer and choose Zankyo - Stream as an Audio Input Capture in OBS. To include your voice, enable Send to Stream under Mic. On Mac the recording device appears while the engine is sending. The native Windows driver requests administrator approval on first use and keeps the device when sending stops.

For calls, select Zankyo - Microphone as the input. New configurations send only processed voice. To include music, unmute Media under Outputs → Mix into virtual microphone and start at low volume. Chat and Global audio are excluded. Mic mute affects voice only. Turn off Virtual mic to stop all sends to that device.

The stream, virtual mic and extra outputs have separate switches. Switching one off remembers its device. If another output has taken that device, choose a free one when you switch it back on.

Global, Game, Chat, Media and Aux each have matching playback and recording devices. Choose Zankyo - Media as your music player's output and TeamSpeak input to share the raw mix of every app on that device. This direct path works independently of the engine, faders, mutes and effects. Set volume in the player. Avoid using the same channel for both sides of a call.

## Uninstall

**Linux**　Close the window and wait for the engine to exit. Run `zankyo --cleanup` as your desktop user to remove virtual devices and the login entry, then `sudo apt remove zankyo` or `sudo pacman -R zankyo`. Settings remain in `$XDG_CONFIG_HOME/audiomanager`, usually `~/.config/audiomanager`. To remove just the devices, stop the engine and choose Settings → Startup and devices → Remove virtual devices.

**Mac**　The driver stays installed when you quit. Before deleting the app, stop the engine and choose Settings → Startup and devices → Virtual audio driver → Remove driver. Approve the administrator prompt. This removes the driver and optional driver monitor for all users and briefly interrupts audio. Turn off Start at login if enabled, choose Stop and quit, then move Zankyo.app to the Trash. Your settings remain.

**Windows**　Choose Stop and quit in the tray, then remove Zankyo through Installed apps. The uninstaller removes the app, its drivers, login item and optional monitor service. It keeps your settings unless you explicitly confirm removal in a separate prompt. External VST3 files are preserved on both platforms.

## Save your settings

A preset stores effects and their order for one channel. Click its header and drag the effects to reorder them. For example, put AI denoise before the limiter to reduce noise before controlling peaks.

A scene saves app assignments, balance, outputs and effects together. Open Scenes in the mixer, enter a name and choose Save scene. Your global mic mute stays in effect when you switch scenes.

Open Plugins above Settings at the bottom left. Choose Add plugin or Add folder, then Add to channel. You can also use Add effect from the channel page. Wet sets the proportion of processed audio.

Zankyo supports stereo VST3 audio effects with their default parameters. VST2, instruments and editor windows are unsupported. Load only trusted plugins and keep the original files in place.

## Everyday controls

Settings lets you change the language, appearance and accent color, turn off the startup animation or start at login. In-app shortcuts work while the window has focus. Volume shortcuts change the level by five percentage points. Press Backspace while recording a shortcut to clear it.

Drag the right edge of the sidebar left to switch to icons. Scroll with the wheel or trackpad to reach more channels. The top-left sidebar button hides or restores the sidebar. The shortcut is Command Shift S on Mac or Ctrl Shift S on Windows.

Open Settings → About to view the version, build date, contributors and license, copy version information or send feedback.

### System tray and menu bar

Click the menu bar icon on Mac or right-click the tray icon on Windows or Linux desktops with StatusNotifierItem support.

- Toggle the audio engine, stream and virtual microphone. Mute all microphones silences voices while keeping shared music live. Turn off the virtual microphone to stop sending both to voice chat.
- Monitor, stream and main mic each have a volume submenu. Mute them independently, adjust by five percentage points or reset to 100%. Resetting volume preserves mute.
- Jump directly to output and mixing controls, settings or the About page.

On Linux, minimize the window to keep mixing. Closing it stops the engine. On Windows and Mac, closing the window keeps the mixer running. Choose Show window in the menu bar or system tray to return, or Stop and quit to exit.

## Troubleshooting

**An app is missing.** Start playback and check Routing. Previously assigned apps are matched again when they play audio.

**The mic is on standby.** Zankyo opens the mic when a working monitor or send needs your voice. Turn off all voice sends and monitoring or mute the mic to release it. The setup test temporarily opens the mic.

**The mic is silent.** Check the meter and privacy settings in the guide. Check the global mute, monitoring and sends. Windows must allow desktop apps to access the microphone.

**Audio stopped after a device change.** Check the offline behavior under Startup and devices. Auto route releases control so apps return to their original playback path. Apps following the system use the default output. Silence tries to mute active assigned apps and may keep the background process running. Neither option can guarantee recovery after a forced shutdown of the engine or a driver fault.

If a Windows app stays muted, stop the engine, check its volume and mute in the system mixer, then retry with the default output and Dry preset.

Open Activity log from the list button at the top right. Check for local paths and device identifiers before sharing logs.

<details>
<summary>Developer guide</summary>

### Build and test

Use stable Rust with the 2024 edition, the native toolchain for the target platform and the checked-in Cargo.lock. Run these commands at the repository root.

```sh
cargo build --locked --bins
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Run `cargo run --locked -- --probe` to check virtual device pairs and session discovery. Rust tests live in `tests/unit`. On macOS, `sh tests/native/run.sh` tests the HAL bundle and portable Windows audio core.

On Debian, install Rust and `build-essential pkg-config libpulse-dev libxcb1-dev`, then run `sh packaging/linux/build.sh deb`. On Arch, install `base-devel rust libpulse libxcb` and run `sh packaging/linux/build.sh arch`. Packages appear in `target/linux/`. To install directly from the checkout on Arch, run `makepkg -si` in `packaging/linux`.

On macOS, install Xcode Command Line Tools and run `sh packaging/build-macos.sh` to build `target/release/Zankyo.pkg`. Set SIGN_IDENTITY and INSTALLER_IDENTITY for distribution signing.

On Windows, run `cargo build --release --locked --bin zankyo`. Use `makensis /INPUTCHARSET UTF8 packaging\zankyo.nsi` for the standard package. Add `/DDRIVER=..\target\windows-driver\signed` only when including a [signed native driver](drivers/windows/README.md). To cross-compile the application from macOS, install MinGW-w64 and run the following commands. The Windows build still needs hardware testing.

```sh
rustup target add x86_64-pc-windows-gnu
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc cargo build --release --locked --bins --target x86_64-pc-windows-gnu
makensis -DOUT=../target/x86_64-pc-windows-gnu/release packaging/zankyo.nsi
```

### Source layout

`src/main.rs` owns the window and application lifecycle. `src/config.rs` handles configuration and scenes. `src/overview.rs` and `src/track.rs` draw the mixer and channel pages. `src/channels.rs` identifies driver endpoints. `src/startup.rs` handles setup and signal probes.

`src/engine.rs` manages routing and fallback. `src/audio.rs` handles device I/O and resampling. `src/dsp.rs` processes stereo blocks of 480 frames at 48 kHz. Overlapping balance groups multiply monitor gains. Stream and virtual mic mixes are independent.

`src/macos.rs` uses Core Audio process taps. The setup probe leaves original playback audible. On Windows individually assigned apps use WASAPI process loopback and require build 20348 or later. Protected or exclusive streams may be unavailable.

`src/plugins.rs` handles discovery and communication. The main executable starts itself with `--vst-worker` to host each plugin in its own process via `src/plugins/worker.rs`. Each adds about 10 ms of buffering plus plugin latency. The mixer passes dry audio on load failure or timeout. The macOS app permits loading plugins signed by other developers. Use only trusted plugins.

### Runtime and diagnostics

The UI starts its per-user engine with `--engine`. Windows and Mac use `--tray` at login. Linux uses XDG autostart. After upgrading from Audio Manager, toggle Start at login off and on to update the executable path. The optional driver monitor only reports endpoint status. To test the service in an elevated PowerShell window in the release directory, use the command below. Replace install with uninstall to remove it.

```powershell
.\service-windows.ps1 install -Binary (Resolve-Path .\Zankyo.exe)
```

The bundle identifier and configuration location remain compatible with Audio Manager. `ProjectDirs::from("dev", "shizoukia", "AudioManager")` resolves the directory containing mixer.json, status.json and audio.log. The log records UTC timestamps, levels, processes, devices and errors. It rotates at 1 MiB and keeps audio.1.log. The viewer shows up to 250 entries.

Run `AUDIO_UI_SNAPSHOTS=target/previews cargo test --locked render_pages` for 940 by 560 BGRA snapshots. Test permission prompts, microphone monitoring, hot-plugging and crash recovery on real hardware.

Licensed under [GPL-3.0-only](LICENSE).

</details>
