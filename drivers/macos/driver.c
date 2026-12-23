#include <CoreAudio/AudioServerPlugIn.h>
#include <dispatch/dispatch.h>
#include <mach/mach_time.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <string.h>

typedef AudioServerPlugInDriverRef Driver;
typedef AudioObjectPropertyAddress Address;
typedef AudioServerPlugInIOCycleInfo Cycle;

typedef struct {
    CFStringRef name;
    CFStringRef uid;
    bool input;
    bool hidden;
} Endpoint;

#define PLAYBACK(label) \
    { CFSTR("Zankyo - " label), CFSTR("dev.shizoukia.zankyo." label), false, false }, \
    { CFSTR("Zankyo - " label), CFSTR("dev.shizoukia.zankyo." label ".bridge"), true, false }
#define SEND(label) \
    { CFSTR("Zankyo - " label), CFSTR("dev.shizoukia.zankyo." label), true, false }, \
    { CFSTR("Zankyo - " label " Bridge"), CFSTR("dev.shizoukia.zankyo." label ".bridge"), false, true }

static const Endpoint endpoints[] = {
    PLAYBACK("Game"), PLAYBACK("Chat"), PLAYBACK("Media"), PLAYBACK("Aux"),
    PLAYBACK("Global"), SEND("Microphone"), SEND("Stream"),
    PLAYBACK("Custom01"), PLAYBACK("Custom02"), PLAYBACK("Custom03"), PLAYBACK("Custom04"),
    PLAYBACK("Custom05"), PLAYBACK("Custom06"), PLAYBACK("Custom07"), PLAYBACK("Custom08"),
    PLAYBACK("Custom09"), PLAYBACK("Custom10"), PLAYBACK("Custom11"), PLAYBACK("Custom12"),
    PLAYBACK("Custom13"), PLAYBACK("Custom14"), PLAYBACK("Custom15"), PLAYBACK("Custom16")
};
enum {
    count = sizeof(endpoints) / sizeof(endpoints[0]),
    streamReceiver = 12, streamWriter = 13, customBase = 14, customCount = (count - customBase) / 2,
    deviceBase = kAudioObjectPlugInObject + 1,
    streamBase = deviceBase + count,
    globalDevice = deviceBase + 8, volumeControl = streamBase + count, muteControl,
    channelNames = 'zkch',
    frames = 16384, rate = 48000, latency = 128
};
static const AudioStreamRangedDescription stereo = {
    .mFormat = {
        .mSampleRate = rate, .mFormatID = kAudioFormatLinearPCM,
        .mFormatFlags = kAudioFormatFlagsNativeFloatPacked,
        .mBytesPerPacket = 8, .mFramesPerPacket = 1, .mBytesPerFrame = 8,
        .mChannelsPerFrame = 2, .mBitsPerChannel = 32
    },
    .mSampleRateRange = {rate, rate}
};

typedef struct {
    _Atomic UInt64 tag;
    _Atomic UInt64 stereoBits;
} Frame;
_Static_assert(ATOMIC_LLONG_LOCK_FREE == 2, "Audio I/O requires lock-free 64-bit atomics");
static Frame rings[count / 2][frames];
static _Atomic UInt32 clients[count];
static atomic_bool inactive[count];
static _Atomic UInt32 generation[count / 2];
static UInt64 anchor;
static double ticksPerFrame;
static AudioServerPlugInHostRef host;
static AudioServerPlugInDriverInterface methods;
static AudioServerPlugInDriverInterface *driver = &methods;
static _Atomic ULONG refs;
static _Atomic Float32 volume = 1.f;
static atomic_bool muted;
static _Atomic UInt32 customMask;
static pthread_mutex_t namesLock = PTHREAD_MUTEX_INITIALIZER;
static CFStringRef customNames;
static CFArrayRef labels;

static bool published(UInt32 i) {
    if (i >= customBase) return (customMask & (1u << ((i - customBase) / 2))) != 0;
    return i != streamReceiver || clients[streamWriter] > 0;
}

