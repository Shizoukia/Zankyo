#pragma once
#include <string>
#include <string_view>
#include <cwctype>

namespace sar {
inline std::wstring eventSummary(std::wstring xml) {
    using std::wstring;
    using std::wstring_view;
    for (auto& ch : xml) ch = ch == L'"' ? L'\'' : std::towlower(ch);
    if (xml.find(L"synchronousaudiorouter.sys<") == wstring::npos &&
        xml.find(L">synchronousaudiorouter<") == wstring::npos &&
        xml.find(L"sw\\{0bcffa5c-e754-48cf-a783-a64c0dc0bb2c}") == wstring::npos)
        return {};
    auto field = [&](wstring_view tag, wchar_t end, wstring_view allowed) -> wstring {
        auto pos = xml.find(tag);
        if (pos == wstring::npos) return {};
        pos = xml.find(end, pos + tag.size());
        if (pos == wstring::npos) return {};
        auto stop = xml.find_first_of(L"<'", ++pos);
        if (stop == wstring::npos || stop - pos > 36) return {};
        auto value = xml.substr(pos, stop - pos);
        return value.find_first_not_of(allowed) == wstring::npos ? value : wstring();
    };
    wstring id = field(L"<eventid", L'>', L"0123456789");
    if (id.empty()) return {};
    auto time = field(L"systemtime=", L'\'', L"0123456789-:.tz");
    if (time.size() >= 19) {
        time.resize(19);
        time[10] = L' ';
        time += L" UTC  ";
    } else time.clear();
    wstring line = time + L"事件 " + id;
    for (auto tag : {L"name='problemstatus'", L"name='status'", L"name='errorcode'"}) {
        auto code = field(tag, L'>', L"0123456789abcdefx-");
        if (!code.empty()) {
            line += L"  状态 " + code;
            break;
        }
    }
    return line;
}
}
