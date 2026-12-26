#include "fb_internal.hpp"

#include <windows.h>

namespace fb {

NvmlGpu::NvmlGpu() {
    HMODULE h = LoadLibraryA("nvml.dll");
    if (!h) {
        char path[MAX_PATH];
        UINT n = GetSystemDirectoryA(path, MAX_PATH);
        if (n > 0 && n + 12 < MAX_PATH) {
            lstrcatA(path, "\\nvml.dll");
            h = LoadLibraryA(path);
        }
    }
    if (!h) return;
    handle_ = h;

    p_init_ = reinterpret_cast<decltype(p_init_)>(GetProcAddress(h, "nvmlInit_v2"));
    if (!p_init_) p_init_ = reinterpret_cast<decltype(p_init_)>(GetProcAddress(h, "nvmlInit"));
    p_shutdown_ = reinterpret_cast<decltype(p_shutdown_)>(GetProcAddress(h, "nvmlShutdown"));
    p_count_ = reinterpret_cast<decltype(p_count_)>(GetProcAddress(h, "nvmlDeviceGetCount_v2"));
    if (!p_count_) p_count_ = reinterpret_cast<decltype(p_count_)>(GetProcAddress(h, "nvmlDeviceGetCount"));
    p_handle_ = reinterpret_cast<decltype(p_handle_)>(GetProcAddress(h, "nvmlDeviceGetHandleByIndex_v2"));
    if (!p_handle_) p_handle_ = reinterpret_cast<decltype(p_handle_)>(GetProcAddress(h, "nvmlDeviceGetHandleByIndex"));
    p_temp_ = reinterpret_cast<decltype(p_temp_)>(GetProcAddress(h, "nvmlDeviceGetTemperature"));
    p_fan_ = reinterpret_cast<decltype(p_fan_)>(GetProcAddress(h, "nvmlDeviceGetFanSpeed"));
    p_fan_rpm_ = reinterpret_cast<decltype(p_fan_rpm_)>(GetProcAddress(h, "nvmlDeviceGetFanSpeedRPM"));
    p_num_ = reinterpret_cast<decltype(p_num_)>(GetProcAddress(h, "nvmlDeviceGetNumFans"));
    p_get_ = reinterpret_cast<decltype(p_get_)>(GetProcAddress(h, "nvmlDeviceGetFanSpeed_v2"));
    p_limits_ = reinterpret_cast<decltype(p_limits_)>(GetProcAddress(h, "nvmlDeviceGetMinMaxFanSpeed"));
    p_set_ = reinterpret_cast<decltype(p_set_)>(GetProcAddress(h, "nvmlDeviceSetFanSpeed_v2"));
    p_auto_ = reinterpret_cast<decltype(p_auto_)>(GetProcAddress(h, "nvmlDeviceSetDefaultFanSpeed_v2"));
    p_name_ = reinterpret_cast<decltype(p_name_)>(GetProcAddress(h, "nvmlDeviceGetName"));

    if (!p_init_ || !p_count_ || !p_handle_ || !p_temp_) return;
    if (p_init_() != 0) return;

    unsigned int n = 0;
    if (p_count_(&n) != 0) return;
    if (n > static_cast<unsigned int>(FB_MAX_CHIPS)) n = FB_MAX_CHIPS;
    for (unsigned int i = 0; i < n; ++i) {
        void* dev = nullptr;
        if (p_handle_(i, &dev) != 0 || !dev) continue;
        char buf[96] = {0};
        if (p_name_ && p_name_(dev, buf, sizeof(buf)) != 0) buf[0] = '\0';
        devices_[count_] = dev;
        names_[count_] = buf[0] ? buf : ("GPU " + std::to_string(i));
        ++count_;
    }
}

NvmlGpu::~NvmlGpu() {
    if (handle_) {
        if (p_shutdown_) p_shutdown_();
        FreeLibrary(static_cast<HMODULE>(handle_));
    }
}


unsigned NvmlGpu::fan_count(int g) const {
    unsigned n = 0;
    if (p_num_ && p_num_(devices_[g], &n) == 0 && n <= FB_MAX_FANS) return n;
    return 1; // Legacy monitoring only if indexed queries are unavailable.
}

unsigned NvmlGpu::capabilities(int g, unsigned channel) const {
    unsigned lo = 0, hi = 0, speed = 0, count = 0;
    void* dev = devices_[g];
    if (p_set_ && p_auto_ && p_get_ && p_limits_ && p_num_ &&
        !p_num_(dev, &count) && channel < count && !p_get_(dev, channel, &speed) &&
        !p_limits_(dev, &lo, &hi) && lo < hi && hi <= 100) {
        if (lo < 30) lo = 30;
        if (lo < hi) return FB_CAP_GPU | FB_CAP_RPM | FB_CAP_CONTROL | (lo << 8) | (hi << 16);
    }
    return FB_CAP_GPU | FB_CAP_RPM | FB_CAP_READONLY;
}

bool NvmlGpu::write(int g, unsigned channel, int percent) const {
    void* dev = devices_[g];
    if (percent < 0) return p_auto_ && !p_auto_(dev, channel);
    unsigned temp = 0;
    return p_set_ && !p_temp_(dev, 0, &temp) && temp > 0 && temp < 83 &&
           !p_set_(dev, channel, percent);
}

bool NvmlGpu::poll(int index, unsigned channel, float& temp_c, GpuFanReading& fan) const {
    if (index < 0 || index >= count_) return false;
    void* dev = devices_[index];
    bool ok = false;
    unsigned int v = 0;
    if (p_temp_ && p_temp_(dev, 0 /* NVML_TEMPERATURE_GPU */, &v) == 0) {
        temp_c = static_cast<float>(v);
        ok = true;
    }
    fan.pwm = -1.0f;
    fan.rpm = -1.0f;
    if (p_get_ && !p_get_(dev, channel, &v)) fan.pwm = static_cast<float>(v);
    else if (!channel && p_fan_ && p_fan_(dev, &v) == 0) fan.pwm = static_cast<float>(v);
    FanSpeed info{sizeof(FanSpeed) | (1u << 24), channel, 0};
    if (p_fan_rpm_ && !p_fan_rpm_(dev, &info)) fan.rpm = static_cast<float>(info.speed);
    return ok;
}

} // namespace fb
