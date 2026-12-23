#include "../../drivers/windows/driver/core.hpp"
#include "../../drivers/windows/sar/result.h"
#include "../../drivers/windows/sar/events.h"
#include <string_view>
#include <initializer_list>
#include <cstdio>
#include <cstdlib>
#include <memory>
using namespace cableloom;
#define REQUIRE(x)                                                                                           \
    do {                                                                                                     \
        if (!(x)) {                                                                                          \
            std::fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #x);                                \
            std::exit(1);                                                                                    \
        }                                                                                                    \
    } while (0)
static void checkSarResults() {
    Result sar;
    auto shows = [&](const wchar_t* text) {
        return std::wstring_view(sar.summary()).find(text) != std::wstring_view::npos;
    };
    REQUIRE(shows(L"读取驱动状态失败"));
    sar.device = sar.service = State::missing;
    REQUIRE(shows(L"未检测到 SAR"));
    sar.device = State::blocked;
    REQUIRE(shows(L"签名"));
    sar.device = State::error;
    REQUIRE(shows(L"错误码"));
    sar.problem = 39;
    sar.service = State::stopped;
    sar.asioRegistered = true;
    sar.matchingFile = true;
    REQUIRE(shows(L"原因尚未确认"));
    sar.problemStatus = 0xc0e90002;
    REQUIRE(sar.policyBlocked());
    REQUIRE(shows(L"应用程序控制策略已阻止"));
    REQUIRE(sar::eventSummary(LR"(<EventID>3077</EventID><Data>\Device\SynchronousAudioRouter.sys</Data><Data Name="Status">0xC0E90002</Data>)") == L"事件 3077  状态 0xc0e90002");
    sar.problemStatus = 0xc0000428;
    REQUIRE(!sar.policyBlocked());
    REQUIRE(shows(L"哈希"));
    sar.problemStatus = 0xc0000424;
    REQUIRE(shows(L"兼容性"));
    sar.problemStatus = 0xc0000263;
    REQUIRE(shows(L"函数入口"));
    sar.problemStatus = 0xc000026c;
    REQUIRE(shows(L"原因尚未确认"));
    sar = Result{};
    const auto event = LR"(<EventID>411</EventID><TimeCreated SystemTime="2026-09-12T03:12:01.123Z"/>
      <Data Name='ServiceName'>SynchronousAudioRouter</Data><Data Name="ProblemStatus">0xC0000428</Data>)";
    REQUIRE(sar::eventSummary(event) == L"2026-09-12 03:12:01 UTC  事件 411  状态 0xc0000428");
    REQUIRE(sar::eventSummary(LR"(<EventID>3077</EventID><Data>\Device\Private\SynchronousAudioRouter.sys</Data>)") == L"事件 3077");
    REQUIRE(sar::eventSummary(L"<EventID>3077</EventID><Data>Unrelated.sys</Data>").empty());
    REQUIRE(sar::eventSummary(L"<EventID>42</EventID><Data Name='Status'>Private</Data><Data>SynchronousAudioRouter</Data>") == L"事件 42");
    sar.service = State::stopped;
    sar.device = State::running;
    REQUIRE(shows(L"未完全启动"));
    sar.service = State::running;
    REQUIRE(shows(L"未确认磁盘文件"));
    sar.matchingFile = true;
    REQUIRE(shows(L"ASIO"));
    sar.asioRegistered = true;
    sar.playback = 1;
    sar.recording = 0;
    REQUIRE(shows(L"尚未同时检测"));
    sar.recording = 1;
    REQUIRE(shows(L"检测到播放和录音端点"));
    sar.x64 = false;
    REQUIRE(shows(L"无法加载"));
    std::puts("PASS: SAR driver and ASIO status reporting.");
}

