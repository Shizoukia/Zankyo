#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <initguid.h>
#include <devguid.h>
#include <devpkey.h>
#include <cfgmgr32.h>
#include <setupapi.h>
#include <shellapi.h>
#include <wincrypt.h>
#include <winevt.h>
#include <mmdeviceapi.h>
#include <functiondiscoverykeys_devpkey.h>
#include <wrl/client.h>
#include <string>
#include <vector>
#include "result.h"
#include "events.h"

using std::wstring;
using std::to_wstring;
using Microsoft::WRL::ComPtr;

constexpr auto serviceName = L"SynchronousAudioRouter";
constexpr auto hardwareId = L"SW\\{0BCFFA5C-E754-48CF-A783-A64C0DC0BB2C}";
constexpr auto asioId = L"{0569D852-1F6A-44A7-B7B5-EFB78B66BE21}";

static wstring registry(const wstring& key, const wchar_t* field) {
    wchar_t text[2048]{};
    DWORD size = sizeof(text);
    if (RegGetValueW(HKEY_LOCAL_MACHINE, key.c_str(), field, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                     nullptr, text, &size) != ERROR_SUCCESS) return {};
    return text;
}

static wstring systemPath(const wchar_t* suffix) {
    wchar_t windows[MAX_PATH]{};
    if (!GetWindowsDirectoryW(windows, MAX_PATH)) return {};
    return wstring(windows) + suffix;
}

static wstring hashDriver(const wstring& path) {
    HANDLE file = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_DELETE,
                              nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return {};
    BYTE data[44392]{};
    DWORD count = 0;
    LARGE_INTEGER size{};
    bool read = GetFileSizeEx(file, &size) && size.QuadPart == sizeof(data) &&
                ReadFile(file, data, sizeof(data), &count, nullptr) && count == sizeof(data);
    CloseHandle(file);
    if (!read) return size.QuadPart != sizeof(data) ? L"大小不符" : L"";
    BYTE hash[32]{};
    DWORD length = sizeof(hash);
    if (!CryptHashCertificate2(L"SHA256", 0, nullptr, data, count, hash, &length)) return {};
    wstring result;
    for (BYTE b : hash) {
        constexpr auto digits = L"0123456789abcdef";
        result += digits[b >> 4];
        result += digits[b & 15];
    }
    return result;
}

static wstring property(DEVINST node, const DEVPROPKEY& key) {
    wchar_t value[1024]{};
    ULONG size = sizeof(value);
    DEVPROPTYPE type = 0;
    if (CM_Get_DevNode_PropertyW(node, &key, &type, reinterpret_cast<PBYTE>(value), &size, 0) != CR_SUCCESS ||
        type != DEVPROP_TYPE_STRING) return {};
    return value;
}

static bool belongsToSar(DEVINST node) {
    if (!_wcsicmp(property(node, DEVPKEY_Device_Service).c_str(), serviceName)) return true;
    wchar_t ids[2048]{};
    ULONG size = sizeof(ids);
    DEVPROPTYPE type = 0;
    if (CM_Get_DevNode_PropertyW(node, &DEVPKEY_Device_HardwareIds, &type, reinterpret_cast<PBYTE>(ids),
                                &size, 0) != CR_SUCCESS || type != DEVPROP_TYPE_STRING_LIST) return false;
    for (const wchar_t* id = ids; *id; id += wcslen(id) + 1)
        if (!_wcsicmp(id, hardwareId)) return true;
    return false;
}

