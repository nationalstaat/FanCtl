#include "fb_internal.hpp"

#include <chrono>
#include <cmath>
#include <cstdio>

namespace fb {
namespace {

float clampf(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

float curve_eval(const float* xs, const float* ys, int n, float x) {
    if (x <= xs[0]) return ys[0];
    if (x >= xs[n - 1]) return ys[n - 1];
    for (int i = 1; i < n; ++i) {
        if (x <= xs[i]) {
            float t = (x - xs[i - 1]) / (xs[i] - xs[i - 1]);
            return ys[i - 1] + t * (ys[i] - ys[i - 1]);
        }
    }
    return ys[n - 1];
}

class SimBackend final : public Backend {
public:
    SimBackend() {
        add_chip("Simulation", "Simulateur integre", 0);
        for (int i = 0; i < 4; ++i) {
            FanState& f = add_fan(0, i == 0 ? "CPU Fan" : ("System Fan " + std::to_string(i)), FB_CAP_CONTROL | FB_CAP_RPM);
            f.channel = i;
            f.mode = FB_MODE_AUTO;
            f.rpm = 800.0f + 60.0f * static_cast<float>(i);
            f.pwm = 35.0f;
        }
        add_temp(0, "CPU Package", FB_TEMP_CPU);
        add_temp(0, "GPU", FB_TEMP_GPU);
        add_temp(0, "Moteur", FB_TEMP_BOARD);
        add_temp(0, "VRM", FB_TEMP_BOARD);
        temps[0].celsius = 44.0f;
        temps[1].celsius = 41.0f;
        temps[2].celsius = 32.0f;
        temps[3].celsius = 38.0f;
        for (int i = 0; i < 4; ++i) pwm_[i] = 35.0f;
        start_ = clock::now();
        last_ = start_;
    }

    bool poll() override {
        auto now = clock::now();
        float dt = std::chrono::duration<float>(now - last_).count();
        last_ = now;
        if (dt < 0.0f) dt = 0.0f;
        if (dt > 0.5f) dt = 0.5f;
        float t = std::chrono::duration<float>(now - start_).count();

        /* Profil de charge simule : vagues lentes + bouffee periodique. */
        float wave = 0.5f + 0.5f * std::sin(t * 0.17f);
        float burst = std::pow(std::fmax(0.0f, std::sin(t * 0.071f + 1.3f)), 6.0f);
        float load = clampf(0.25f + 0.45f * wave + 0.5f * burst, 0.0f, 1.0f);
        float gpu_load = clampf(0.2f + 0.5f * (0.5f + 0.5f * std::sin(t * 0.11f + 2.1f)) + 0.3f * burst, 0.0f, 1.0f);

        float cpu_fan = pwm_[0];
        float starve = cpu_fan < 30.0f ? (30.0f - cpu_fan) * 0.35f : 0.0f;

        float cpu_target = 38.0f + 44.0f * load + starve;
        float gpu_target = 36.0f + 34.0f * gpu_load;
        float board_target = 29.0f + 10.0f * load + 0.08f * starve;
        float vrm_target = 33.0f + 22.0f * load + 0.12f * starve;
        auto approach = [dt](float cur, float target, float rate) {
            return cur + (target - cur) * clampf(dt * rate, 0.0f, 1.0f);
        };
        temps[0].celsius = approach(temps[0].celsius, cpu_target, 0.35f);
        temps[1].celsius = approach(temps[1].celsius, gpu_target, 0.30f);
        temps[2].celsius = approach(temps[2].celsius, board_target, 0.15f);
        temps[3].celsius = approach(temps[3].celsius, vrm_target, 0.25f);

        static const float kCpuX[5] = {30.0f, 45.0f, 60.0f, 75.0f, 85.0f};
        static const float kCpuY[5] = {22.0f, 32.0f, 52.0f, 78.0f, 100.0f};
        float auto_cpu = curve_eval(kCpuX, kCpuY, 5, temps[0].celsius);
        float auto_sys = curve_eval(kCpuX, kCpuY, 5, std::fmax(temps[1].celsius, temps[3].celsius * 0.9f));

        for (int i = 0; i < 4; ++i) {
            FanState& f = fans[i];
            if (f.mode == FB_MODE_AUTO) {
                pwm_[i] = (i == 0) ? auto_cpu : auto_sys;
                f.pwm_set = -1.0f;
            } else {
                pwm_[i] = f.pwm_set >= 0.0f ? f.pwm_set : 0.0f;
            }
            float target_rpm = pwm_[i] < 8.0f ? 0.0f : (i == 0 ? 420.0f + pwm_[i] * 21.0f : 380.0f + pwm_[i] * 15.0f);
            float rate = target_rpm > f.rpm ? 1.6f : 0.7f;
            f.rpm = f.rpm + (target_rpm - f.rpm) * clampf(dt * rate, 0.0f, 1.0f);
            if (f.rpm < 1.0f) f.rpm = 0.0f;
            f.pwm = pwm_[i];
        }
        return true;
    }

    int32_t set_pwm(int32_t fan_id, float percent) override {
        FanState* f = fan(fan_id);
        if (!f) return FB_ERR_FAN;
        if (percent < 0.0f) percent = 0.0f;
        if (percent > 100.0f) percent = 100.0f;
        f->mode = FB_MODE_MANUAL;
        f->pwm_set = percent;
        pwm_[f->channel] = percent;
        f->pwm = percent;
        return FB_OK;
    }

    int32_t set_auto(int32_t fan_id) override {
        FanState* f = fan(fan_id);
        if (!f) return FB_ERR_FAN;
        f->mode = FB_MODE_AUTO;
        f->pwm_set = -1.0f;
        return FB_OK;
    }

    const char* name() const override { return "Simulation"; }
    uint8_t backend_code() const override { return FB_BACKEND_SIM; }

    std::string identify() override {
        std::string out = "Backend: simulation (aucun pilote d'acces materiel detecte)\n";
        out += "Placez WinRing0x64.dll + WinRing0x64.sys ou inpoutx64.dll + inpoutx64.sys\n";
        out += "a cote de fanctl.exe, puis lancez en administrateur pour piloter le Super I/O.\n";
        for (const auto& c : chips) out += "Chip " + std::to_string(c.index) + ": " + c.name + "\n";
        return out;
    }

private:
    using clock = std::chrono::steady_clock;
    clock::time_point start_;
    clock::time_point last_;
    float pwm_[4] = {};
};

} // namespace

Backend* create_sim_backend() { return new SimBackend(); }

} // namespace fb
