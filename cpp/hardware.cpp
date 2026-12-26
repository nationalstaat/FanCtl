#include "fb_internal.hpp"

#include <cpuid.h>

#include <cstdarg>
#include <cstdio>
#include <utility>

namespace fb {
namespace {

std::string fmt(const char* format, ...) {
    char buf[512];
    va_list args;
    va_start(args, format);
    std::vsnprintf(buf, sizeof(buf), format, args);
    va_end(args);
    return buf;
}

bool cpu_is_intel() {
    unsigned int a = 0, b = 0, c = 0, d = 0;
    __cpuid(0, a, b, c, d);
    return b == 0x756E6547u && d == 0x49656E69u && c == 0x6C65746Eu;
}

class HardwareBackend final : public Backend {
public:
    HardwareBackend(IoOps* io, std::string report) : io_(io), report_(std::move(report)) {}

    ~HardwareBackend() override { shutdown(); }

    bool build() {
        std::vector<SioChip> found;
        std::string log = "Super I/O:\n";
        if (io_) detect_superio(*io_, found, log);
        if (found.empty()) log += "  aucun chip detecte\n";
        report_ += log;

        for (const SioChip& chip : found) {
            if (chips.size() >= static_cast<size_t>(FB_MAX_CHIPS)) break;
            if (fans.size() + chip.nfans > static_cast<size_t>(FB_MAX_FANS)) break;
            if (temps.size() + chip.ntemps > static_cast<size_t>(FB_MAX_TEMPS)) break;
            int chip_index = add_chip(chip.name, "Super I/O", 0);
            int fan_base = static_cast<int>(fans.size());
            int temp_base = static_cast<int>(temps.size());
            for (int i = 0; i < chip.nfans; ++i) {
                uint32_t caps = FB_CAP_RPM;
                if (i < chip.ncontrols) caps |= FB_CAP_CONTROL;
                FanState& f = add_fan(chip_index, "Fan " + std::to_string(i + 1), caps);
                f.channel = i;
                f.ite_pwm_reg = chip.ite_pwm_ctrl[i];
                f.ite_pwm_ext = chip.ite_pwm_ext[i];
                f.ite_has_ext = chip.ite_ext;
                f.ite_alt6 = chip.ite_alt6;
                f.nuv_pwm_cmd = chip.nuv_pwm_cmd[i];
                f.nuv_mode = chip.nuv_mode[i];
                f.fin_pwm = static_cast<uint8_t>(0xA3 + 0x10 * i);
                f.fin_has_enable = chip.fin_enable;
            }
            std::string names[8];
            int nt = sio_temp_names(chip, names, 8);
            for (int i = 0; i < chip.ntemps && i < nt; ++i) {
                add_temp(chip_index, names[i], FB_TEMP_BOARD);
            }
            sio_chips_.push_back(chip);
            sio_fan_base_.push_back(fan_base);
            sio_temp_base_.push_back(temp_base);
        }

        /* Temperature CPU via MSR DTS (Intel). */
        if (io_ && cpu_is_intel()) {
            uint32_t eax = 0, edx = 0;
            if (io_->rdmsr(0x1A2, eax, edx)) {
                int tjmax = static_cast<int>((eax >> 16) & 0xFF);
                if (tjmax >= 60 && tjmax <= 125 && chips.size() < static_cast<size_t>(FB_MAX_CHIPS) &&
                    temps.size() < static_cast<size_t>(FB_MAX_TEMPS)) {
                    int ci = add_chip("Processeur", "MSR DTS", 0);
                    add_temp(ci, "CPU Package", FB_TEMP_CPU);
                    cpu_temp_index_ = static_cast<int>(temps.size()) - 1;
                    tjmax_ = tjmax;
                }
            }
        }

        /* GPU : temperatures et ventilateurs via NVML. */
        if (nvml_.available()) {
            for (int g = 0; g < nvml_.count(); ++g) {
                if (chips.size() >= static_cast<size_t>(FB_MAX_CHIPS)) break;
                if (temps.size() + 1 > static_cast<size_t>(FB_MAX_TEMPS)) break;
                int ci = add_chip(nvml_.name(g), "NVML", 0);
                add_temp(ci, "GPU " + std::to_string(g), FB_TEMP_GPU);
                gpu_temp_index_[g] = static_cast<int>(temps.size()) - 1;
                unsigned count = nvml_.fan_count(g);
                for (unsigned ch = 0; ch < count && fans.size() < FB_MAX_FANS; ++ch) {
                    std::string label = "Ventilateur GPU " + std::to_string(g);
                    if (count > 1) label += " #" + std::to_string(ch + 1);
                    FanState& f = add_fan(ci, label, nvml_.capabilities(g, ch));
                    f.gpu_index = g;
                    f.channel = ch;
                }
            }
            report_ += "NVML: " + std::to_string(nvml_.count()) + " GPU\n";
        } else {
            report_ += "NVML: indisponible\n";
        }

        if (fans.empty()) {
            report_ += "Aucun canal ventilateur exploitable.\n";
            return false;
        }
        poll();
        return true;
    }