static void readProblemStatus(DEVINST node, Result& result, wstring& log) {
    ULONG code = 0, size = sizeof(code);
    DEVPROPTYPE type = 0;
    CONFIGRET status = CM_Get_DevNode_PropertyW(node, &DEVPKEY_Device_ProblemStatus, &type,
                                               reinterpret_cast<PBYTE>(&code), &size, 0);
    if (status != CR_SUCCESS || size != sizeof(code) || type != DEVPROP_TYPE_NTSTATUS) {
        log += L"设备 NTSTATUS：不可用（配置管理器返回 " + to_wstring(status) + L"）\r\n";
        return;
    }
    result.problemStatus = code;
    wchar_t hex[16]{};
    swprintf(hex, 16, L"0x%08lX", code);
    log += wstring(L"设备 NTSTATUS：") + hex + L"\r\n";
    if (!code) return;
    wchar_t message[512]{};
    if (FormatMessageW(FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_IGNORE_INSERTS,
                       GetModuleHandleW(L"ntdll.dll"), code, 0, message, 512, nullptr)) {
        wstring text(message);
        text.erase(text.find_last_not_of(L"\r\n ") + 1);
        log += text + L"\r\n";
    }
}

static void checkDevice(Result& result, wstring& log) {
    HDEVINFO devices = SetupDiGetClassDevsW(&GUID_DEVCLASS_MEDIA, nullptr, nullptr, DIGCF_PRESENT);
    if (devices == INVALID_HANDLE_VALUE) {
        log += L"设备管理器读取失败，错误 " + to_wstring(GetLastError()) + L"\r\n";
        return;
    }
    SP_DEVINFO_DATA info{};
    info.cbSize = sizeof(info);
    for (DWORD i = 0; ; ++i) {
        if (!SetupDiEnumDeviceInfo(devices, i, &info)) {
            DWORD error = GetLastError();
            if (error == ERROR_NO_MORE_ITEMS) {
                result.device = State::missing;
                log += L"设备管理器：未找到当前连接的 SAR 音频设备\r\n";
            } else log += L"枚举设备失败，错误 " + to_wstring(error) + L"\r\n";
            break;
        }
        if (!belongsToSar(info.DevInst)) continue;
        log += L"设备管理器：找到 SAR，驱动版本 " + property(info.DevInst, DEVPKEY_Device_DriverVersion) + L"\r\n";
        ULONG flags = 0, problem = 0;
        CONFIGRET status = CM_Get_DevNode_Status(&flags, &problem, info.DevInst, 0);
        if (status != CR_SUCCESS) log += L"设备状态读取失败，错误 " + to_wstring(status) + L"\r\n";
        else if (flags & DN_HAS_PROBLEM) {
            result.problem = problem;
            result.device = problem == CM_PROB_UNSIGNED_DRIVER ? State::blocked : State::error;
            log += L"设备管理器错误码：" + to_wstring(problem) + L"\r\n";
            readProblemStatus(info.DevInst, result, log);
        } else {
            result.device = flags & DN_STARTED ? State::running : State::stopped;
            log += result.device == State::running ? L"设备：已启动\r\n" : L"设备：未启动\r\n";
        }
        break;
    }
    SetupDiDestroyDeviceInfoList(devices);
}

static void checkService(Result& result, wstring& log) {
    SC_HANDLE manager = OpenSCManagerW(nullptr, nullptr, SC_MANAGER_CONNECT);
    if (!manager) {
        log += L"无法连接服务管理器，错误 " + to_wstring(GetLastError()) + L"\r\n";
        return;
    }
    SC_HANDLE service = OpenServiceW(manager, serviceName, SERVICE_QUERY_STATUS);
    DWORD error = service ? ERROR_SUCCESS : GetLastError();
    CloseServiceHandle(manager);
    if (!service) {
        if (error == ERROR_SERVICE_DOES_NOT_EXIST) {
            result.service = State::missing;
            log += L"内核服务：未注册\r\n";
        } else log += L"内核服务读取失败，错误 " + to_wstring(error) + L"\r\n";
        return;
    }
    SERVICE_STATUS state{};
    if (!QueryServiceStatus(service, &state))
        log += L"无法读取服务状态，错误 " + to_wstring(GetLastError()) + L"\r\n";
    else if (state.dwCurrentState == SERVICE_RUNNING && state.dwServiceType == SERVICE_KERNEL_DRIVER) {
        result.service = State::running;
        log += L"内核服务：正在运行\r\n";
    } else {
        result.service = state.dwWin32ExitCode == ERROR_INVALID_IMAGE_HASH ? State::blocked : State::stopped;
        log += L"内核服务：状态 " + to_wstring(state.dwCurrentState) + L"，退出码 " + to_wstring(state.dwWin32ExitCode) + L"\r\n";
        if (state.dwWin32ExitCode == ERROR_SERVICE_NEVER_STARTED)
            log += L"1077：本次开机以来服务管理器未尝试启动该服务。\r\n";
    }
    CloseServiceHandle(service);
}

