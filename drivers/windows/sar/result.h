#pragma once
#include <cstdint>

enum class State { unknown, missing, stopped, running, error, blocked };

struct Result {
    State service = State::unknown;
    State device = State::unknown;
    bool asioRegistered = false;
    bool x64 = true;
    bool matchingFile = false;
    unsigned problem = 0;
    std::uint32_t problemStatus = 0;
    int playback = -1;
    int recording = -1;

    bool policyBlocked() const {
        return (device == State::error || device == State::blocked) && problemStatus == 0xc0e90002;
    }

    const wchar_t* summary() const {
        if (!x64)
            return L"系统不是 x64 内核，无法加载 SAR 0.13.1 x64 驱动。";
        if (policyBlocked())
            return L"Windows 应用程序控制策略已阻止加载 SAR 驱动。";
        if (device == State::blocked || service == State::blocked)
            return L"Windows 报告驱动签名或映像验证失败。";
        if (device == State::error && problem == 39) {
            switch (problemStatus) {
            case 0xc0000428: return L"代码 39：Windows 未能验证驱动映像的签名或哈希。";
            case 0xc0000603: return L"代码 39：Windows 报告驱动映像证书已撤销。";
            case 0xc000036b:
            case 0xc000036c: return L"代码 39：Windows 已阻止加载驱动，请查看相关事件。";
            case 0xc0000424: return L"代码 39：Windows 因兼容性问题阻止了驱动加载。";
            case 0xc000007b: return L"代码 39：驱动或依赖文件的映像格式无效。";
            case 0xc0000034:
            case 0xc0000135: return L"代码 39：加载所需的对象或依赖项未找到。";
            case 0xc0000139:
            case 0xc0000262:
            case 0xc0000263: return L"代码 39：驱动依赖的函数入口不可用。";
            case 0xc000038e: return L"代码 39：上一次驱动卸载未完成，请重启后复测。";
            default: return L"代码 39：Windows 未能加载 SAR 驱动，原因尚未确认。";
            }
        }
        if (device == State::error)
            return L"SAR 设备出现问题，请查看下方的设备管理器错误码。";
        if (device == State::missing && service == State::missing)
            return L"未检测到 SAR 驱动，暂时无法判断能否加载。";
        if (device == State::unknown || service == State::unknown)
            return L"读取驱动状态失败，暂时无法判断。";
        if (service != State::running || device != State::running)
            return L"SAR 未完全启动，尚未验证加载成功。";
        if (!matchingFile)
            return L"SAR 正在运行，未确认磁盘文件为官方 0.13.1 x64。";
        if (!asioRegistered)
            return L"SAR 驱动已启动，未确认 64 位 ASIO 注册完整。";
        if (playback < 1 || recording < 1)
            return L"SAR 驱动已启动，尚未同时检测到活动播放和录音端点。";
        return L"SAR 驱动已启动，检测到播放和录音端点。";
    }
};
