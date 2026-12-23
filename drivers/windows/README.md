# Windows 虚拟音频设备

## 单独检测 SAR 0.13.1

在 Windows 11 x64 双击 `Zankyo-SAR-Check.exe`。工具无需管理员权限，不安装驱动，不播放或录制音频。它检查系统架构、安全启动状态、内核服务、即插即用设备、驱动文件和 ASIO 注册信息。可用「复制报告」手动分享检测结果。

未安装时只能预检。需要实际验证加载时，使用 [SAR 0.13.1 官方发布页](https://github.com/eiz/SynchronousAudioRouter/releases/tag/v0.13.1) 的 x64 安装包。保留系统安全设置，安装后点「重新检测」。若安装回滚，另保留安装程序的报错。驱动文件比对使用该安装包中 `SynchronousAudioRouter.sys` 的 SHA-256，不能代替 Windows 的签名验证。只有在 ASIO 宿主启动 SAR 后才会出现活动端点，计数仅覆盖可通过设备接口名称或父设备识别的端点。

在项目根目录用 MinGW-w64 运行 `sh drivers/windows/sar/build.sh`，输出在 `target/x86_64-pc-windows-gnu/release/`。此工具独立于混音器和安装器。

如果设备管理器显示代码 39，先看「设备 NTSTATUS」。代码 39 只表明驱动无法加载，服务退出码 1077 表示本次开机后服务管理器尚未尝试启动该服务。检测工具只在设备或服务报告相关错误时查询代码完整性和即插即用日志。每个日志最多检查最近 7 天的 512 条记录，最多显示 3 条匹配 SAR 的事件时间、编号和状态码。历史事件可能来自之前的安装或启动。

如果设备 NTSTATUS 为 0xC0E90002，Windows 应用程序控制策略阻止了驱动加载。代码完整性事件 3077 表示强制阻止，3076 是审核记录。仅凭这些编号无法确定是哪条规则。重装同一版本或调整 ASIO 配置无法解除策略阻止。

## Zankyo 自研驱动

每个通道由一个独立的 PortCls/WaveRT 适配器提供。每个适配器有同名的播放端和录音端。Windows 可能把名称显示为「扬声器 (Zankyo - Game)」或「麦克风 (Zankyo - Game)」。

| 通道 | 选择播放端 | 选择录音端 |
| --- | --- | --- |
| Zankyo - Global | 直接送往主控的应用 | Zankyo |
| Zankyo - Game、Chat、Media、Aux | 各个游戏、聊天或媒体应用 | Zankyo |
| Zankyo - Microphone | Zankyo 的麦克风发送 | 通话或录制软件 |
| Zankyo - Stream | Zankyo 的直播发送 | OBS 的音频输入采集 |

主控监听应指向实体耳机或音箱。Windows 上每对设备都能在系统声音设置中看到，其他拥有音频输入权限的软件也能采集对应录音端。不要把同一条虚拟线缆的返回端接回它的播放端。

## 构建和签名

在 Windows x64 上准备 Visual Studio 2022 的 C++ 工具、Windows SDK 和 WDK 10.0.26100.0。在仓库根目录用 PowerShell 执行以下命令。使用匹配的 28000 系列开发工具时，改用 VS 2026，并传入 -WdkVersion 10.0.28000.0。

```powershell
.\drivers\windows\build.ps1
```

构建脚本编译内核驱动，生成包含 7 个内置硬件 ID 的 INF，运行 InfVerif 和 Inf2Cat。产物位于 target\windows-driver\unsigned，调试符号位于上级目录。脚本不会安装设备。**未经微软签名的构建不能用于正常安装。** 按[微软的驱动签名要求](https://learn.microsoft.com/windows-hardware/drivers/dashboard/code-signing-reqs)完成适用的签名与验证流程后，将签名后的 zankyoaudio.inf、zankyoaudio.sys、zankyoaudio.cat 放进 target\windows-driver\signed，供安装程序打包。不要更改已签名的文件。

## 安装和卸载

通常由安装程序在管理员权限下调用。需要单独测试签名包时，可在管理员 PowerShell 中从仓库根目录执行以下命令。第一条创建默认六组设备，第二条保留已有设备并补装 Stream。只运行第二条也可以一次装齐。

```powershell
.\drivers\windows\install.ps1 -Action Install -Package .\target\windows-driver\signed
.\drivers\windows\install.ps1 -Action Install -Package .\target\windows-driver\signed -Stream
```

Windows 只创建内置通道，额外通道在软件中分流。卸载脚本仍可识别并清理旧版本的 Custom01 至 Custom16 设备。给已安装的 VB-CABLE 改显示名不会修改驱动包，也无需重新签名。

卸载之前退出 Zankyo 并关闭占用端点的应用。脚本检查硬件 ID，只移除本项目的固定设备实例，并按供应商、设备类和 INF 名清理驱动包。

```powershell
.\drivers\windows\install.ps1 -Action Uninstall
```

## 验证

可在任意 C++17 环境单独验证 PCM 编解码、队列延迟、断流、通道隔离和时钟累计。以下命令从仓库根目录运行。

```sh
sh tests/native/run.sh
```

真机验收时，建议使用共享模式，两端保持相同的 48 kHz 双声道 PCM 位深，默认 32 位。分别向 Game 和 Chat 播放不同音频，检查监听和 Stream 推子的独立性。依次关闭并重开各发送端，确认没有旧音频或串音。验证麦克风降噪后的录音、重复安装和卸载。队列初始延迟为 96 帧，实际端到端延迟还包括 Windows 共享模式缓冲及应用处理时间。

驱动、构建脚本及可移植测试改编自 [Cableloom 固定版本](https://github.com/n3dypop/cableloom/tree/e2cc1d101bcd60731b0a551e30607d924b8854aa)，保留 [MIT 许可](LICENSE.Cableloom)。该版本移除了上游的自定义控制设备和管理协议，用各自独立的设备实例、固定队列延迟和系统音频接口传输声音。Windows 驱动加载与实际传音仍需在已签名的 Windows 环境验证。