    bool poll() override {
        bool ok = false;
        for (size_t i = 0; i < sio_chips_.size(); ++i) {
            ok |= sio_poll(*io_, sio_chips_[i], sio_fan_base_[i], sio_temp_base_[i], fans, temps);
        }
        if (cpu_temp_index_ >= 0) {
            float t = read_cpu_temp();
            if (t > 0.0f) temps[cpu_temp_index_].celsius = t;
        }
        for (int g = 0; g < nvml_.count(); ++g) {
            if (gpu_temp_index_[g] < 0) continue;
            float temp = -1;
            GpuFanReading reading;
            bool valid = nvml_.poll(g, 0, temp, reading);
            temps[gpu_temp_index_[g]].celsius = temp;
            ok |= valid;
            for (auto& f : fans) {
                if (f.gpu_index != g) continue;
                if (f.channel) valid = nvml_.poll(g, f.channel, temp, reading);
                f.rpm = reading.rpm;
                f.pwm = reading.pwm;
                if ((!valid || temp <= 0 || temp >= 83) && f.mode == FB_MODE_MANUAL)
                    set_auto(f.id);
            }
        }
        return ok;
    }

    int32_t set_pwm(int32_t fan_id, float percent) override {
        FanState* f = fan(fan_id);
        if (!f) return FB_ERR_FAN;
        if (!(f->caps & FB_CAP_CONTROL)) return FB_ERR_RO;
        if (f->gpu_index >= 0) {
            int lo = (f->caps >> 8) & 255, hi = (f->caps >> 16) & 255;
            int value = static_cast<int>((percent < lo ? lo : percent > hi ? hi : percent) + 0.5f);
            if (!nvml_.write(f->gpu_index, f->channel, value)) return FB_ERR_IO;
            f->mode = FB_MODE_MANUAL;
            return FB_OK;
        }
        if (f->chip_index < 0 || static_cast<size_t>(f->chip_index) >= sio_chips_.size()) return FB_ERR_IO;
        return sio_set_pwm(*io_, sio_chips_[f->chip_index], *f, percent) ? FB_OK : FB_ERR_IO;
    }

    int32_t set_auto(int32_t fan_id) override {
        FanState* f = fan(fan_id);
        if (!f) return FB_ERR_FAN;
        if (!(f->caps & FB_CAP_CONTROL)) return FB_ERR_RO;
        if (f->gpu_index >= 0) {
            if (!nvml_.write(f->gpu_index, f->channel, -1)) return FB_ERR_IO;
            f->mode = FB_MODE_AUTO;
            return FB_OK;
        }
        if (f->chip_index < 0 || static_cast<size_t>(f->chip_index) >= sio_chips_.size()) return FB_ERR_IO;
        return sio_set_auto(*io_, sio_chips_[f->chip_index], *f) ? FB_OK : FB_ERR_IO;
    }

    const char* name() const override { return "Materiel"; }
    uint8_t backend_code() const override { return io_ ? io_->backend_code() : FB_BACKEND_NVML; }

    std::string identify() override {
        std::string out = report_;
        out += "Pilote: " + std::string(io_ ? io_->driver_name() : "NVML") + "\n";
        for (const auto& c : chips) {
            out += fmt("Chip %d: %s [%s]\n", c.index, c.name.c_str(), c.driver.c_str());
        }
        for (const auto& f : fans) {
            out += fmt("  Fan %d: %s chip=%d ch=%d caps=0x%X\n", f.id, f.name.c_str(), f.chip_index, f.channel, f.caps);
        }
        for (const auto& t : temps) {
            out += fmt("  Temp %d: %s chip=%d kind=%u\n", t.id, t.name.c_str(), t.chip_index, t.kind);
        }
        if (cpu_temp_index_ >= 0) out += fmt("TjMax: %d C\n", tjmax_);
        return out;
    }

    void shutdown() {
        for (auto& f : fans) {
            if ((f.caps & FB_CAP_CONTROL) && f.mode == FB_MODE_MANUAL) {
                set_auto(f.id);
            }
        }
    }

private:
    float read_cpu_temp() {
        uint32_t eax = 0, edx = 0;
        if (io_->rdmsr(0x1B1, eax, edx)) {
            int offset = static_cast<int>((eax >> 16) & 0x7F);
            if (offset > 0) return static_cast<float>(tjmax_ - offset);
        }
        if (io_->rdmsr(0x19C, eax, edx)) {
            int offset = static_cast<int>((eax >> 16) & 0x7F);
            if (offset > 0) return static_cast<float>(tjmax_ - offset);
        }
        return -1.0f;
    }

    IoOps* io_ = nullptr;
    std::string report_;
    std::vector<SioChip> sio_chips_;
    std::vector<int> sio_fan_base_;
    std::vector<int> sio_temp_base_;
    NvmlGpu nvml_;
    int cpu_temp_index_ = -1;
    int tjmax_ = 100;
    int gpu_temp_index_[FB_MAX_CHIPS] = {-1, -1, -1, -1};
};

} // namespace

Backend* create_hardware_backend(IoOps* io, std::string& report) {
    std::string initial = report;
    auto* b = new HardwareBackend(io, initial);
    if (!b->build()) {
        report = b->identify();
        delete b;
        return nullptr;
    }
    report = b->identify();
    return b;
}

} // namespace fb