static void checkAsio(Result& result, wstring& log) {
    wstring key = L"SOFTWARE\\ASIO\\Synchronous Audio Router";
    wstring clsid = registry(key, L"CLSID");
    wstring module = registry(wstring(L"SOFTWARE\\Classes\\CLSID\\") + asioId + L"\\InprocServer32", nullptr);
    if (clsid.empty()) log += L"ASIO x64：未找到注册项\r\n";
    else if (_wcsicmp(clsid.c_str(), asioId)) log += L"ASIO x64：注册项与 0.13.1 不符\r\n";
    else if (module.empty() || GetFileAttributesW(module.c_str()) == INVALID_FILE_ATTRIBUTES)
        log += L"ASIO x64：未找到已注册的组件文件\r\n";
    else {
        result.asioRegistered = true;
        log += L"ASIO x64：已注册，组件文件存在\r\n";
    }
}

static wstring textProperty(IPropertyStore* store, const PROPERTYKEY& key) {
    PROPVARIANT value{};
    wstring text;
    if (SUCCEEDED(store->GetValue(key, &value)) && value.vt == VT_LPWSTR && value.pwszVal)
        text = value.pwszVal;
    PropVariantClear(&value);
    return text;
}

static int countEndpoints(IMMDeviceEnumerator* enumerator, EDataFlow flow) {
    ComPtr<IMMDeviceCollection> devices;
    UINT count = 0;
    if (FAILED(enumerator->EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE, &devices)) ||
        FAILED(devices->GetCount(&count))) return -1;
    int matched = 0;
    for (UINT i = 0; i < count; ++i) {
        ComPtr<IMMDevice> device;
        ComPtr<IPropertyStore> props;
        if (FAILED(devices->Item(i, &device)) || FAILED(device->OpenPropertyStore(STGM_READ, &props))) continue;
        wstring instance = textProperty(props.Get(), PKEY_Device_InstanceId);
        bool found = !_wcsicmp(textProperty(props.Get(), PKEY_DeviceInterface_FriendlyName).c_str(),
                              L"Synchronous Audio Router");
        DEVINST node = 0;
        if (!found && !instance.empty() && CM_Locate_DevNodeW(&node, instance.data(), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS) {
            for (int depth = 0; depth < 4 && !found; ++depth) {
                found = belongsToSar(node);
                DEVINST parent = 0;
                if (CM_Get_Parent(&parent, node, 0) != CR_SUCCESS) break;
                node = parent;
            }
        }
        if (found) ++matched;
    }
    return matched;
}