static void notifyList(void *context) {
    const Address addresses[] = {
        {kAudioPlugInPropertyDeviceList, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
        {kAudioObjectPropertyOwnedObjects, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain}
    };
    host->PropertiesChanged(host, kAudioObjectPlugInObject, 2, addresses);
}

static OSStatus configureChannels(CFStringRef text, bool persist) {
    if (!text || CFGetTypeID(text) != CFStringGetTypeID() || CFStringGetLength(text) > 2048)
        return kAudioHardwareIllegalOperationError;
    CFArrayRef names = CFStringCreateArrayBySeparatingStrings(NULL, text, CFSTR("\n"));
    if (!names || CFArrayGetCount(names) != customCount) {
        if (names) CFRelease(names);
        return kAudioHardwareIllegalOperationError;
    }
    UInt32 mask = 0;
    for (UInt32 i = 0; i < customCount; ++i) {
        CFStringRef name = CFArrayGetValueAtIndex(names, i);
        if (!CFStringGetLength(name)) continue;
        if (!CFStringHasPrefix(name, CFSTR("Zankyo - ")) || CFStringGetLength(name) > 112) {
            CFRelease(names);
            return kAudioHardwareIllegalOperationError;
        }
        mask |= 1u << i;
    }
    pthread_mutex_lock(&namesLock);
    UInt32 old = customMask;
    if (labels) CFRelease(labels);
    if (customNames) CFRelease(customNames);
    labels = names;
    customNames = CFStringCreateCopy(NULL, text);
    customMask = mask;
    pthread_mutex_unlock(&namesLock);
    if (!persist) return noErr;
    if (host->WriteToStorage) host->WriteToStorage(host, CFSTR("channels"), text);
    const Address name = {kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, 0};
    for (UInt32 i = 0; i < customCount; ++i) {
        UInt32 slot = 1u << i;
        if ((old ^ mask) & slot) ++generation[customBase / 2 + i];
        if (old & mask & slot) {
            host->PropertiesChanged(host, deviceBase + customBase + 2*i, 1, &name);
            host->PropertiesChanged(host, deviceBase + customBase + 2*i + 1, 1, &name);
        }
    }
    if (old != mask) dispatch_async_f(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), NULL, notifyList);
    return noErr;
}

static ULONG retain(void *self) {
    return ++refs;
}

static ULONG release(void *self) {
    return --refs;
}

static HRESULT query(void *self, REFIID iid, LPVOID *out) {
    if (!out) return E_POINTER;
    *out = NULL;
    CFUUIDRef type = CFUUIDCreateFromUUIDBytes(NULL, iid);
    bool supported = CFEqual(type, IUnknownUUID) || CFEqual(type, kAudioServerPlugInDriverInterfaceUUID);
    CFRelease(type);
    if (!supported) return E_NOINTERFACE;
    retain(self);
    *out = &driver;
    return S_OK;
}

void *ZankyoFactory(CFAllocatorRef allocator, CFUUIDRef type) {
    if (!CFEqual(type, kAudioServerPlugInTypeUUID)) return NULL;
    retain(&driver);
    return &driver;
}

static OSStatus initialize(Driver self, AudioServerPlugInHostRef server) {
    mach_timebase_info_data_t info;
    mach_timebase_info(&info);
    ticksPerFrame = 1e9 * info.denom / info.numer / rate;
    anchor = mach_absolute_time();
    host = server;
    CFPropertyListRef stored = NULL;
    if (host->CopyFromStorage && host->CopyFromStorage(host, CFSTR("channels"), &stored) == noErr && stored) {
        configureChannels((CFStringRef)stored, false);
        CFRelease(stored);
    }
    return noErr;
}

static OSStatus create(Driver self, CFDictionaryRef description, const AudioServerPlugInClientInfo *client,
                       AudioObjectID *device) {
    return kAudioHardwareUnsupportedOperationError;
}

static OSStatus destroy(Driver self, AudioObjectID device) {
    return kAudioHardwareUnsupportedOperationError;
}

static OSStatus change(Driver self, AudioObjectID device, UInt64 action, void *info) {
    return kAudioHardwareUnsupportedOperationError;
}

static OSStatus clientChange(Driver self, AudioObjectID device, const AudioServerPlugInClientInfo *client) {
    return device - deviceBase < count ? noErr : kAudioHardwareBadDeviceError;
}

