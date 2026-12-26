#pragma once

#include "fb_api.h"

#include <cstdint>
#include <string>
#include <vector>

namespace fb {

/* Acces bas niveau aux ports d'E/S et aux MSR (PawnIO, WinRing0 ou inpoutx64). */
struct IoOps {
    virtual ~IoOps() = default;
    virtual uint8_t inb(uint16_t port) = 0;
    virtual void outb(uint16_t port, uint8_t value) = 0;
    virtual bool rdmsr(uint32_t index, uint32_t& eax, uint32_t& edx) {
        (void)index; (void)eax; (void)edx;
        return false;
    }
    /* PawnIO LpcIO : selection du slot 0x2E/0x4E puis autorisation des BARs.
       Sans effet pour WinRing0 / inpoutx64. */
    virtual bool select_slot(int slot) {
        (void)slot;
        return true;
    }
    virtual bool find_bars() { return true; }
    virtual const char* driver_name() const = 0;
    virtual uint8_t backend_code() const = 0;
};

IoOps* create_io();
bool is_elevated();
bool pawnio_installed();

/* Ventilateur logique expose au reste du pont. */
struct FanState {
    int32_t id = -1;
    int32_t chip_index = 0;
    int32_t channel = 0;
    uint32_t caps = 0;
    std::string name;
    float rpm = -1.0f;
    float pwm = -1.0f;
    float pwm_set = -1.0f;
    uint8_t mode = FB_MODE_AUTO;

    /* ITE IT87xx */
    uint8_t ite_pwm_reg = 0;
    uint8_t ite_pwm_ext = 0;
    uint8_t ite_init_pwm = 0;
    uint8_t ite_init_ext = 0;
    uint8_t ite_init_main = 0;
    bool ite_has_ext = false;
    bool ite_alt6 = false;

    /* Nuvoton NCT67xx */
    uint16_t nuv_pwm_cmd = 0;
    uint16_t nuv_mode = 0;
    uint8_t nuv_init_mode = 0;
    uint8_t nuv_init_cmd = 0;

    /* Fintek F718xx */
    uint8_t fin_pwm = 0;
    uint8_t fin_init_pwm = 0;
    uint8_t fin_init_enable = 0;
    bool fin_has_enable = false;

    /* GPU NVML (lecture seule) */
    int gpu_index = -1;
    int gpu_fan_index = 0;
};

struct TempState {
    int32_t id = -1;
    int32_t chip_index = 0;
    float celsius = -1.0f;
    uint8_t kind = FB_TEMP_BOARD;
    std::string name;
};

struct ChipState {
    int32_t index = 0;
    uint32_t flags = 0;
    int32_t fan_count = 0;
    int32_t temp_count = 0;
    std::string name;
    std::string driver;
};

struct Backend {
    std::vector<ChipState> chips;
    std::vector<FanState> fans;
    std::vector<TempState> temps;

    virtual ~Backend() = default;
    virtual bool poll() = 0;
    virtual int32_t set_pwm(int32_t fan_id, float percent) = 0;
    virtual int32_t set_auto(int32_t fan_id) = 0;
    virtual const char* name() const = 0;
    virtual uint8_t backend_code() const = 0;
    virtual std::string identify() = 0;

    FanState* fan(int32_t id);
    int add_chip(const std::string& name, const std::string& driver, uint32_t flags);
    FanState& add_fan(int chip_index, const std::string& name, uint32_t caps);
    TempState& add_temp(int chip_index, const std::string& name, uint8_t kind);
};

/* --- Super I/O --- */
struct SioChip {
    enum Kind { ITE = 0, NUVOTON = 1, FINTEK = 2 };
    Kind kind = ITE;
    std::string name;
    uint16_t base = 0; /* base runtime : index = base+5, data = base+6 */
    uint8_t revision = 0;
    int nfans = 0;
    int ncontrols = 0;
    int ntemps = 0;