static void recentEvents(const wchar_t* channel, const wchar_t* title, wstring& log) {
    log += wstring(title) + L"：\r\n";
    EVT_HANDLE query = EvtQuery(nullptr, channel, L"*[System[TimeCreated[timediff(@SystemTime) <= 604800000]]]",
                                EvtQueryChannelPath | EvtQueryReverseDirection);
    if (!query) {
        auto error = GetLastError();
        log += L"  无法读取日志，错误 " + to_wstring(error) + L"\r\n";
        return;
    }
    DWORD matched = 0, scanned = 0, skipped = 0;
    std::vector<wchar_t> xml(4096);
    while (scanned < 512 && matched < 3) {
        EVT_HANDLE events[16]{};
        DWORD count = 0;
        if (!EvtNext(query, 16, events, 500, 0, &count)) {
            DWORD error = GetLastError();
            if (error != ERROR_NO_MORE_ITEMS)
                log += L"  查询中断，错误 " + to_wstring(error) + L"\r\n";
            break;
        }
        if (!count) break;
        for (DWORD i = 0; i < count; ++i) {
            DWORD bytes = 0, properties = 0;
            auto render = [&] {
                return EvtRender(nullptr, events[i], EvtRenderEventXml, DWORD(xml.size() * sizeof(wchar_t)),
                                 xml.data(), &bytes, &properties);
            };
            bool ok = render();
            if (!ok && GetLastError() == ERROR_INSUFFICIENT_BUFFER && bytes <= 256 * 1024) {
                xml.resize(bytes / sizeof(wchar_t) + 1);
                ok = render();
            }
            EvtClose(events[i]);
            ++scanned;
            if (!ok) {
                ++skipped;
                continue;
            }
            auto line = sar::eventSummary(xml.data());
            if (!line.empty() && matched < 3) {
                log += L"  " + line + L"\r\n";
                ++matched;
            }
        }
    }
    EvtClose(query);
    if (!matched) log += L"  未在已检查的 " + to_wstring(scanned) + L" 条记录中匹配到 SAR\r\n";
    if (skipped) log += L"  无法解析 " + to_wstring(skipped) + L" 条记录\r\n";
}

static wstring inspect(Result& result) {
    const wstring version = L"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    wstring log = L"Zankyo 检测 1.2  /  SAR 0.13.1 x64\r\nWindows Build " + registry(version,L"CurrentBuildNumber");
    SYSTEM_INFO info{};
    GetNativeSystemInfo(&info);
    result.x64 = info.wProcessorArchitecture == PROCESSOR_ARCHITECTURE_AMD64;
    log += result.x64 ? L"  x64\r\n" : L"  非 x64 内核，不支持此驱动\r\n";
    DWORD enabled = 0, size = sizeof(enabled);
    auto status = RegGetValueW(HKEY_LOCAL_MACHINE, L"SYSTEM\\CurrentControlSet\\Control\\SecureBoot\\State",
                               L"UEFISecureBootEnabled", RRF_RT_REG_DWORD, nullptr, &enabled, &size);
    log += L"安全启动：";
    log += status != ERROR_SUCCESS ? L"未知\r\n" : enabled ? L"开启\r\n" : L"关闭\r\n";
    checkService(result, log);
    checkDevice(result, log);
    wstring hash = hashDriver(systemPath(L"\\System32\\drivers\\SynchronousAudioRouter.sys"));
    result.matchingFile = hash == L"f0bbaf5d4ce4d9e1ebfcbd6240f0660ff1dd90a179bc1beaad5a6fc828913fed";
    log += L"磁盘驱动文件：";
    log += hash.empty() ? L"未找到或不可读\r\n" : result.matchingFile ? L"与官方 0.13.1 x64 一致\r\n" : L"与官方 0.13.1 x64 不同\r\n";
    checkAsio(result, log);
    ComPtr<IMMDeviceEnumerator> enumerator;
    if (SUCCEEDED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&enumerator)))) {
        result.playback = countEndpoints(enumerator.Get(), eRender);
        result.recording = countEndpoints(enumerator.Get(), eCapture);
    }
    if (result.playback < 0 || result.recording < 0) log += L"无法枚举活动音频端点\r\n";
    else log += L"可识别的活动 SAR 端点：播放 " + to_wstring(result.playback) + L"，录音 " + to_wstring(result.recording) + L"\r\n";
    log += L"\r\n";
    if (result.device == State::error || result.device == State::blocked || result.service == State::blocked) {
        log += L"最近 7 天的 SAR 相关事件（历史记录，仅供参考）\r\n";
        recentEvents(L"Microsoft-Windows-CodeIntegrity/Operational", L"代码完整性", log);
        recentEvents(L"Microsoft-Windows-Kernel-PnP/Configuration", L"即插即用", log);
        log += L"\r\n";
    }
    if (!result.x64)
        log += L"请在 Intel 或 AMD 的 Windows x64 电脑上检测。\r\n";
    else if (result.device == State::missing && result.service == State::missing) {
        if (status == ERROR_SUCCESS && enabled)
            log += L"0.13.1 使用旧版交叉签名，当前安全启动策略可能阻止加载。\r\n";
        log += L"请在安装 SAR 0.13.1 x64 后重新检测。若安装失败，请保留安装错误信息。\r\n";
    }
    else if (result.policyBlocked())
        log += L"重装同一版本或调整 ASIO 配置无法解除策略阻止。建议使用软件分流或符合当前策略的虚拟声卡。\r\n";
    else if (result.device == State::blocked || result.service == State::blocked)
        log += L"请保留系统安全设置。可使用已签名的兼容驱动或软件分流。\r\n";
    else if (result.service == State::running && result.device == State::running)
        log += L"在 ASIO 宿主中启动 SAR 并配置播放和录音端点，再点“重新检测”。端点计数不代表已验证传音。\r\n";
    log += L"本工具不会安装或启动驱动，不会录音，也不会更改系统设置。";
    return log;
}