static OSStatus copyValue(const void *value, UInt32 size, UInt32 capacity, UInt32 *written, void *data) {
    if (data && size > capacity) return kAudioHardwareBadPropertySizeError;
    if (data && size) memcpy(data, value, size);
    *written = size;
    return noErr;
}

static OSStatus property(AudioObjectID id, const Address *address, UInt32 qualifierSize,
                         const void *qualifier, UInt32 capacity, UInt32 *written, void *data) {
    if (id < kAudioObjectPlugInObject || id > muteControl) return kAudioHardwareBadObjectError;
    if (!address || !written) return kAudioHardwareIllegalOperationError;
    if (address->mElement != kAudioObjectPropertyElementMain) return kAudioHardwareUnknownPropertyError;
    const bool plugin = id == kAudioObjectPlugInObject;
    const bool control = id == volumeControl || id == muteControl;
    const bool stream = id >= streamBase && !control;
    const UInt32 i = plugin || control ? 0 : id - (stream ? streamBase : deviceBase);
    const Endpoint *endpoint = &endpoints[i];
    const UInt32 direction = endpoint->input ? kAudioObjectPropertyScopeInput : kAudioObjectPropertyScopeOutput;
    const bool matches = address->mScope == kAudioObjectPropertyScopeGlobal || address->mScope == direction;
    const UInt32 selector = address->mSelector;

#define VALUE(x) return copyValue(&(x), sizeof(x), capacity, written, data)
#define NUMBER(x) VALUE((UInt32){(x)})
#define STRING(x) VALUE((CFStringRef){(x)})
#define EMPTY() return copyValue(NULL, 0, capacity, written, data)

    if (control) {
        const bool level = id == volumeControl;
        switch (selector) {
            case kAudioObjectPropertyClass: NUMBER(level ? kAudioVolumeControlClassID : kAudioMuteControlClassID);
            case kAudioObjectPropertyBaseClass: NUMBER(level ? kAudioLevelControlClassID : kAudioBooleanControlClassID);
            case kAudioObjectPropertyOwner: NUMBER(globalDevice);
            case kAudioObjectPropertyOwnedObjects: EMPTY();
            case kAudioObjectPropertyName: STRING(level ? CFSTR("Volume") : CFSTR("Mute"));
            case kAudioControlPropertyScope: NUMBER(kAudioObjectPropertyScopeOutput);
            case kAudioControlPropertyElement: NUMBER(kAudioObjectPropertyElementMain);
            case kAudioBooleanControlPropertyValue: if (!level) NUMBER(muted); break;
            case kAudioLevelControlPropertyScalarValue: if (level) VALUE((Float32){volume}); break;
            case kAudioLevelControlPropertyDecibelValue:
                if (level) VALUE((Float32){20.f * log10f(fmaxf(volume, 0.0001f))});
                break;
            case kAudioLevelControlPropertyDecibelRange:
                if (level) VALUE(((AudioValueRange){-80., 0.}));
                break;
            case kAudioLevelControlPropertyConvertScalarToDecibels:
            case kAudioLevelControlPropertyConvertDecibelsToScalar: {
                if (!level) break;
                Float32 v = 0;
                if (data && capacity >= sizeof(v)) memcpy(&v, data, sizeof(v));
                v = selector == kAudioLevelControlPropertyConvertScalarToDecibels
                    ? 20.f * log10f(fmaxf(0.0001f, fminf(v, 1.f)))
                    : v <= -80.f ? 0.f : powf(10.f, fminf(v, 0.f) / 20.f);
                VALUE(v);
            }
        }
        return kAudioHardwareUnknownPropertyError;
    }
    if (id == globalDevice && selector == kAudioObjectPropertyCustomPropertyInfoList) {
        const AudioServerPlugInCustomPropertyInfo info = {channelNames, kAudioServerPlugInCustomPropertyDataTypeCFString, 0};
        VALUE(info);
    }
    if ((id == globalDevice && selector == channelNames) || (i >= customBase && selector == kAudioObjectPropertyName)) {
        if (!data) STRING(NULL);
        pthread_mutex_lock(&namesLock);
        CFStringRef value = selector == channelNames ? customNames :
            (labels ? CFArrayGetValueAtIndex(labels, (i - customBase)/2) : NULL);
        if (!value) value = selector == channelNames ? CFSTR("") : endpoint->name;
        if (capacity >= sizeof(value)) CFRetain(value);
        pthread_mutex_unlock(&namesLock);
        STRING(value);
    }
    if (id == globalDevice && (selector == kAudioObjectPropertyOwnedObjects || selector == kAudioObjectPropertyControlList)) {
        if (!matches) EMPTY();
        if (qualifierSize && (!qualifier || qualifierSize % sizeof(AudioClassID))) return kAudioHardwareBadPropertySizeError;
        AudioObjectID ids[3];
        UInt32 n = 0;
        for (UInt32 j = 0; j < 3; ++j) {
            if (!j && selector == kAudioObjectPropertyControlList) continue;
            bool include = !qualifierSize;
            for (UInt32 k = 0; k < qualifierSize; k += sizeof(AudioClassID)) {
                AudioClassID type;
                memcpy(&type, (const UInt8 *)qualifier + k, sizeof(type));
                if (type == kAudioObjectClassID || (j == 0 && type == kAudioStreamClassID)
                    || (j && type == kAudioControlClassID)
                    || (j == 1 && (type == kAudioLevelControlClassID || type == kAudioVolumeControlClassID))
                    || (j == 2 && (type == kAudioBooleanControlClassID || type == kAudioMuteControlClassID))) include = true;
            }
            if (include) ids[n++] = j == 0 ? streamBase + i : j == 1 ? volumeControl : muteControl;
        }
        return copyValue(ids, n * sizeof(AudioObjectID), capacity, written, data);
    }
    switch (selector) {
        case kAudioObjectPropertyClass:
            NUMBER(plugin ? kAudioPlugInClassID : stream ? kAudioStreamClassID : kAudioDeviceClassID);
        case kAudioObjectPropertyBaseClass: NUMBER(kAudioObjectClassID);
        case kAudioObjectPropertyOwner:
            NUMBER(plugin ? kAudioObjectUnknown : stream ? deviceBase + i : kAudioObjectPlugInObject);
        case kAudioObjectPropertyManufacturer: STRING(CFSTR("Zankyo"));
        case kAudioObjectPropertyName: STRING(plugin ? CFSTR("Zankyo") : endpoint->name);
        case kAudioObjectPropertyOwnedObjects:
            if (stream) EMPTY();
            if (qualifierSize) {
                if (!qualifier || qualifierSize % sizeof(AudioClassID)) return kAudioHardwareBadPropertySizeError;
                const AudioClassID child = plugin ? kAudioDeviceClassID : kAudioStreamClassID;
                bool wanted = false;
                for (UInt32 j = 0; j < qualifierSize; j += sizeof(AudioClassID)) {
                    AudioClassID type;
                    memcpy(&type, (const UInt8 *)qualifier + j, sizeof(type));
                    if (type == kAudioObjectClassID || type == child) wanted = true;
                }
                if (!wanted) EMPTY();
            }
            if (!plugin) {
                if (!matches) EMPTY();
                NUMBER(streamBase + i);
            }
            break;
    }
    if (plugin) {
        switch (selector) {
            case kAudioPlugInPropertyBundleID: STRING(CFSTR("dev.shizoukia.zankyo.driver"));
            case kAudioPlugInPropertyResourceBundle: STRING(CFSTR(""));
            case kAudioObjectPropertyOwnedObjects:
            case kAudioPlugInPropertyDeviceList: {
                AudioObjectID devices[count];
                UInt32 n = 0;
                for (UInt32 j = 0; j < count; ++j) {
                    if (published(j)) devices[n++] = deviceBase + j;
                }
                if (data && capacity / sizeof(AudioObjectID) < n) n = capacity / sizeof(AudioObjectID);
                return copyValue(devices, n * sizeof(AudioObjectID), capacity, written, data);
            }
            case kAudioPlugInPropertyTranslateUIDToDevice: {
                if (!data) NUMBER(kAudioObjectUnknown);
                if (!qualifier || qualifierSize != sizeof(CFStringRef)) return kAudioHardwareBadPropertySizeError;
                CFStringRef uid;
                memcpy(&uid, qualifier, sizeof(uid));
                for (UInt32 j = 0; uid && j < count; ++j) {
                    if (published(j) && CFEqual(uid, endpoints[j].uid)) NUMBER(deviceBase + j);
                }
                NUMBER(kAudioObjectUnknown);
            }
            case kAudioPlugInPropertyBoxList:
            case kAudioPlugInPropertyClockDeviceList: EMPTY();
            case kAudioPlugInPropertyTranslateUIDToBox:
            case kAudioPlugInPropertyTranslateUIDToClockDevice: NUMBER(kAudioObjectUnknown);
        }
    } else if (stream) {
        switch (selector) {
            case kAudioStreamPropertyIsActive: NUMBER(!inactive[i]);
            case kAudioStreamPropertyDirection: NUMBER(endpoint->input);
            case kAudioStreamPropertyStartingChannel: NUMBER(1);
            case kAudioStreamPropertyLatency: NUMBER(0);
            case kAudioStreamPropertyTerminalType:
                NUMBER(endpoint->input ? kAudioStreamTerminalTypeMicrophone : kAudioStreamTerminalTypeSpeaker);
            case kAudioStreamPropertyPhysicalFormat:
            case kAudioStreamPropertyVirtualFormat: VALUE(stereo.mFormat);
            case kAudioStreamPropertyAvailablePhysicalFormats:
            case kAudioStreamPropertyAvailableVirtualFormats: VALUE(stereo);
        }
    } else {
        switch (selector) {
            case kAudioDevicePropertyDeviceUID: STRING(endpoint->uid);
            case kAudioDevicePropertyModelUID: STRING(CFSTR("dev.shizoukia.zankyo.stereo"));
            case kAudioDevicePropertyTransportType: NUMBER(kAudioDeviceTransportTypeVirtual);
            case kAudioDevicePropertyRelatedDevices: NUMBER(id);
            case kAudioDevicePropertyClockDomain: NUMBER(0x5A4B594F);
            case kAudioDevicePropertyClockAlgorithm: NUMBER(kAudioDeviceClockAlgorithmRaw);
            case kAudioDevicePropertyClockIsStable: NUMBER(1);
            case kAudioDevicePropertyDeviceIsAlive: NUMBER(published(i));
            case kAudioDevicePropertyDeviceIsRunning: NUMBER(clients[i] > 0);
            case kAudioDevicePropertyDeviceCanBeDefaultDevice: NUMBER(matches && !endpoint->hidden);
            case kAudioDevicePropertyDeviceCanBeDefaultSystemDevice:
                NUMBER(matches && !endpoint->input && !endpoint->hidden);
            case kAudioDevicePropertyIsHidden: NUMBER(endpoint->hidden);
            case kAudioDevicePropertyZeroTimeStampPeriod: NUMBER(frames);
            case kAudioDevicePropertyLatency: NUMBER(endpoint->input ? latency : 0);
            case kAudioDevicePropertySafetyOffset: NUMBER(0);
            case kAudioDevicePropertyStreams:
                if (!matches) EMPTY();
                NUMBER(streamBase + i);
            case kAudioObjectPropertyControlList: EMPTY();
            case kAudioDevicePropertyNominalSampleRate: VALUE(stereo.mFormat.mSampleRate);
            case kAudioDevicePropertyAvailableNominalSampleRates: VALUE(stereo.mSampleRateRange);
            case kAudioDevicePropertyPreferredChannelsForStereo: {
                if (!matches) break;
                const UInt32 channels[] = {1, 2};
                VALUE(channels);
            }
            case kAudioDevicePropertyPreferredChannelLayout: {
                if (!matches) break;
                const AudioChannelLayout layout = {.mChannelLayoutTag = kAudioChannelLayoutTag_Stereo};
                return copyValue(&layout, offsetof(AudioChannelLayout, mChannelDescriptions), capacity, written, data);
            }
        }
    }
#undef VALUE
#undef NUMBER
#undef STRING
#undef EMPTY
    return kAudioHardwareUnknownPropertyError;
}

