#include "audio.hpp"
static VOID TimerCallback(PEX_TIMER timer, PVOID context) {
    UNREFERENCED_PARAMETER(timer);
    static_cast<Adapter *>(context)->tick();
}
Adapter::Adapter() {
    KeInitializeSpinLock(&lock);
    queue_.reset(delay_frames);
}
Adapter::~Adapter() {
    stop();
}
NTSTATUS Adapter::start() {
    timer_ = ExAllocateTimer(TimerCallback, this, EX_TIMER_HIGH_RESOLUTION);
    return timer_ ? STATUS_SUCCESS : STATUS_INSUFFICIENT_RESOURCES;
}
void Adapter::stop() {
    KIRQL irql;
    KeAcquireSpinLock(&lock, &irql);
    if (stopped_) {
        KeReleaseSpinLock(&lock, irql);
        return;
    }
    stopped_ = true;
    for (auto s : streams)
        if (s)
            s->state = KSSTATE_STOP;
    auto timer = timer_;
    timer_ = nullptr;
    KeReleaseSpinLock(&lock, irql);
    // PASSIVE_LEVEL; drains the callback before the adapter or its buffers can be freed.
    if (timer)
        ExDeleteTimer(timer, TRUE, TRUE, nullptr);
}
NTSTATUS Adapter::state(Stream *s, KSSTATE next) {
    if (next < KSSTATE_STOP || next > KSSTATE_RUN)
        return STATUS_INVALID_PARAMETER;
    KIRQL irql;
    KeAcquireSpinLock(&lock, &irql);
    if (stopped_) {
        s->state = KSSTATE_STOP;
        KeReleaseSpinLock(&lock, irql);
        return next == KSSTATE_STOP ? STATUS_SUCCESS : STATUS_DEVICE_NOT_READY;
    }
    if (next == KSSTATE_RUN && (!s->buffer || !s->frames)) {
        KeReleaseSpinLock(&lock, irql);
        return STATUS_INVALID_DEVICE_STATE;
    }
    bool was_running = false;
    for (auto current : streams)
        if (current && current->state == KSSTATE_RUN)
            was_running = true;
    bool change = (s->state == KSSTATE_RUN) != (next == KSSTATE_RUN);
    s->state = next;
    if (next == KSSTATE_STOP)
        s->position = 0;
    // Flush queued audio at a RUN boundary; never replay a previous session.
    if (change)
        queue_.reset(delay_frames);
    bool running = false;
    for (auto current : streams)
        if (current && current->state == KSSTATE_RUN)
            running = true;
    if (running && !was_running) {
        LARGE_INTEGER frequency;
        auto now = KeQueryPerformanceCounter(&frequency);
        clock_.reset(now.QuadPart, frequency.QuadPart);
        ExSetTimer(timer_, -10000, 10000, nullptr);
    } else if (!running && was_running)
        ExCancelTimer(timer_, nullptr);
    KeReleaseSpinLock(&lock, irql);
    return STATUS_SUCCESS;
}
void Adapter::tick() {
    KIRQL irql;
    KeAcquireSpinLock(&lock, &irql);
    if (stopped_) {
        KeReleaseSpinLock(&lock, irql);
        return;
    }
    auto render = streams[0], capture = streams[1];
    bool r = render && render->state == KSSTATE_RUN && render->buffer;
    bool c = capture && capture->state == KSSTATE_RUN && capture->buffer;
    if (!r && !c) {
        KeReleaseSpinLock(&lock, irql);
        return;
    }

    uint64_t elapsed = clock_.advance(KeQueryPerformanceCounter(nullptr).QuadPart);
    uint64_t rp = r ? render->position : 0, cp = c ? capture->position : 0;
    // Bound DPC work and avoid rereading DMA buffers after an entire wrap.
    ULONG limit = 480;
    if (r && render->frames < limit)
        limit = render->frames;
    if (c && capture->frames < limit)
        limit = capture->frames;
    if (elapsed > limit) {
        queue_.reset(delay_frames);
        if (r) {
            render->position += elapsed;
        }
        if (c) {
            RtlZeroMemory(capture->buffer, capture->frames * capture->frame_bytes);
            capture->position += elapsed;
        }
    } else {
        for (uint64_t i = 0; i < elapsed; ++i) {
            if (r) {
                auto frame = cableloom::decode(
                    render->buffer + (render->position % render->frames) * render->frame_bytes, render->bits);
                if (c)
                    queue_.push(frame);
                ++render->position;
            }
            if (c) {
                cableloom::Frame frame{};
                queue_.pull(frame);
                cableloom::encode(capture->buffer +
                                      (capture->position % capture->frames) * capture->frame_bytes,
                                  capture->bits, frame);
                ++capture->position;
            }
        }
    }
    if (r)
        render->notify(rp);
    if (c)
        capture->notify(cp);
    KeReleaseSpinLock(&lock, irql);
}