static INT_PTR CALLBACK dialog(HWND window, UINT message, WPARAM param, LPARAM) {
    static wstring report;
    if (message == WM_INITDIALOG) {
        auto icon = LoadIconW(GetModuleHandleW(nullptr), MAKEINTRESOURCEW(1));
        SendMessageW(window, WM_SETICON, ICON_BIG, reinterpret_cast<LPARAM>(icon));
        PostMessageW(window, WM_COMMAND, IDOK, 0);
        return TRUE;
    }
    if (message == WM_CLOSE || (message == WM_COMMAND && LOWORD(param) == IDCANCEL)) {
        EndDialog(window, 0);
        return TRUE;
    }
    if (message != WM_COMMAND) return FALSE;
    switch (LOWORD(param)) {
    case IDOK: {
        Result result;
        wstring details = inspect(result);
        report = wstring(result.summary()) + L"\r\n" + details;
        SetDlgItemTextW(window, 101, result.summary());
        SetDlgItemTextW(window, 102, details.c_str());
        SetDlgItemTextW(window, 104, L"复制报告");
        break;
    }
    case 103:
        ShellExecuteW(window,L"open",L"https://github.com/eiz/SynchronousAudioRouter/releases/tag/v0.13.1",nullptr,nullptr,SW_SHOWNORMAL);
        break;
    case 104: {
        size_t bytes = (report.size() + 1) * sizeof(wchar_t);
        auto memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
        auto data = memory ? GlobalLock(memory) : nullptr;
        bool copied = false;
        if (data) {
            memcpy(data, report.c_str(), bytes);
            GlobalUnlock(memory);
            if (OpenClipboard(window)) {
                copied = EmptyClipboard() && SetClipboardData(CF_UNICODETEXT, memory);
                CloseClipboard();
            }
        }
        if (!copied && memory) GlobalFree(memory);
        SetDlgItemTextW(window, 104, copied ? L"已复制" : L"复制失败");
        break;
    }
    default: return FALSE;
    }
    return TRUE;
}

int WINAPI wWinMain(HINSTANCE app, HINSTANCE, PWSTR, int) {
    SetProcessDPIAware();
    HRESULT init = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    auto code = DialogBoxParamW(app, MAKEINTRESOURCEW(1), nullptr, dialog, 0);
    if (SUCCEEDED(init)) CoUninitialize();
    return code == -1 ? 1 : 0;
}