static Boolean has(Driver self, AudioObjectID id, pid_t pid, const Address *address) {
    UInt32 size;
    return property(id, address, 0, NULL, 0, &size, NULL) == noErr;
}

static OSStatus settable(Driver self, AudioObjectID id, pid_t pid, const Address *address, Boolean *canSet) {
    if (!has(self, id, pid, address)) return kAudioHardwareUnknownPropertyError;
    *canSet = address->mSelector == kAudioStreamPropertyIsActive || address->mSelector == channelNames
        || address->mSelector == kAudioLevelControlPropertyScalarValue
        || address->mSelector == kAudioLevelControlPropertyDecibelValue
        || address->mSelector == kAudioBooleanControlPropertyValue;
    return noErr;
}

static OSStatus size(Driver self, AudioObjectID id, pid_t pid, const Address *address,
                     UInt32 qualifierSize, const void *qualifier, UInt32 *bytes) {
    return property(id, address, qualifierSize, qualifier, 0, bytes, NULL);
}

static OSStatus get(Driver self, AudioObjectID id, pid_t pid, const Address *address,
                    UInt32 qualifierSize, const void *qualifier, UInt32 capacity, UInt32 *written, void *data) {
    if (!data && capacity) return kAudioHardwareIllegalOperationError;
    return property(id, address, qualifierSize, qualifier, capacity, written, data);
}

