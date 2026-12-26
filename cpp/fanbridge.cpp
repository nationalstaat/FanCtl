#include "fb_internal.hpp"

#include <chrono>
#include <windows.h>
#include <cstdio>
#include <cstring>
#include <memory>
#include <mutex>

namespace fb {

FanState* Backend::fan(int32_t id) {
    if (id < 0 || static_cast<size_t>(id) >= fans.size()) return nullptr;
    return &fans[id];
}

int Backend::add_chip(const std::string& name, const std::string& driver, uint32_t flags) {
    ChipState c;
    c.index = static_cast<int32_t>(chips.size());
    c.flags = flags;
    c.name = name;
    c.driver = driver;
    chips.push_back(c);
    return c.index;
}

FanState& Backend::add_fan(int chip_index, const std::string& name, uint32_t caps) {
    FanState f;
    f.id = static_cast<int32_t>(fans.size());
    f.chip_index = chip_index;
    f.name = name;
    f.caps = caps;
    fans.push_back(f);
    if (chip_index >= 0 && static_cast<size_t>(chip_index) < chips.size()) chips[chip_index].fan_count++;
    return fans.back();
}

TempState& Backend::add_temp(int chip_index, const std::string& name, uint8_t kind) {
    TempState t;
    t.id = static_cast<int32_t>(temps.size());
    t.chip_index = chip_index;
    t.name = name;
    t.kind = kind;
    temps.push_back(t);
    if (chip_index >= 0 && static_cast<size_t>(chip_index) < chips.size()) chips[chip_index].temp_count++;
    return temps.back();
}

namespace {

struct Engine {
    std::mutex mtx;
    std::unique_ptr<IoOps> io;
    std::unique_ptr<Backend> backend;
    bool initialized = false;
    uint8_t admin = 0;
    int32_t status = FB_STATUS_NOT_INIT;
};

Engine& engine() {
    static Engine e;
    return e;
}

void copy_name(char* dst, const std::string& src) {
    std::snprintf(dst, FB_NAME_LEN, "%s", src.c_str());
}

} // namespace

} // namespace fb

using namespace fb;