int main() {
    checkSarResults();
    auto q = std::make_unique<DelayLine>();
    q->reset(96);
    for (int32_t i = 0; i < 200000; ++i) {
        Frame input{static_cast<int32_t>(static_cast<uint32_t>(i) * 2654435761u),
                    static_cast<int32_t>(~(static_cast<uint32_t>(i) * 2654435761u))};
        REQUIRE(!q->push(input));
        Frame output{};
        REQUIRE(q->pull(output));
        if (i < 96)
            REQUIRE(output.left == 0 && output.right == 0);
        else {
            uint32_t old = static_cast<uint32_t>(i - 96) * 2654435761u;
            REQUIRE(output.left == static_cast<int32_t>(old));
            REQUIRE(output.right == static_cast<int32_t>(~old));
        }
    }
    q->reset(0);
    for (uint32_t i = 0; i < DelayLine::capacity + 37; ++i)
        REQUIRE(q->push({static_cast<int32_t>(i), 0}) == (i >= DelayLine::capacity));
    for (uint32_t i = 37; i < DelayLine::capacity + 37; ++i) {
        Frame f{};
        REQUIRE(q->pull(f));
        REQUIRE(f.left == static_cast<int32_t>(i));
    }
    Frame missing{123, 456};
    REQUIRE(!q->pull(missing));
    REQUIRE(missing.left == 0 && missing.right == 0);
    q->push({123, 456});
    q->reset(48);
    for (int i = 0; i < 48; ++i) {
        Frame f{};
        REQUIRE(q->pull(f));
        REQUIRE(f.left == 0 && f.right == 0);
    }
    REQUIRE(!q->pull(missing));
    std::unique_ptr<DelayLine> cables[8];
    for (int i = 0; i < 8; ++i) {
        cables[i] = std::make_unique<DelayLine>();
        cables[i]->reset(48 + i);
    }
    for (int32_t t = 0; t < 40000; ++t)
        for (int k = 0; k < 8; ++k) {
            int i = (t + k) % 8;
            REQUIRE(!cables[i]->push({t + 1, i + 100}));
            Frame f{};
            REQUIRE(cables[i]->pull(f));
            if (t < 48 + i)
                REQUIRE(f.left == 0 && f.right == 0);
            else
                REQUIRE(f.left == t + 1 - (48 + i) && f.right == i + 100);
        }
    // Packed PCM sign extension and byte-perfect roundtrips, including extrema.
    for (uint32_t bits : {16u, 24u, 32u}) {
        const uint32_t width = bits / 8;
        uint8_t bytes[8]{};
        for (uint32_t i = 0; i < 100000; ++i) {
            Frame source{static_cast<int32_t>(i * 2654435761u), static_cast<int32_t>(~(i * 2246822519u))};
            encode(bytes, bits, source);
            uint8_t original[8]{};
            for (uint32_t b = 0; b < width * 2; ++b)
                original[b] = bytes[b];
            auto decoded = decode(bytes, bits);
            encode(bytes, bits, decoded);
            for (uint32_t b = 0; b < width * 2; ++b)
                REQUIRE(bytes[b] == original[b]);
            uint32_t mask = bits == 32 ? 0xffffffffu : ((1u << bits) - 1);
            REQUIRE((static_cast<uint32_t>(decoded.left) & mask) ==
                    (static_cast<uint32_t>(source.left) & mask));
            if (bits < 32)
                REQUIRE((decoded.left < 0) == ((original[width - 1] & 0x80) != 0));
        }
        Frame edges[] = {{0, 0}, {-1, -1}, {INT32_MIN, INT32_MAX}};
        for (auto edge : edges) {
            encode(bytes, bits, edge);
            auto decoded = decode(bytes, bits);
            encode(bytes, bits, decoded);
        }
    }
    FrameClock clock;
    constexpr uint64_t frequency = 10000019;
    clock.reset(0, frequency);
    uint64_t now = 0, total = 0;
    for (uint64_t i = 1; i < 2000000; ++i) {
        now += 731 + (i % 97);
        total += clock.advance(now);
    }
    REQUIRE(total == (now / frequency) * 48000 + (now % frequency) * 48000 / frequency);
    clock.reset(0, frequency);
    REQUIRE(clock.advance(frequency * 86400) == 48000ull * 86400);
    clock.reset(100, frequency);
    REQUIRE(clock.advance(99) == 0);
    clock.reset(0, 0);
    REQUIRE(clock.advance(123456) == 0);
    std::puts("PASS: PCM16/24/32 packing, PCM32 exact delay, wraps, overflow, underrun, reset, 8-cable "
              "isolation, QPC drift and 24-hour accounting.");
}