static OSStatus set(Driver self, AudioObjectID id, pid_t pid, const Address *address,
                    UInt32 qualifierSize, const void *qualifier, UInt32 bytes, const void *data) {
    Boolean allowed = false;
    OSStatus result = settable(self, id, pid, address, &allowed);
    if (result) return result;
    if (!allowed) return kAudioHardwareIllegalOperationError;
    if (address->mSelector == channelNames) {
        CFStringRef text;
        if (!data || bytes != sizeof(text)) return kAudioHardwareBadPropertySizeError;
        memcpy(&text, data, sizeof(text));
        return configureChannels(text, true);
    }
    if (!data || bytes != sizeof(UInt32)) return kAudioHardwareBadPropertySizeError;
    if (id == volumeControl) {
        Float32 value;
        memcpy(&value, data, sizeof(value));
        if (!isfinite(value)) return kAudioHardwareIllegalOperationError;
        if (address->mSelector == kAudioLevelControlPropertyDecibelValue)
            value = value <= -80.f ? 0.f : powf(10.f, fminf(value, 0.f)/20.f);
        volume = fmaxf(0.f, fminf(1.f, value));
        const Address keys[] = {
            {kAudioLevelControlPropertyScalarValue, kAudioObjectPropertyScopeGlobal, 0},
            {kAudioLevelControlPropertyDecibelValue, kAudioObjectPropertyScopeGlobal, 0}
        };
        host->PropertiesChanged(host, id, 2, keys);
        return noErr;
    }
    if (id == muteControl) {
        UInt32 flag;
        memcpy(&flag, data, sizeof(flag));
        muted = flag != 0;
        host->PropertiesChanged(host, id, 1, address);
        return noErr;
    }
    const UInt32 i = id - streamBase;
    UInt32 active;
    memcpy(&active, data, sizeof(active));
    const bool disabled = active == 0;
    if (atomic_exchange(&inactive[i], disabled) != disabled) {
        ++generation[i / 2];
        host->PropertiesChanged(host, id, 1, address);
    }
    return noErr;
}

