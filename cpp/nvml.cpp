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

bool NvmlGpu::poll(int index, float& temp_c, GpuFanReading& fan) const {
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
    if (p_fan_ && p_fan_(dev, &v) == 0) fan.pwm = static_cast<float>(v);
    if (p_fan_rpm_ && p_fan_rpm_(dev, &v) == 0) fan.rpm = static_cast<float>(v);
    return ok;
}

} // namespace fb
