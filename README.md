<img src="assets/Zankyo.png" width="96" alt="Zankyo">

# Zankyo · 残响

[0.1 Pre-Release](https://github.com/Shizoukia/Zankyo/releases) · [构建](https://github.com/Shizoukia/Zankyo/actions/workflows/build.yml) · [GPL-3.0](LICENSE) · [English](README.en.md)

桌面混音器。把游戏、语音和音乐分到不同通道，分别控制耳机和 OBS 听到的声音。

![Zankyo 混音台](docs/mixer-zh.png)

## 安装

从 [Releases](https://github.com/Shizoukia/Zankyo/releases) 下载对应的安装包。在「设置 → 关于」检查更新。访问私有仓库需先用 `gh auth login` 登录有权限的账号。

| 系统 | 安装包 | 音频支持 |
| --- | --- | --- |
| macOS 14.2+ · Apple Silicon | `Zankyo.pkg` | 内含 Core Audio 驱动。安装时会短暂中断音频，预览版未经公证 |
| Windows 11 · x64 | `Zankyo-Setup.exe` | 支持应用分流。OBS 和虚拟麦克风需分别分配 [VB-CABLE](https://vb-audio.com/Cable/) 线路 |
| Debian / Ubuntu · amd64 | `sudo apt install ./zankyo_*.deb` | PipeWire + pipewire-pulse 或 PulseAudio |
| Arch Linux · x86_64 | `sudo pacman -U ./zankyo-*.pkg.tar.zst` | 同上 |

## 混音

1. 在「输出与混音」中选择耳机或音箱，开启音频引擎。未分配的应用通过 `Global` 播放，Windows 需先分配对应线路。
2. 把播放中的应用拖到通道。点「输出」旁的 **＋** 新建软件通道，macOS 和 Linux 也可以在通道详情中注册系统设备。
3. **耳机**控制本地监听，**纸飞机**控制发送到 Stream。两路独立静音，麦克风默认不监听、不送直播。

| 用途 | 操作 |
| --- | --- |
| 听自己的声音 | 选好麦克风，点亮麦克风卡片左侧耳机。建议佩戴耳机，防止啸叫 |
| OBS 直播 | 开启 Stream，在 OBS 添加「音频输入采集」并选择 `Zankyo - Stream`。需要人声时点亮麦克风右侧纸飞机 |
| 语音通话 | 选择 `Zankyo - Microphone`。要分享音乐，在「混入虚拟麦克风」中开启媒体 |
| Windows 虚拟输入 | 在通话软件或 OBS 中选择相应线路的录音端，例如 `CABLE Output` |

麦克风支持 RNNoise 降噪、噪声门、均衡器、压缩器、限幅器、增益和 VST3。Mac 内置麦克风与扬声器配合使用时默认开启 AEC3 回声消除。输入有电平但处理后无声时，先降低噪声门门限或临时关闭它。

## 构建

使用稳定版 Rust。推送到 `main` 或提交 PR 会触发三端构建。推送与 Cargo 版本匹配的标签（如 `v0.1.0-pre.1`）后，[Actions](.github/workflows/build.yml) 会在测试通过后发布安装包和校验文件。

| 平台 | 依赖 | 命令 |
| --- | --- | --- |
| macOS | Xcode 26+ | `sh packaging/build-macos.sh` |
| Windows | MSVC、Windows SDK、NSIS | `cargo build --release --locked`，再运行 `makensis /INPUTCHARSET UTF8 packaging\zankyo.nsi` |
| Debian | build-essential、pkg-config、libpulse-dev、libxcb1-dev | `sh packaging/linux/build.sh deb` |
| Arch | base-devel、libpulse、libxcb | `sh packaging/linux/build.sh arch` |

## 卸载

- **macOS**　停止引擎，在「设置 → 启动与设备」关闭登录启动、清理驱动，再退出并移除应用。
- **Windows**　从托盘停止并退出，再从「已安装的应用」卸载。只有另行确认才会删除个人设置。
- **Linux**　退出后以普通用户运行 `zankyo --cleanup`，再运行 `sudo apt remove zankyo` 或 `sudo pacman -R zankyo`。
