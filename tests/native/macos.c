#include <CoreAudio/AudioServerPlugIn.h>
#include <assert.h>
#include <dispatch/dispatch.h>
#include <stdio.h>
#include <string.h>

static AudioServerPlugInDriverRef driver;
static dispatch_semaphore_t changed;
static const UInt32 plugin = kAudioObjectPlugInObject;

static OSStatus notify(AudioServerPlugInHostRef host, AudioObjectID id, UInt32 n,
                       const AudioObjectPropertyAddress *keys) {
    assert(host && n > 0);
    if (id != plugin) return noErr;
    assert(n == 2 && keys[0].mSelector == kAudioPlugInPropertyDeviceList);
    dispatch_semaphore_signal(changed);
    return noErr;
}

static void waitForChange(void) {
    assert(dispatch_semaphore_wait(changed, dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC)) == 0);
}

static void get(UInt32 id, UInt32 selector, UInt32 scope, UInt32 bytes, void *result) {
    AudioObjectPropertyAddress key = {selector, scope, kAudioObjectPropertyElementMain};
    UInt32 size;
    assert((*driver)->HasProperty(driver, id, 0, &key));
    assert((*driver)->GetPropertyDataSize(driver, id, 0, &key, 0, NULL, &size) == noErr);
    assert(size == bytes);
    assert((*driver)->GetPropertyData(driver, id, 0, &key, 0, NULL, bytes, &size, result) == noErr);
    assert(size == bytes);
}

static UInt32 number(UInt32 id, UInt32 selector) {
    UInt32 value;
    get(id, selector, kAudioObjectPropertyScopeGlobal, sizeof(value), &value);
    return value;
}

static void set(UInt32 id, UInt32 selector, UInt32 bytes, const void *value) {
    AudioObjectPropertyAddress key = {selector, kAudioObjectPropertyScopeGlobal, 0};
    Boolean allowed = false;
    assert((*driver)->IsPropertySettable(driver, id, 0, &key, &allowed) == noErr && allowed);
    assert((*driver)->SetPropertyData(driver, id, 0, &key, 0, NULL, bytes, value) == noErr);
}