static OSStatus start(Driver self, AudioObjectID id, UInt32 client) {
    UInt32 i = id - deviceBase;
    if (i >= count) return kAudioHardwareBadDeviceError;
    if (!published(i)) return kAudioHardwareBadDeviceError;
    if (++clients[i] == 1 && i == streamWriter)
        dispatch_async_f(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), NULL, notifyList);
    return noErr;
}

static OSStatus stop(Driver self, AudioObjectID id, UInt32 client) {
    UInt32 i = id - deviceBase;
    if (i >= count) return kAudioHardwareBadDeviceError;
    UInt32 n = clients[i];
    do {
        if (!n) return kAudioHardwareIllegalOperationError;
    } while (!atomic_compare_exchange_weak(&clients[i], &n, n - 1));
    if (n == 1) {
        ++generation[i / 2];
        if (i == streamWriter)
            dispatch_async_f(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), NULL, notifyList);
    }
    return noErr;
}

static OSStatus timestamp(Driver self, AudioObjectID id, UInt32 client, Float64 *sample, UInt64 *time,
                          UInt64 *seed) {
    if (id - deviceBase >= count) return kAudioHardwareBadDeviceError;
    UInt64 elapsed = mach_absolute_time() - anchor;
    *sample = floor(elapsed / (ticksPerFrame * frames)) * frames;
    *time = anchor + (UInt64)(*sample * ticksPerFrame);
    *seed = 1;
    return noErr;
}