    /* ITE */
    bool ite_ext = false;
    bool ite_alt6 = false;
    bool ite_bank4 = false;
    bool ite_has16 = true;
    uint8_t ite_pwm_ctrl[6] = {};
    uint8_t ite_pwm_ext[6] = {};
    uint8_t ite_tach[6] = {};
    uint8_t ite_tach_ext[6] = {};
    uint8_t ite_disabled = 0; /* bitmask fans sans compteur 16 bits */
    uint8_t ite_init_pwm[6] = {};
    uint8_t ite_init_ext[6] = {};
    uint8_t ite_init_main = 0;

    /* Nuvoton */
    bool nuv_direct = false;      /* NCT6771F / NCT6776F : compteur = tr/min */
    bool nuv_677x_layout = false; /* disposition temperatures 6771/6776 */
    bool nuv_6779_layout = false; /* disposition temperatures 6779D */
    bool nuv_aux4 = false;        /* AUXTIN4 disponible (6796+) */
    uint16_t nuv_pwm_cmd[7] = {};
    uint16_t nuv_mode[7] = {};
    uint16_t nuv_pwm_out[7] = {};
    uint16_t nuv_fancnt[7] = {};
    uint16_t nuv_rpm[7] = {};
    uint8_t nuv_init_mode[7] = {};
    uint8_t nuv_init_cmd[7] = {};
    float nuv_min_rpm = 0.0f;

    /* Fintek */
    bool fin_enable = false;
    uint8_t fin_init_pwm[4] = {};
    uint8_t fin_init_enable = 0;

    mutable int nuv_bank = -1;
};

bool detect_superio(IoOps& io, std::vector<SioChip>& out, std::string& log);
bool sio_poll(IoOps& io, const SioChip& chip, int fan_base, int temp_base,
              std::vector<FanState>& fans, std::vector<TempState>& temps);
bool sio_set_pwm(IoOps& io, const SioChip& chip, FanState& fan, float percent);
bool sio_set_auto(IoOps& io, const SioChip& chip, FanState& fan);
int sio_temp_names(const SioChip& chip, std::string* names, int max_names);

/* --- GPU NVML --- */
struct GpuFanReading {
    float rpm = -1.0f;
    float pwm = -1.0f;
};

class NvmlGpu {
public:
    NvmlGpu();
    ~NvmlGpu();
    bool available() const { return count_ > 0; }
    int count() const { return count_; }
    const std::string& name(int index) const { return names_[index]; }
    unsigned fan_count(int g) const;
    unsigned capabilities(int g, unsigned channel) const;
    bool write(int g, unsigned channel, int percent) const;
    bool poll(int index, unsigned channel, float& temp_c, GpuFanReading& fan) const;
    const char* driver() const { return driver_; }

private:
    void* handle_ = nullptr;
    int count_ = 0;
    std::string names_[FB_MAX_CHIPS];
    const char* driver_ = "nvml.dll";
    void* devices_[FB_MAX_CHIPS] = {};

    int (*p_init_)() = nullptr;
    int (*p_shutdown_)() = nullptr;
    int (*p_count_)(unsigned int*) = nullptr;
    int (*p_handle_)(unsigned int, void**) = nullptr;
    int (*p_temp_)(void*, int, unsigned int*) = nullptr;
    int (*p_fan_)(void*, unsigned int*) = nullptr;
    struct FanSpeed { unsigned version, fan, speed; };
    int (*p_num_)(void*, unsigned*) = nullptr;
    int (*p_get_)(void*, unsigned, unsigned*) = nullptr;
    int (*p_limits_)(void*, unsigned*, unsigned*) = nullptr;
    int (*p_set_)(void*, unsigned, unsigned) = nullptr;
    int (*p_auto_)(void*, unsigned) = nullptr;
    int (*p_fan_rpm_)(void*, FanSpeed*) = nullptr;
    int (*p_name_)(void*, char*, unsigned int) = nullptr;
};

Backend* create_hardware_backend(IoOps* io, std::string& report);
Backend* create_sim_backend();

} // namespace fb