static UInt32 lookup(CFStringRef uid) {
    AudioObjectPropertyAddress key = {kAudioPlugInPropertyTranslateUIDToDevice,
                                      kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    UInt32 size, id;
    assert((*driver)->GetPropertyData(driver, plugin, 0, &key, sizeof(uid), &uid,
                                      sizeof(id), &size, &id) == noErr);
    assert(size == sizeof(id));
    return id;
}

static void transfer(UInt32 id, bool input, UInt32 time, UInt32 n, float *buffer) {
    const UInt32 stream = number(id, kAudioDevicePropertyStreams);
    const UInt32 op = input ? kAudioServerPlugInIOOperationReadInput : kAudioServerPlugInIOOperationWriteMix;
    Boolean willDo, inPlace;
    assert((*driver)->WillDoIOOperation(driver, id, 1, op, &willDo, &inPlace) == noErr);
    assert(willDo && inPlace);
    AudioServerPlugInIOCycleInfo cycle = {0};
    cycle.mOutputTime.mSampleTime = time;
    cycle.mInputTime.mSampleTime = time + number(id, kAudioDevicePropertyLatency);
    assert((*driver)->DoIOOperation(driver, id, stream, 1, op, n, &cycle, buffer, NULL) == noErr);
}

static void validate(UInt32 id, bool input, bool hidden) {
    assert(id != kAudioObjectUnknown);
    assert(number(id, kAudioDevicePropertyIsHidden) == hidden);
    UInt32 stream = number(id, kAudioDevicePropertyStreams);
    assert(number(stream, kAudioStreamPropertyDirection) == input);
    assert(number(stream, kAudioObjectPropertyOwner) == id);
    get(id, kAudioDevicePropertyStreams, input ? kAudioObjectPropertyScopeOutput : kAudioObjectPropertyScopeInput,
        0, NULL);
    AudioStreamBasicDescription format;
    get(stream, kAudioStreamPropertyVirtualFormat, kAudioObjectPropertyScopeGlobal, sizeof(format), &format);
    assert(format.mSampleRate == 48000. && format.mChannelsPerFrame == 2 && format.mBytesPerFrame == 8);
    assert(format.mFormatFlags == kAudioFormatFlagsNativeFloatPacked);
    Float64 sample;
    UInt64 time, seed;
    assert((*driver)->GetZeroTimeStamp(driver, id, 1, &sample, &time, &seed) == noErr);
    assert(time > 0 && seed != 0 && (UInt64)sample % number(id, kAudioDevicePropertyZeroTimeStampPeriod) == 0);
}

int main(int argc, const char **argv) {
    assert(argc == 2);
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)argv[1], strlen(argv[1]), true);
    CFPlugInRef bundle = CFPlugInCreate(NULL, url);
    CFArrayRef factories = CFPlugInFindFactoriesForPlugInTypeInPlugIn(kAudioServerPlugInTypeUUID, bundle);
    assert(factories && CFArrayGetCount(factories) == 1);
    AudioServerPlugInDriverRef factory = CFPlugInInstanceCreate(NULL, CFArrayGetValueAtIndex(factories, 0),
                                                               kAudioServerPlugInTypeUUID);
    assert(factory && (*factory)->QueryInterface(factory, CFUUIDGetUUIDBytes(kAudioServerPlugInDriverInterfaceUUID),
                                                 (void **)&driver) == S_OK);
    changed = dispatch_semaphore_create(0);
    AudioServerPlugInHostInterface host = {.PropertiesChanged = notify};
    assert((*driver)->Initialize(driver, &host) == noErr);
    UInt32 devices[14], inputs[7], outputs[7];
    get(plugin, kAudioPlugInPropertyDeviceList, kAudioObjectPropertyScopeGlobal, 13 * sizeof(UInt32), devices);
    assert(!lookup(CFSTR("dev.shizoukia.zankyo.Stream")));
    assert(!lookup(CFSTR("dev.shizoukia.zankyo.Master")));
    const char *labels[] = {"Game", "Chat", "Media", "Aux", "Global", "Microphone", "Stream"};
    float samples[7][512];
    UInt32 time = 16384 - 12;
    for (unsigned i = 0; i < 7; i++) {
        CFStringRef uid = CFStringCreateWithFormat(NULL, NULL, CFSTR("dev.shizoukia.zankyo.%s"), labels[i]);
        CFStringRef bridge = CFStringCreateWithFormat(NULL, NULL, CFSTR("%@.bridge"), uid);
        UInt32 peer = lookup(bridge);
        validate(peer, i < 5, i >= 5);
        assert((*driver)->StartIO(driver, peer, 1) == noErr);
        if (i == 6) waitForChange();
        UInt32 user = lookup(uid);
        validate(user, i >= 5, false);
        CFStringRef name, expected = CFStringCreateWithFormat(NULL, NULL, CFSTR("Zankyo - %s"), labels[i]);
        get(user, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, sizeof(name), &name);
        assert(CFEqual(name, expected));
        if (i < 5) {
            CFStringRef recording;
            get(peer, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, sizeof(recording), &recording);
            assert(CFEqual(name, recording));
            CFRelease(recording);
        }
        assert((*driver)->StartIO(driver, user, 1) == noErr);
        inputs[i] = i < 5 ? peer : user;
        outputs[i] = i < 5 ? user : peer;
        for (unsigned j = 0; j < 512; j++) samples[i][j] = (512 * i + j + 1) / 4096.f;
        transfer(outputs[i], false, time, 256, samples[i]);
        CFRelease(uid);
        CFRelease(bridge);
        CFRelease(expected);
        CFRelease(name);
    }
    get(plugin, kAudioPlugInPropertyDeviceList, kAudioObjectPropertyScopeGlobal, sizeof(devices), devices);
    float result[512], silence[512] = {0};
    for (unsigned i = 0; i < 7; i++) {
        transfer(inputs[i], true, time, 64, result);
        transfer(inputs[i], true, time + 64, 192, result + 128);
        assert(!memcmp(result, samples[i], sizeof(result)));
        assert((*driver)->StartIO(driver, inputs[i], 2) == noErr);
        assert((*driver)->StopIO(driver, inputs[i], 1) == noErr);
        transfer(inputs[i], true, time, 256, result);
        assert(!memcmp(result, samples[i], sizeof(result)));
        transfer(inputs[i], true, time + 16384, 256, result);
        assert(!memcmp(result, silence, sizeof(result)));
        assert((*driver)->StopIO(driver, inputs[i], 2) == noErr);
        assert((*driver)->StartIO(driver, inputs[i], 1) == noErr);
        transfer(inputs[i], true, time, 256, result);
        assert(!memcmp(result, silence, sizeof(result)));
        assert((*driver)->StopIO(driver, inputs[i], 1) == noErr);
        assert((*driver)->StopIO(driver, outputs[i], 1) == noErr);
    }
    waitForChange();
    assert(!lookup(CFSTR("dev.shizoukia.zankyo.Stream")));
    get(plugin, kAudioPlugInPropertyDeviceList, kAudioObjectPropertyScopeGlobal, 13 * sizeof(UInt32), devices);
    UInt32 global = lookup(CFSTR("dev.shizoukia.zankyo.Global"));
    UInt32 controls[2];
    get(global, kAudioObjectPropertyControlList, kAudioObjectPropertyScopeGlobal, sizeof(controls), controls);
    assert(number(controls[0], kAudioObjectPropertyClass) == kAudioVolumeControlClassID);
    assert(number(controls[1], kAudioObjectPropertyClass) == kAudioMuteControlClassID);
    for (int i = 0; i < 2; ++i) {
        assert(number(controls[i], kAudioObjectPropertyOwner) == global);
        assert(number(controls[i], kAudioControlPropertyScope) == kAudioObjectPropertyScopeOutput);
        assert(number(controls[i], kAudioControlPropertyElement) == kAudioObjectPropertyElementMain);
    }
    Float32 value = 0.5f;
    set(controls[0], kAudioLevelControlPropertyScalarValue, sizeof(value), &value);
    get(controls[0], kAudioLevelControlPropertyDecibelValue, kAudioObjectPropertyScopeGlobal, sizeof(value), &value);
    assert(value < -6.f && value > -6.1f);
    value = 0.f;
    set(controls[0], kAudioLevelControlPropertyDecibelValue, sizeof(value), &value);
    get(controls[0], kAudioLevelControlPropertyScalarValue, kAudioObjectPropertyScopeGlobal, sizeof(value), &value);
    assert(value == 1.f);
    for (UInt32 flag = 0; flag <= 1; ++flag) {
        set(controls[1], kAudioBooleanControlPropertyValue, sizeof(flag), &flag);
        assert(number(controls[1], kAudioBooleanControlPropertyValue) == flag);
    }
    CFStringRef custom = CFSTR("dev.shizoukia.zankyo.Custom02");
    assert(!lookup(custom));
    CFStringRef names = CFSTR("\nZankyo - Music 2\n\n\n\n\n\n\n\n\n\n\n\n\n\n");
    set(global, 'zkch', sizeof(names), &names);
    waitForChange();
    UInt32 out = lookup(custom), in = lookup(CFSTR("dev.shizoukia.zankyo.Custom02.bridge"));
    validate(out, false, false);
    validate(in, true, false);
    CFStringRef label;
    get(in, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, sizeof(label), &label);
    assert(CFEqual(label, CFSTR("Zankyo - Music 2")));
    CFRelease(label);
    assert((*driver)->StartIO(driver, in, 1) == noErr);
    assert((*driver)->StartIO(driver, out, 1) == noErr);
    transfer(out, false, time, 256, samples[0]);
    transfer(in, true, time, 256, result);
    assert(!memcmp(result, samples[0], sizeof(result)));
    names = CFSTR("\nZankyo - 游戏 2\n\n\n\n\n\n\n\n\n\n\n\n\n\n");
    set(global, 'zkch', sizeof(names), &names);
    assert(lookup(custom) == out);
    get(out, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, sizeof(label), &label);
    assert(CFEqual(label, CFSTR("Zankyo - 游戏 2")));
    CFRelease(label);
    names = CFSTR("\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n");
    set(global, 'zkch', sizeof(names), &names);
    waitForChange();
    assert(!lookup(custom) && !lookup(CFSTR("dev.shizoukia.zankyo.Custom02.bridge")));
    assert((*driver)->StopIO(driver, in, 1) == noErr);
    assert((*driver)->StopIO(driver, out, 1) == noErr);
    (*driver)->Release(driver);
    (*factory)->Release(factory);
    CFRelease(factories);
    CFRelease(bundle);
    CFRelease(url);
    dispatch_release(changed);
    puts("Zankyo.driver: volume, mute, custom pairs, dynamic Stream, isolation, wrap and restart passed");
}
