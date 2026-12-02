#include "rust/cxx.h"
#include "base/source/fstreamer.h"
#include "madsynth-bass-bridge/src/lib.rs.h"
#include "pluginterfaces/vst/ivstevents.h"
#include "pluginterfaces/vst/ivstparameterchanges.h"
#include "public.sdk/source/main/pluginfactory.h"
#include "public.sdk/source/vst/vstaudioeffect.h"
#include "public.sdk/source/vst/vsteditcontroller.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <optional>

namespace {

using namespace Steinberg;
using namespace Steinberg::Vst;

const FUID processorId(0x3B372217, 0x75DD4C62, 0xB0E0143D, 0x1E172DA4);
const FUID controllerId(0xE6A4B079, 0xEE5A47D4, 0xB1B83AC8, 0x648C59BB);
constexpr ParamID cutoffId = 0;
constexpr double minHz = 20.0;
constexpr double maxHz = 20000.0;
constexpr int32 stateVersion = 1;

double toHz(double value) { return minHz * std::pow(maxHz / minHz, value); }
double toNormalized(double hz) { return std::log(hz / minHz) / std::log(maxHz / minHz); }

bool validNormalized(double value) { return value >= 0.0 && value <= 1.0; }

bool readCutoff(IBStream* state, double& value) {
    if (!state)
        return false;
    IBStreamer stream(state, kLittleEndian);
    int32 version = 0;
    return stream.readInt32(version) && version == stateVersion && stream.readDouble(value)
        && validNormalized(value);
}

class CutoffParameter final : public RangeParameter {
public:
    explicit CutoffParameter(double hz)
        : RangeParameter(STR16("Filter cutoff"), cutoffId, STR16("Hz"), minHz, maxHz, hz) {
        getInfo().defaultNormalizedValue = toNormalized(hz);
        setNormalized(getInfo().defaultNormalizedValue);
        setPrecision(0);
    }

    ParamValue toPlain(ParamValue value) const override { return toHz(value); }
    ParamValue toNormalized(ParamValue hz) const override { return ::toNormalized(hz); }
};

class BassController final : public EditController {
public:
    static FUnknown* createInstance(void*) { return static_cast<IEditController*>(new BassController); }

    tresult PLUGIN_API initialize(FUnknown* context) override {
        auto result = EditController::initialize(context);
        if (result != kResultOk)
            return result;
        try {
            parameters.addParameter(new CutoffParameter(madsynth::authored_cutoff()));
        } catch (const rust::Error&) {
            return kInternalError;
        }
        return kResultOk;
    }

    tresult PLUGIN_API setComponentState(IBStream* state) override {
        double value;
        return readCutoff(state, value) ? setParamNormalized(cutoffId, value) : kResultFalse;
    }
};

class BassProcessor final : public AudioEffect {
public:
    BassProcessor() { setControllerClass(controllerId); }

    static FUnknown* createInstance(void*) { return static_cast<IAudioProcessor*>(new BassProcessor); }

    tresult PLUGIN_API initialize(FUnknown* context) override {
        auto result = AudioEffect::initialize(context);
        if (result != kResultOk)
            return result;
        try {
            cutoff.store(toNormalized(madsynth::authored_cutoff()), std::memory_order_relaxed);
        } catch (const rust::Error&) {
            return kInternalError;
        }
        addEventInput(STR16("Notes"), 16);
        addAudioOutput(STR16("Stereo output"), SpeakerArr::kStereo);
        return kResultOk;
    }

    tresult PLUGIN_API setBusArrangements(SpeakerArrangement* inputs, int32 numInputs,
                                         SpeakerArrangement* outputs, int32 numOutputs) override {
        if (numInputs != 0 || numOutputs != 1 || outputs[0] != SpeakerArr::kStereo)
            return kResultFalse;
        return AudioEffect::setBusArrangements(inputs, numInputs, outputs, numOutputs);
    }

    tresult PLUGIN_API canProcessSampleSize(int32 size) override {
        return size == kSample32 || size == kSample64 ? kResultTrue : kResultFalse;
    }

    tresult PLUGIN_API setupProcessing(ProcessSetup& setup) override {
        if (!(setup.sampleRate >= 32000.0 && setup.sampleRate <= 384000.0))
            return kResultFalse;
        try {
            runtime.emplace(madsynth::prepare_bass(static_cast<uint32_t>(std::lround(setup.sampleRate))));
        } catch (const rust::Error&) {
            return kInternalError;
        }
        appliedCutoff = -1.0;
        return AudioEffect::setupProcessing(setup);
    }

    tresult PLUGIN_API setProcessing(TBool state) override {
        if (!state && runtime && !engine().reset())
            return kInternalError;
        return kResultOk;
    }

    tresult PLUGIN_API getState(IBStream* state) override {
        if (!state)
            return kInvalidArgument;
        IBStreamer stream(state, kLittleEndian);
        return stream.writeInt32(stateVersion)
            && stream.writeDouble(cutoff.load(std::memory_order_relaxed)) ? kResultOk : kResultFalse;
    }

    tresult PLUGIN_API setState(IBStream* state) override {
        double value;
        if (!readCutoff(state, value))
            return kResultFalse;
        cutoff.store(value, std::memory_order_relaxed);
        return kResultOk;
    }