extern "C" {

int32_t fb_status(void) {
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    return e.status;
}

uint32_t fb_api_version(void) { return FB_API_VERSION; }

int32_t fb_init(void) {
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    if (e.initialized) return e.backend->backend_code();

    e.admin = is_elevated() ? 1 : 0;
    if (GetEnvironmentVariableW(L"FANCTL_FORCE_SIM", nullptr, 0) > 0) {
        e.backend.reset(create_sim_backend());
        e.initialized = true;
        e.status = FB_STATUS_OK;
        return FB_BACKEND_SIM;
    }
    e.io.reset(create_io());
    std::string report;
    bool io_loaded = false;
    if (e.io) {
        report = "Pilote E/S: " + std::string(e.io->driver_name()) + "\n";
        Backend* hw = create_hardware_backend(e.io.get(), report);
        if (hw) {
            e.backend.reset(hw);
            io_loaded = true;
        } else {
            e.io.reset();
        }
    } else {
        report = "Pilote E/S: aucun (PawnIO, WinRing0x64.dll, inpoutx64.dll indisponibles)\n";
    }
    if (!io_loaded) {
        if (!e.backend) e.backend.reset(create_hardware_backend(nullptr, report));
        if (!e.backend) e.backend.reset(create_sim_backend());
        if (!e.admin) {
            e.status = FB_STATUS_NEED_ADMIN;
        } else if (!pawnio_installed()) {
            e.status = FB_STATUS_NEED_DRIVER;
        } else {
            e.status = FB_STATUS_NO_SUPERIO;
        }
    } else {
        e.status = FB_STATUS_OK;
    }
    if (e.status == FB_STATUS_NEED_ADMIN) {
        report += "Elevation requise: relancez FanCtl en administrateur.\n";
    } else if (e.status == FB_STATUS_NEED_DRIVER) {
        report += "Pilote PawnIO absent (C:\\Program Files\\PawnIO).\n";
    }
    e.initialized = true;
    return e.backend->backend_code();
}

void fb_shutdown(void) {
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    if (!e.initialized) return;
    if (e.backend) {
        for (auto& f : e.backend->fans) {
            if ((f.caps & FB_CAP_CONTROL) && f.mode == FB_MODE_MANUAL) {
                e.backend->set_auto(f.id);
            }
        }
    }
    e.backend.reset();
    e.io.reset();
    e.initialized = false;
    e.status = FB_STATUS_NOT_INIT;
}

int32_t fb_poll(fb_snapshot_t* out) {
    if (!out) return FB_ERR_ARG;
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    if (!e.initialized || !e.backend) return FB_ERR_INIT;

    auto t0 = std::chrono::steady_clock::now();
    e.backend->poll();
    auto t1 = std::chrono::steady_clock::now();
    uint32_t us = static_cast<uint32_t>(std::chrono::duration_cast<std::chrono::microseconds>(t1 - t0).count());

    std::memset(out, 0, sizeof(*out));
    out->api_version = FB_API_VERSION;
    out->backend = e.backend->backend_code();
    out->admin = e.admin;
    out->poll_us = us;

    Backend& b = *e.backend;
    int nc = static_cast<int>(b.chips.size());
    if (nc > FB_MAX_CHIPS) nc = FB_MAX_CHIPS;
    int nf = static_cast<int>(b.fans.size());
    if (nf > FB_MAX_FANS) nf = FB_MAX_FANS;
    int nt = static_cast<int>(b.temps.size());
    if (nt > FB_MAX_TEMPS) nt = FB_MAX_TEMPS;
    out->chip_count = nc;
    out->fan_count = nf;
    out->temp_count = nt;

    for (int i = 0; i < nc; ++i) {
        const ChipState& c = b.chips[i];
        fb_chip_t& d = out->chips[i];
        d.index = c.index;
        d.flags = c.flags;
        d.fan_count = c.fan_count;
        d.temp_count = c.temp_count;
        copy_name(d.name, c.name);
        copy_name(d.driver, c.driver);
    }
    for (int i = 0; i < nf; ++i) {
        const FanState& f = b.fans[i];
        fb_fan_t& d = out->fans[i];
        d.id = f.id;
        d.chip_index = f.chip_index;
        d.channel = f.channel;
        d.capabilities = f.caps;
        d.rpm = f.rpm;
        d.pwm = f.pwm;
        d.pwm_set = f.pwm_set;
        d.mode = f.mode;
        copy_name(d.name, f.name);
    }
    for (int i = 0; i < nt; ++i) {
        const TempState& t = b.temps[i];
        fb_temp_t& d = out->temps[i];
        d.id = t.id;
        d.chip_index = t.chip_index;
        d.celsius = t.celsius;
        d.kind = t.kind;
        copy_name(d.name, t.name);
    }
    return FB_OK;
}

int32_t fb_set_pwm(int32_t fan_id, float percent) {
    if (!(percent == percent)) return FB_ERR_ARG; /* NaN */
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    if (!e.initialized || !e.backend) return FB_ERR_INIT;
    return e.backend->set_pwm(fan_id, percent);
}

int32_t fb_set_auto(int32_t fan_id) {
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    if (!e.initialized || !e.backend) return FB_ERR_INIT;
    return e.backend->set_auto(fan_id);
}

int32_t fb_identify(char* buffer, int32_t length) {
    Engine& e = engine();
    std::lock_guard<std::mutex> lock(e.mtx);
    std::string text;
    if (e.initialized && e.backend) {
        text = e.backend->identify();
    } else {
        text = "Pont non initialise.\n";
    }
    int32_t needed = static_cast<int32_t>(text.size() + 1);
    if (!buffer || length <= 0) return needed;
    int32_t n = static_cast<int32_t>(text.size());
    if (n > length - 1) n = length - 1;
    std::memcpy(buffer, text.data(), static_cast<size_t>(n));
    buffer[n] = '\0';
    return n;
}

} // extern "C"