static UInt32 operation(UInt32 i) {
    return endpoints[i].input ? kAudioServerPlugInIOOperationReadInput : kAudioServerPlugInIOOperationWriteMix;
}

static OSStatus willDo(Driver self, AudioObjectID id, UInt32 client, UInt32 op, Boolean *perform, Boolean *inPlace) {
    UInt32 i = id - deviceBase;
    if (i >= count) return kAudioHardwareBadDeviceError;
    *perform = op == operation(i);
    *inPlace = true;
    return noErr;
}

static OSStatus boundary(Driver self, AudioObjectID id, UInt32 client, UInt32 op, UInt32 n, const Cycle *cycle) {
    return noErr;
}

static OSStatus transfer(Driver self, AudioObjectID id, AudioObjectID stream, UInt32 client, UInt32 op,
                         UInt32 n, const Cycle *cycle, void *buffer, void *secondary) {
    UInt32 i = id - deviceBase;
    if (i >= count || stream != streamBase + i) return kAudioHardwareBadObjectError;
    if (op != operation(i)) return kAudioHardwareUnsupportedOperationError;
    if (!cycle || !buffer) return kAudioHardwareIllegalOperationError;
    const bool reading = endpoints[i].input;
    UInt64 epoch = (UInt64)generation[i / 2] << 44;
    if (!published(i) || !clients[i] || !clients[i ^ 1] || inactive[i] || inactive[i ^ 1]) {
        if (reading) memset(buffer, 0, n * sizeof(UInt64));
        return noErr;
    }
    Float64 stamp = reading ? cycle->mInputTime.mSampleTime - latency : cycle->mOutputTime.mSampleTime;
    if (!(stamp > -0x1p63 && stamp < 0x1p63)) return kAudioHardwareIllegalOperationError;
    UInt64 first = (UInt64)(SInt64)stamp;
    Frame *ring = rings[i / 2];
    UInt8 *data = buffer;
    for (UInt32 j = 0; j < n; ++j, data += sizeof(UInt64)) {
        UInt64 sample = first + j;
        Frame *slot = &ring[sample % frames];
        // A frame is valid only for this sample time and this uninterrupted connection.
        UInt64 tag = epoch | ((sample + 1) & ((1ULL << 44) - 1));
        UInt64 bits;
        if (reading) {
            UInt64 before = slot->tag;
            bits = slot->stereoBits;
            if (!tag || before != tag || slot->tag != tag) bits = 0;
            memcpy(data, &bits, sizeof(bits));
        } else {
            memcpy(&bits, data, sizeof(bits));
            slot->tag = 0;
            slot->stereoBits = bits;
            slot->tag = tag;
        }
    }
    return noErr;
}

static AudioServerPlugInDriverInterface methods = {
    .QueryInterface = query,
    .AddRef = retain,
    .Release = release,
    .Initialize = initialize,
    .CreateDevice = create,
    .DestroyDevice = destroy,
    .AddDeviceClient = clientChange,
    .RemoveDeviceClient = clientChange,
    .PerformDeviceConfigurationChange = change,
    .AbortDeviceConfigurationChange = change,
    .HasProperty = has,
    .IsPropertySettable = settable,
    .GetPropertyDataSize = size,
    .GetPropertyData = get,
    .SetPropertyData = set,
    .StartIO = start,
    .StopIO = stop,
    .GetZeroTimeStamp = timestamp,
    .WillDoIOOperation = willDo,
    .BeginIOOperation = boundary,
    .DoIOOperation = transfer,
    .EndIOOperation = boundary
};