    tresult PLUGIN_API process(ProcessData& data) override {
        auto* changes = cutoffChanges(data.inputParameterChanges);
        if (data.numSamples == 0) {
            int32 offset;
            double value;
            if (changes && changes->getPointCount() > 0
                && changes->getPoint(changes->getPointCount() - 1, offset, value) == kResultTrue
                && validNormalized(value))
                cutoff.store(value, std::memory_order_relaxed);
            return kResultOk;
        }
        if (!runtime)
            return kInternalError;
        if (data.numOutputs == 0 || data.outputs[0].numChannels == 0)
            return kResultOk;
        if (data.outputs[0].numChannels != 2)
            return kInvalidArgument;

        if (data.symbolicSampleSize == kSample32)
            return processStereo(data, changes, data.outputs[0].channelBuffers32);
        if (data.symbolicSampleSize == kSample64)
            return processStereo(data, changes, data.outputs[0].channelBuffers64);
        return kInvalidArgument;
    }

private:
    madsynth::BassRuntime& engine() { return **runtime; }

    static IParamValueQueue* cutoffChanges(IParameterChanges* changes) {
        if (changes) {
            for (int32 i = 0; i < changes->getParameterCount(); ++i) {
                auto* queue = changes->getParameterData(i);
                if (queue && queue->getParameterId() == cutoffId)
                    return queue;
            }
        }
        return nullptr;
    }

    bool applyCutoff(double value) {
        if (value != appliedCutoff) {
            if (!engine().set_cutoff(toHz(value)))
                return false;
            appliedCutoff = value;
        }
        return true;
    }

    bool routeNote(const Event& event) {
        if (event.type == Event::kNoteOnEvent) {
            const auto& note = event.noteOn;
            if (note.pitch < 0 || note.pitch > 127 || !validNormalized(note.velocity))
                return false;
            if (note.velocity == 0.0)
                return engine().note_off(static_cast<uint8_t>(note.pitch));
            const auto velocity = std::max(1L, std::lround(note.velocity * 127.0));
            return engine().note_on(static_cast<uint8_t>(note.pitch), static_cast<uint8_t>(velocity));
        }
        if (event.type == Event::kNoteOffEvent) {
            const auto pitch = event.noteOff.pitch;
            return pitch >= 0 && pitch <= 127 && engine().note_off(static_cast<uint8_t>(pitch));
        }
        return true;
    }

    template<class Sample>
    tresult processStereo(ProcessData& data, IParamValueQueue* changes, Sample** output) {
        const double initial = cutoff.load(std::memory_order_relaxed);
        double value = initial;
        double segmentStart = initial;
        int32 segmentOffset = -1;
        int32 nextPoint = 0;
        int32 targetOffset = -1;
        double targetValue = initial;
        const int32 pointCount = changes ? changes->getPointCount() : 0;
        auto advancePoint = [&] {
            return changes->getPoint(nextPoint++, targetOffset, targetValue) == kResultTrue
                && targetOffset > segmentOffset && targetOffset < data.numSamples
                && validNormalized(targetValue);
        };
        if (pointCount > 0 && !advancePoint())
            return kInvalidArgument;

        auto* events = data.inputEvents;
        int32 nextEvent = 0;
        Event event{};
        auto advanceEvent = [&] {
            return events && nextEvent < events->getEventCount()
                && events->getEvent(nextEvent++, event) == kResultOk;
        };
        bool hasEvent = advanceEvent();

        auto& bus = data.outputs[0];
        bus.silenceFlags = 3;
        for (int32 sample = 0; sample < data.numSamples; ++sample) {
            if (targetOffset > segmentOffset) {
                // VST3 treats the previous block's value as a point at sample -1.
                const double part = double(sample - segmentOffset) / (targetOffset - segmentOffset);
                value = sample == targetOffset ? targetValue
                    : segmentStart + part * (targetValue - segmentStart);
                if (sample == targetOffset) {
                    segmentStart = value;
                    segmentOffset = targetOffset;
                    if (nextPoint < pointCount && !advancePoint())
                        return kInvalidArgument;
                }
            }
            if (!applyCutoff(value))
                return kInternalError;
            while (hasEvent && event.sampleOffset <= sample) {
                if (!routeNote(event))
                    return kInvalidArgument;
                hasEvent = advanceEvent();
            }

            const auto frame = engine().render();
            output[0][sample] = static_cast<Sample>(frame.left);
            output[1][sample] = static_cast<Sample>(frame.right);
            if (output[0][sample] != Sample(0))
                bus.silenceFlags &= ~uint64(1);
            if (output[1][sample] != Sample(0))
                bus.silenceFlags &= ~uint64(2);
        }
        if (pointCount > 0)
            cutoff.store(value, std::memory_order_relaxed);
        return kResultOk;
    }

    std::optional<rust::Box<madsynth::BassRuntime>> runtime;
    std::atomic<double> cutoff{0.0};
    double appliedCutoff = -1.0;
};

} // namespace

BEGIN_FACTORY_DEF("MadSynth", "", "")
    DEF_CLASS2(INLINE_UID_FROM_FUID(processorId), PClassInfo::kManyInstances,
               kVstAudioEffectClass, "Forge Bass", Vst::kDistributable, Vst::PlugType::kInstrumentSynth,
               "0.1.0", kVstVersionString, BassProcessor::createInstance)
    DEF_CLASS2(INLINE_UID_FROM_FUID(controllerId), PClassInfo::kManyInstances,
               kVstComponentControllerClass, "Forge Bass Controller", 0, "", "0.1.0",
               kVstVersionString, BassController::createInstance)
END_FACTORY
