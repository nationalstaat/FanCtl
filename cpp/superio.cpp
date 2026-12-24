#include "fb_internal.hpp"

#include <cstdio>

namespace fb {
namespace {

/* ---------- Acces config Super I/O ---------- */

void cfg_enter_wb(IoOps& io, uint8_t cfg) {
    /* Nuvoton / Fintek / Winbond : sequence 0x87 0x87. */
    io.outb(cfg, 0x87);
    io.outb(cfg, 0x87);
}

void cfg_exit_wb(IoOps& io, uint8_t cfg) {
    io.outb(cfg, 0xAA);
}

void cfg_enter_ite(IoOps& io, uint8_t cfg) {
    io.outb(cfg, 0x87);
    io.outb(cfg, 0x01);
    io.outb(cfg, 0x55);
    io.outb(cfg, cfg == 0x2E ? 0xAA : 0x55);
}

void cfg_exit_ite(IoOps& io, uint8_t cfg) {
    /* L'ITE secondaire (0x4E) n'est pas referme, comme sous LibreHardwareMonitor. */
    if (cfg != 0x2E) return;
    io.outb(cfg, 0x02);
    io.outb(cfg + 1, 0x02);
}

uint8_t cfg_r(IoOps& io, uint8_t cfg, uint8_t reg) {
    io.outb(cfg, reg);
    return io.inb(cfg + 1);
}

void cfg_w(IoOps& io, uint8_t cfg, uint8_t reg, uint8_t value) {
    io.outb(cfg, reg);
    io.outb(cfg + 1, value);
}

/* ---------- Acces runtime ---------- */

inline uint8_t reg_r(IoOps& io, uint16_t base, uint8_t reg) {
    io.outb(static_cast<uint16_t>(base + 5), reg);
    return io.inb(static_cast<uint16_t>(base + 6));
}

inline void reg_w(IoOps& io, uint16_t base, uint8_t reg, uint8_t value) {
    io.outb(static_cast<uint16_t>(base + 5), reg);
    io.outb(static_cast<uint16_t>(base + 6), value);
}

inline void ite_bank0(IoOps& io, const SioChip& c) {
    if (!c.ite_bank4) return;
    uint8_t v = reg_r(io, c.base, 0x06);
    if (v & 0x60) reg_w(io, c.base, 0x06, static_cast<uint8_t>(v & 0x9F));
}

inline void nuv_bank(IoOps& io, const SioChip& c, int bank) {
    if (c.nuv_bank == bank) return;
    reg_w(io, c.base, 0x4E, static_cast<uint8_t>(bank & 0x0F));
    c.nuv_bank = bank;
}

inline uint8_t nuv_r(IoOps& io, const SioChip& c, uint16_t addr) {
    nuv_bank(io, c, (addr >> 8) & 0x0F);
    return reg_r(io, c.base, static_cast<uint8_t>(addr & 0xFF));
}

inline void nuv_w(IoOps& io, const SioChip& c, uint16_t addr, uint8_t value) {
    nuv_bank(io, c, (addr >> 8) & 0x0F);
    reg_w(io, c.base, static_cast<uint8_t>(addr & 0xFF), value);
}

/* ---------- Tables ---------- */

struct IteSpec {
    uint16_t id;
    const char* name;
    uint8_t nfans, ncontrols, ntemps;
    bool ext, alt6, bank4;
};

const IteSpec kIte[] = {
    {0x8613, "IT8613E", 5, 4, 4, true, true, false},
    {0x8620, "IT8620E", 5, 5, 3, true, false, false},
    {0x8625, "IT8625E", 6, 6, 3, true, true, false},
    {0x8628, "IT8628E", 6, 6, 6, true, false, false},
    {0x8631, "IT8631E", 2, 2, 2, true, false, false},
    {0x8638, "IT8638E", 2, 2, 2, true, false, false},
    {0x8655, "IT8655E", 3, 3, 6, true, false, true},
    {0x8665, "IT8665E", 6, 6, 6, true, true, true},
    {0x8686, "IT8686E", 6, 5, 7, true, false, false},
    {0x8688, "IT8688E", 6, 5, 6, true, false, false},
    {0x8689, "IT8689E", 6, 6, 6, true, false, true},
    {0x8696, "IT8696E", 6, 6, 6, true, false, false},
    {0x8705, "IT8705F", 3, 3, 3, false, false, false},
    {0x8712, "IT8712F", 5, 3, 3, false, false, false},
    {0x8716, "IT8716F", 5, 3, 3, false, false, false},
    {0x8718, "IT8718F", 5, 3, 3, false, false, false},
    {0x8720, "IT8720F", 5, 3, 3, false, false, false},
    {0x8721, "IT8721F", 5, 3, 3, true, false, false},
    {0x8726, "IT8726F", 5, 3, 3, false, false, false},
    {0x8728, "IT8728F", 5, 3, 3, true, false, false},
    {0x8771, "IT8771E", 5, 3, 3, false, false, false},
    {0x8772, "IT8772E", 5, 3, 3, true, false, false},
    {0x8790, "IT8790E", 5, 3, 3, false, false, false},
    {0x8733, "IT8792E", 3, 3, 3, true, false, false},
    {0x8695, "IT87952E", 3, 3, 3, true, false, false},
};

struct NuvSpec {
    uint8_t id, mask, rev;
    const char* name;
    uint8_t nfans, ncontrols;
    bool direct;
};

const NuvSpec kNuv[] = {
    {0xB4, 0xF0, 0x70, "NCT6771F", 4, 3, true},
    {0xC3, 0xF0, 0x30, "NCT6776F", 5, 3, true},
    {0xC5, 0xF0, 0x60, "NCT6779D", 5, 5, false},
    {0xC8, 0xFF, 0x03, "NCT6791D", 6, 6, false},
    {0xC9, 0xFF, 0x11, "NCT6792D", 6, 6, false},
    {0xC9, 0xFF, 0x13, "NCT6792D-A", 6, 6, false},
    {0xD1, 0xFF, 0x21, "NCT6793D", 6, 6, false},
    {0xD3, 0xFF, 0x52, "NCT6795D", 6, 6, false},
    {0xD4, 0xFF, 0x23, "NCT6796D", 6, 6, false},
    {0xD4, 0xFF, 0x2A, "NCT6796D-R", 7, 7, false},
    {0xD4, 0xFF, 0x51, "NCT6797D", 7, 7, false},
    {0xD4, 0xFF, 0x2B, "NCT6798D", 7, 7, false},
    {0xD8, 0xFF, 0x02, "NCT6799D", 7, 7, false},
    {0xD8, 0xFF, 0x06, "NCT6701D", 7, 7, false},
};

struct FinSpec {
    uint8_t id, rev;
    const char* name;
    uint8_t nfans, ncontrols, ntemps;
    bool enable;
};

const FinSpec kFin[] = {
    {0x05, 0x41, "F71882", 4, 4, 3, false},
    {0x06, 0x01, "F71862", 3, 0, 3, false},
    {0x07, 0x23, "F71889F", 3, 0, 3, false},
    {0x08, 0x14, "F71869", 3, 0, 3, false},
    {0x09, 0x01, "F71808E", 3, 0, 2, false},
    {0x09, 0x09, "F71889ED", 3, 3, 3, true},
    {0x10, 0x05, "F71889AD", 3, 3, 3, true},
    {0x10, 0x07, "F71869A", 3, 0, 3, false},
    {0x11, 0x06, "F71878AD", 3, 3, 3, true},
    {0x11, 0x18, "F71811", 3, 0, 3, false},
};

const IteSpec* find_ite(uint16_t id) {
    for (const auto& s : kIte)
        if (s.id == id) return &s;
    return nullptr;
}

const NuvSpec* find_nuv(uint8_t id, uint8_t rev) {
    for (const auto& s : kNuv)
        if (s.id == id && (rev & s.mask) == s.rev) return &s;
    return nullptr;
}

const FinSpec* find_fin(uint8_t id, uint8_t rev) {
    for (const auto& s : kFin)
        if (s.id == id && s.rev == rev) return &s;
    return nullptr;
}

bool valid_base(uint16_t base) {
    return base >= 0x100 && (base & 0xF007) == 0;
}

void log_line(std::string& log, const std::string& s) {
    log += s;
    log += '\n';
}

/* ---------- Detection Nuvoton / Fintek ---------- */

bool probe_nuv_fin(IoOps& io, uint8_t cfg, SioChip& out, std::string& log) {
    cfg_enter_wb(io, cfg);
    uint8_t id = cfg_r(io, cfg, 0x20);
    uint8_t rev = cfg_r(io, cfg, 0x21);
    const NuvSpec* ns = find_nuv(id, rev);
    const FinSpec* fs = ns ? nullptr : find_fin(id, rev);
    if (!ns && !fs) {
        cfg_exit_wb(io, cfg);
        return false;
    }
    uint8_t ldn = ns ? 0x0B : 0x04;
    /* PawnIO : autorise les ports des BARs tant que le mode config est ouvert. */
    io.find_bars();
    cfg_w(io, cfg, 0x07, ldn);
    uint16_t b1 = static_cast<uint16_t>((cfg_r(io, cfg, 0x60) << 8) | cfg_r(io, cfg, 0x61));
    uint16_t b2 = static_cast<uint16_t>((cfg_r(io, cfg, 0x60) << 8) | cfg_r(io, cfg, 0x61));
    uint16_t vid = 0;
    if (fs) vid = static_cast<uint16_t>((cfg_r(io, cfg, 0x23) << 8) | cfg_r(io, cfg, 0x24));
    /* NCT679x : leve le verrou d'espace E/S du moniteur materiel. */
    if (ns && b1 == b2) {
        uint8_t lock = cfg_r(io, cfg, 0x28);
        if (lock & 0x10) cfg_w(io, cfg, 0x28, static_cast<uint8_t>(lock & ~0x10));
    }
    cfg_exit_wb(io, cfg);

    uint16_t base = b1;
    if ((base & 0x07) == 0x05) base &= 0xFFF8;
    if (b1 != b2 || !valid_base(base)) {
        log_line(log, "  candidat " + std::string(ns ? ns->name : fs->name) + " : base invalide");
        return false;
    }

    SioChip c;
    c.base = base;
    c.revision = rev;
    c.nuv_bank = -1;

    if (ns) {
        uint8_t hi = nuv_r(io, c, 0x804F);
        uint8_t lo = nuv_r(io, c, 0x004F);
        if (static_cast<uint16_t>((hi << 8) | lo) != 0x5CA3) {
            log_line(log, "  candidat " + std::string(ns->name) + " : vendor ID invalide");
            return false;
        }
        c.kind = SioChip::NUVOTON;
        c.name = ns->name;
        c.nfans = ns->nfans;
        c.ncontrols = ns->ncontrols;
        c.nuv_direct = ns->direct;
        c.nuv_677x_layout = ns->direct;
        c.nuv_6779_layout = (std::string(ns->name) == "NCT6779D");
        c.nuv_aux4 = !c.nuv_direct && !c.nuv_6779_layout;
        c.ntemps = c.nuv_direct ? 3 : (c.nuv_6779_layout ? 7 : (c.nuv_aux4 ? 8 : 7));
        if (c.nuv_aux4) c.ntemps = 8;

        static const uint16_t kCmd[7] = {0x109, 0x209, 0x309, 0x809, 0x909, 0xA09, 0xB09};
        static const uint16_t kMode[7] = {0x102, 0x202, 0x302, 0x802, 0x902, 0xA02, 0xB02};
        static const uint16_t kOutExt[7] = {0x001, 0x003, 0x011, 0x013, 0x015, 0xA09, 0xB09};
        static const uint16_t kOutStd[7] = {0x001, 0x003, 0x011, 0x013, 0x015, 0x017, 0x029};
        static const uint16_t kCnt[7] = {0x4B0, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC};
        bool ext_out = (std::string(ns->name) == "NCT6797D" || std::string(ns->name) == "NCT6798D" ||
                        std::string(ns->name) == "NCT6799D");
        for (int i = 0; i < 7; ++i) {
            c.nuv_pwm_cmd[i] = kCmd[i];
            c.nuv_mode[i] = kMode[i];
            c.nuv_pwm_out[i] = ext_out ? kOutExt[i] : kOutStd[i];
            c.nuv_fancnt[i] = kCnt[i];
            c.nuv_rpm[i] = static_cast<uint16_t>(0x656 + (i << 1));
        }
        c.nuv_min_rpm = (ns->id == 0xB4) ? (1.35e6f / 0xFFFF) : (1.35e6f / 0x1FFF);

        /* Capture de l'etat d'origine pour la restauration automatique. */
        for (int i = 0; i < c.ncontrols; ++i) {
            c.nuv_init_mode[i] = nuv_r(io, c, c.nuv_mode[i]);
            c.nuv_init_cmd[i] = nuv_r(io, c, c.nuv_pwm_cmd[i]);
        }
        out = c;
        return true;
    }

    /* Fintek */
    if (vid != 0x1934) {
        log_line(log, "  candidat " + std::string(fs->name) + " : vendor ID invalide");
        return false;
    }
    c.kind = SioChip::FINTEK;
    c.name = fs->name;
    c.nfans = fs->nfans;
    c.ncontrols = fs->ncontrols;
    c.ntemps = fs->ntemps;
    c.fin_enable = fs->enable;
    if (c.fin_enable) c.fin_init_enable = reg_r(io, c.base, 0x96);
    for (int i = 0; i < c.ncontrols; ++i) c.fin_init_pwm[i] = reg_r(io, c.base, static_cast<uint8_t>(0xA3 + 0x10 * i));
    out = c;
    return true;
}

/* ---------- Detection ITE ---------- */

bool probe_ite(IoOps& io, uint8_t cfg, SioChip& out, std::string& log) {
    bool entered = false;
    uint16_t id = 0;
    if (cfg == 0x4E) {
        /* Ne pas re-entrer un IT8792 deja en mode config (sinon ID 0x8883). */
        id = static_cast<uint16_t>((cfg_r(io, cfg, 0x20) << 8) | cfg_r(io, cfg, 0x21));
    }
    if (!find_ite(id)) {
        cfg_enter_ite(io, cfg);
        entered = true;
        id = static_cast<uint16_t>((cfg_r(io, cfg, 0x20) << 8) | cfg_r(io, cfg, 0x21));
    }
    const IteSpec* s = find_ite(id);
    if (!s) {
        if (entered) cfg_exit_ite(io, cfg);
        return false;
    }
    /* PawnIO : autorise les ports des BARs tant que le mode config est ouvert. */
    io.find_bars();
    cfg_w(io, cfg, 0x07, 0x04);
    uint16_t b1 = static_cast<uint16_t>((cfg_r(io, cfg, 0x60) << 8) | cfg_r(io, cfg, 0x61));
    uint16_t b2 = static_cast<uint16_t>((cfg_r(io, cfg, 0x60) << 8) | cfg_r(io, cfg, 0x61));
    uint8_t rev = cfg_r(io, cfg, 0x22);
    if (entered) cfg_exit_ite(io, cfg);

    if (b1 != b2 || !valid_base(b1)) {
        log_line(log, "  candidat " + std::string(s->name) + " : base invalide");
        return false;
    }

    SioChip c;
    c.kind = SioChip::ITE;
    c.name = s->name;
    c.base = b1;
    c.revision = static_cast<uint8_t>(rev & 0x0F);
    c.nfans = s->nfans;
    c.ncontrols = s->ncontrols;
    c.ntemps = s->ntemps;
    c.ite_ext = s->ext;
    c.ite_alt6 = s->alt6;
    c.ite_bank4 = s->bank4;
    c.ite_has16 = !((id == 0x8705 && c.revision < 3) || (id == 0x8712 && c.revision < 8));

    uint8_t vendor = reg_r(io, c.base, 0x58);
    if (vendor != 0x90 && vendor != 0x7F) {
        log_line(log, "  candidat " + std::string(s->name) + " : vendor ID invalide");
        return false;
    }
    uint8_t cfg0 = reg_r(io, c.base, 0x00);
    if (!(cfg0 & 0x10) && id != 0x8655 && id != 0x8665) {
        log_line(log, "  candidat " + std::string(s->name) + " : registre de configuration invalide");
        return false;
    }

    static const uint8_t kPwmDefault[6] = {0x15, 0x16, 0x17, 0x7F, 0xA7, 0xAF};
    static const uint8_t kPwmAlt[6] = {0x15, 0x16, 0x17, 0x1E, 0x1F, 0x92};
    static const uint8_t kExt[6] = {0x63, 0x6B, 0x73, 0x7B, 0xA3, 0xAB};
    static const uint8_t kTach[6] = {0x0D, 0x0E, 0x0F, 0x80, 0x82, 0x4C};
    static const uint8_t kTachExt[6] = {0x18, 0x19, 0x1A, 0x81, 0x83, 0x4D};
    for (int i = 0; i < 6; ++i) {
        c.ite_pwm_ctrl[i] = (s->alt6 ? kPwmAlt : kPwmDefault)[i];
        c.ite_pwm_ext[i] = kExt[i];
        c.ite_tach[i] = kTach[i];
        c.ite_tach_ext[i] = kTachExt[i];
    }
    if (id == 0x8733) {
        c.ite_pwm_ctrl[3] = c.ite_pwm_ctrl[4] = c.ite_pwm_ctrl[5] = 0;
    }
    if (s->alt6) {
        c.ite_tach[5] = 0x93;
        c.ite_tach_ext[5] = 0x94;
    }

    /* Etat d'origine */
    ite_bank0(io, c);
    c.ite_init_main = reg_r(io, c.base, 0x13);
    if (c.ite_has16) {
        uint8_t modes = reg_r(io, c.base, 0x0C);
        uint8_t alt = s->alt6 ? reg_r(io, c.base, 0x0B) : 0;
        if (c.nfans >= 4 && !(modes & (1u << 4))) c.ite_disabled |= (1u << 3);
        if (c.nfans >= 5 && !(modes & (1u << 5))) c.ite_disabled |= (1u << 4);
        if (c.nfans >= 6) {
            bool on = s->alt6 ? ((alt & (1u << 3)) != 0) : ((modes & (1u << 2)) != 0);
            if (!on) c.ite_disabled |= (1u << 5);
        }
    }
    for (int i = 0; i < c.ncontrols; ++i) {
        c.ite_init_pwm[i] = reg_r(io, c.base, c.ite_pwm_ctrl[i]);
        c.ite_init_ext[i] = c.ite_ext ? reg_r(io, c.base, c.ite_pwm_ext[i]) : 0;
    }
    {
        static const uint8_t kDump[] = {
            0x00, 0x02, 0x0B, 0x0C, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1E, 0x1F,
            0x63, 0x6B, 0x73, 0x7B, 0x7F, 0x92, 0xA3, 0xA7, 0xAB, 0xAF,
        };
        std::string line = "  regs:";
        char b[16];
        int col = 0;
        for (uint8_t r : kDump) {
            std::snprintf(b, sizeof(b), " %02X=%02X", r, reg_r(io, c.base, r));
            line += b;
            if (++col % 8 == 0) {
                log_line(log, line);
                line = "       ";
            }
        }
        if (col % 8) log_line(log, line);
    }
    out = c;
    return true;
}

/* ---------- Temperatures ---------- */

float nuv_temp(IoOps& io, const SioChip& c, uint16_t ireg, uint16_t hreg, uint8_t hbit) {
    uint8_t raw = nuv_r(io, c, ireg);
    if (raw == 0x00 || raw == 0x7F || raw == 0x80 || raw == 0xFF) return -1.0f;
    float v = static_cast<float>(static_cast<int8_t>(raw));
    if (hreg) v += 0.5f * static_cast<float>((nuv_r(io, c, hreg) >> hbit) & 1u);
    if (v < -20.0f || v > 125.0f) return -1.0f;
    return v;
}

struct TempDef {
    uint16_t ireg, hreg;
    uint8_t hbit;
    const char* name;
};

int nuv_temp_defs(const SioChip& c, TempDef* defs) {
    if (c.nuv_677x_layout) {
        defs[0] = {0x073, 0x074, 7, "CPUTIN"};
        defs[1] = {0x075, 0x076, 7, "AUXTIN"};
        defs[2] = {0x077, 0x078, 7, "SYSTIN"};
        return 3;
    }
    if (c.nuv_6779_layout) {
        defs[0] = {0x027, 0, 0, "PECI 0"};
        defs[1] = {0x073, 0x074, 7, "CPUTIN"};
        defs[2] = {0x075, 0x076, 7, "SYSTIN"};
        defs[3] = {0x077, 0x078, 7, "AUXTIN0"};
        defs[4] = {0x079, 0x07A, 7, "AUXTIN1"};
        defs[5] = {0x07B, 0x07C, 7, "AUXTIN2"};
        defs[6] = {0x150, 0x151, 7, "AUXTIN3"};
        return 7;
    }
    defs[0] = {0x073, 0x074, 7, "PECI 0"};
    defs[1] = {0x075, 0x076, 7, "CPUTIN"};
    defs[2] = {0x077, 0x078, 7, "SYSTIN"};
    defs[3] = {0x079, 0x07A, 7, "AUXTIN0"};
    defs[4] = {0x07B, 0x07C, 7, "AUXTIN1"};
    defs[5] = {0x07D, 0x07E, 7, "AUXTIN2"};
    defs[6] = {0x4A0, 0x49E, 6, "AUXTIN3"};
    int n = 7;
    if (c.nuv_aux4) {
        defs[7] = {0x027, 0, 0, "AUXTIN4"};
        n = 8;
    }
    return n;
}

} // namespace

/* ---------- API interne ---------- */

bool detect_superio(IoOps& io, std::vector<SioChip>& out, std::string& log) {
    static const uint8_t kPorts[2] = {0x2E, 0x4E};
    for (int slot = 0; slot < 2; ++slot) {
        uint8_t cfg = kPorts[slot];
        io.select_slot(slot);
        SioChip c;
        if (probe_nuv_fin(io, cfg, c, log) || probe_ite(io, cfg, c, log)) {
            char buf[128];
            std::snprintf(buf, sizeof(buf), "  detecte %s (config 0x%02X, base 0x%04X, rev 0x%02X)",
                          c.name.c_str(), cfg, c.base, c.revision);
            log_line(log, buf);
            out.push_back(c);
        }
    }
    return !out.empty();
}

bool sio_poll(IoOps& io, const SioChip& chip, int fan_base, int temp_base,
              std::vector<FanState>& fans, std::vector<TempState>& temps) {
    switch (chip.kind) {
    case SioChip::ITE: {
        ite_bank0(io, chip);
        uint8_t divreg = 0;
        bool need_div = !chip.ite_has16;
        if (need_div) divreg = reg_r(io, chip.base, 0x0B);
        for (int i = 0; i < chip.nfans; ++i) {
            FanState& f = fans[fan_base + i];
            if (chip.ite_has16) {
                if (i >= 3 && (chip.ite_disabled & (1u << i))) {
                    f.rpm = -1.0f;
                } else {
                    uint8_t lo = reg_r(io, chip.base, chip.ite_tach[i]);
                    uint8_t hi = reg_r(io, chip.base, chip.ite_tach_ext[i]);
                    uint16_t v = static_cast<uint16_t>((hi << 8) | lo);
                    f.rpm = (v > 0x3F) ? ((v < 0xFFFF) ? 675000.0f / static_cast<float>(v) : 0.0f) : -1.0f;
                }
            } else {
                int val = reg_r(io, chip.base, chip.ite_tach[i]);
                int div = 2;
                if (i < 2) div = 1 << ((divreg >> (3 * i)) & 0x07);
                if (val == 0) f.rpm = -1.0f;
                else if (val == 255) f.rpm = 0.0f;
                else f.rpm = 1350000.0f / (static_cast<float>(val) * static_cast<float>(div));
            }
            if (i < chip.ncontrols) {
                uint8_t ctl = reg_r(io, chip.base, chip.ite_pwm_ctrl[i]);
                if (ctl & 0x80) {
                    f.mode = FB_MODE_AUTO;
                    f.pwm = -1.0f;
                } else {
                    f.mode = FB_MODE_MANUAL;
                    if (chip.ite_ext) f.pwm = reg_r(io, chip.base, chip.ite_pwm_ext[i]) * (100.0f / 255.0f);
                    else f.pwm = (ctl & 0x7F) * (100.0f / 127.0f);
                }
            }
        }
        for (int i = 0; i < chip.ntemps; ++i) {
            int8_t v = static_cast<int8_t>(reg_r(io, chip.base, static_cast<uint8_t>(0x29 + i)));
            temps[temp_base + i].celsius = (v > 0 && v < 127) ? static_cast<float>(v) : -1.0f;
        }
        return true;
    }
    case SioChip::NUVOTON: {
        for (int i = 0; i < chip.nfans; ++i) {
            FanState& f = fans[fan_base + i];
            if (chip.nuv_direct) {
                uint8_t hi = nuv_r(io, chip, chip.nuv_rpm[i]);
                uint8_t lo = nuv_r(io, chip, static_cast<uint16_t>(chip.nuv_rpm[i] + 1));
                int v = (hi << 8) | lo;
                f.rpm = (v > chip.nuv_min_rpm) ? static_cast<float>(v) : 0.0f;
            } else {
                uint8_t hi = nuv_r(io, chip, chip.nuv_fancnt[i]);
                uint8_t lo = nuv_r(io, chip, static_cast<uint16_t>(chip.nuv_fancnt[i] + 1));
                int cnt = (hi << 5) | (lo & 0x1F);
                if (cnt < 0x1FFF) f.rpm = (cnt >= 0x15) ? 1350000.0f / static_cast<float>(cnt) : -1.0f;
                else f.rpm = 0.0f;
            }
            if (i < chip.ncontrols) {
                uint8_t mode = nuv_r(io, chip, chip.nuv_mode[i]);
                uint8_t out = nuv_r(io, chip, chip.nuv_pwm_out[i]);
                f.pwm = out * (100.0f / 255.0f);
                f.mode = (mode == 0) ? FB_MODE_MANUAL : FB_MODE_AUTO;
            }
        }
        TempDef defs[8];
        int n = nuv_temp_defs(chip, defs);
        for (int i = 0; i < chip.ntemps && i < n; ++i) {
            temps[temp_base + i].celsius = nuv_temp(io, chip, defs[i].ireg, defs[i].hreg, defs[i].hbit);
        }
        return true;
    }
    case SioChip::FINTEK: {
        static const uint8_t kTach[4] = {0xA0, 0xB0, 0xC0, 0xD0};
        static const uint8_t kPwm[4] = {0xA3, 0xB3, 0xC3, 0xD3};
        uint8_t enable = chip.fin_enable ? reg_r(io, chip.base, 0x96) : 0;
        for (int i = 0; i < chip.nfans; ++i) {
            FanState& f = fans[fan_base + i];
            int v = (reg_r(io, chip.base, kTach[i]) << 8) | reg_r(io, chip.base, static_cast<uint8_t>(kTach[i] + 1));
            if (v > 0) f.rpm = (v < 0x0FFF) ? 1500000.0f / static_cast<float>(v) : 0.0f;
            else f.rpm = -1.0f;
            if (i < chip.ncontrols) {
                uint8_t pwm = reg_r(io, chip.base, kPwm[i]);
                if (chip.fin_enable) {
                    bool manual = ((enable >> (2 * i)) & 3u) == 3u;
                    f.mode = manual ? FB_MODE_MANUAL : FB_MODE_AUTO;
                    f.pwm = manual ? pwm * (100.0f / 255.0f) : -1.0f;
                } else {
                    f.mode = FB_MODE_MANUAL;
                    f.pwm = pwm * (100.0f / 255.0f);
                }
            }
        }
        for (int i = 0; i < chip.ntemps; ++i) {
            int8_t v = static_cast<int8_t>(reg_r(io, chip.base, static_cast<uint8_t>(0x70 + 2 * (i + 1))));
            temps[temp_base + i].celsius = (v > 0 && v < 127) ? static_cast<float>(v) : -1.0f;
        }
        return true;
    }
    }
    return false;
}

bool sio_set_pwm(IoOps& io, const SioChip& chip, FanState& f, float percent) {
    if (percent < 0.0f) percent = 0.0f;
    if (percent > 100.0f) percent = 100.0f;
    int ch = f.channel;
    if (ch < 0 || ch >= chip.ncontrols) return false;
    switch (chip.kind) {
    case SioChip::ITE: {
        ite_bank0(io, chip);
        if (ch < 3) {
            uint8_t bit = static_cast<uint8_t>(1u << ch);
            uint8_t main = reg_r(io, chip.base, 0x13);
            if (!(main & bit)) reg_w(io, chip.base, 0x13, static_cast<uint8_t>(main | bit));
        }
        uint8_t duty = static_cast<uint8_t>((percent * 2.55f) + 0.5f);
        if (chip.ite_ext) {
            uint8_t ctl = (chip.name == "IT8689E") ? 0x7F : static_cast<uint8_t>(chip.ite_init_pwm[ch] & 0x7F);
            /* Duty d'abord, puis passage en manuel : evite un cycle a 0 %. */
            reg_w(io, chip.base, chip.ite_pwm_ext[ch], duty);
            reg_w(io, chip.base, chip.ite_pwm_ctrl[ch], ctl);
        } else {
            reg_w(io, chip.base, chip.ite_pwm_ctrl[ch], static_cast<uint8_t>((duty >> 1) & 0x7F));
        }
        f.mode = FB_MODE_MANUAL;
        f.pwm = percent;
        f.pwm_set = percent;
        return true;
    }
    case SioChip::NUVOTON: {
        uint8_t duty = static_cast<uint8_t>((percent * 2.55f) + 0.5f);
        nuv_w(io, chip, chip.nuv_mode[ch], 0x00);
        nuv_w(io, chip, chip.nuv_pwm_cmd[ch], duty);
        f.mode = FB_MODE_MANUAL;
        f.pwm = percent;
        f.pwm_set = percent;
        return true;
    }
    case SioChip::FINTEK: {
        static const uint8_t kPwm[4] = {0xA3, 0xB3, 0xC3, 0xD3};
        uint8_t duty = static_cast<uint8_t>((percent * 2.55f) + 0.5f);
        if (chip.fin_enable) {
            uint8_t enable = reg_r(io, chip.base, 0x96);
            enable = static_cast<uint8_t>(enable | (3u << (2 * ch)));
            reg_w(io, chip.base, 0x96, enable);
        }
        reg_w(io, chip.base, kPwm[ch], duty);
        f.mode = FB_MODE_MANUAL;
        f.pwm = percent;
        f.pwm_set = percent;
        return true;
    }
    }
    return false;
}

bool sio_set_auto(IoOps& io, const SioChip& chip, FanState& f) {
    int ch = f.channel;
    if (ch < 0 || ch >= chip.ncontrols) return false;
    switch (chip.kind) {
    case SioChip::ITE: {
        ite_bank0(io, chip);
        reg_w(io, chip.base, chip.ite_pwm_ctrl[ch], chip.ite_init_pwm[ch]);
        if (chip.ite_ext) reg_w(io, chip.base, chip.ite_pwm_ext[ch], chip.ite_init_ext[ch]);
        if (ch < 3) {
            uint8_t bit = static_cast<uint8_t>(1u << ch);
            uint8_t main = reg_r(io, chip.base, 0x13);
            uint8_t want = static_cast<uint8_t>(chip.ite_init_main & bit);
            if ((main & bit) != want) reg_w(io, chip.base, 0x13, static_cast<uint8_t>((main & ~bit) | want));
        }
        f.mode = FB_MODE_AUTO;
        f.pwm = -1.0f;
        f.pwm_set = -1.0f;
        return true;
    }
    case SioChip::NUVOTON: {
        nuv_w(io, chip, chip.nuv_pwm_cmd[ch], chip.nuv_init_cmd[ch]);
        nuv_w(io, chip, chip.nuv_mode[ch], chip.nuv_init_mode[ch]);
        f.mode = (chip.nuv_init_mode[ch] == 0) ? FB_MODE_MANUAL : FB_MODE_AUTO;
        f.pwm = (f.mode == FB_MODE_MANUAL) ? chip.nuv_init_cmd[ch] * (100.0f / 255.0f) : -1.0f;
        f.pwm_set = -1.0f;
        return true;
    }
    case SioChip::FINTEK: {
        static const uint8_t kPwm[4] = {0xA3, 0xB3, 0xC3, 0xD3};
        if (chip.fin_enable) {
            uint8_t enable = reg_r(io, chip.base, 0x96);
            uint8_t mask = static_cast<uint8_t>(3u << (2 * ch));
            enable = static_cast<uint8_t>((enable & ~mask) | (chip.fin_init_enable & mask));
            reg_w(io, chip.base, 0x96, enable);
        }
        reg_w(io, chip.base, kPwm[ch], chip.fin_init_pwm[ch]);
        f.mode = FB_MODE_AUTO;
        f.pwm = -1.0f;
        f.pwm_set = -1.0f;
        return true;
    }
    }
    return false;
}

/* Expose les definitions de temperatures pour la construction des capteurs. */
int sio_temp_names(const SioChip& chip, std::string* names, int max_names) {
    int count = 0;
    auto push = [&](const char* n) {
        if (count < max_names) names[count] = n;
        ++count;
    };
    if (chip.kind == SioChip::ITE) {
        for (int i = 0; i < chip.ntemps; ++i) {
            char buf[32];
            std::snprintf(buf, sizeof(buf), "Temp %d", i + 1);
            push(buf);
        }
    } else if (chip.kind == SioChip::NUVOTON) {
        TempDef defs[8];
        int n = nuv_temp_defs(chip, defs);
        for (int i = 0; i < n && i < chip.ntemps; ++i) push(defs[i].name);
    } else {
        for (int i = 0; i < chip.ntemps; ++i) {
            char buf[32];
            std::snprintf(buf, sizeof(buf), "Temp %d", i + 1);
            push(buf);
        }
    }
    return count;
}

} // namespace fb
