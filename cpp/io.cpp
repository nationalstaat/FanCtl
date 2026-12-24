#include "fb_internal.hpp"
#include "pawnio_bins.hpp"

#include <windows.h>

#include <cstring>

namespace fb {
namespace {

/* ---------- PawnIO (pilote signe, compatible HVCI) ---------- */

constexpr DWORD kPawnDeviceType = 41394u << 16;
constexpr DWORD kIoctlLoadBinary = kPawnDeviceType | (0x821u << 2);
constexpr DWORD kIoctlExecuteFn = kPawnDeviceType | (0x841u << 2);
constexpr size_t kPawnFnNameLen = 32;
constexpr size_t kPawnMaxArgs = 8;

class PawnIo final : public IoOps {
public:
    bool load() {
        static const wchar_t* kPaths[] = {
            L"\\\\?\\GLOBALROOT\\Device\\PawnIO",
            L"\\\\.\\PawnIO",
        };
        for (const wchar_t* path : kPaths) {
            lpc_ = CreateFileW(path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                               OPEN_EXISTING, 0, nullptr);
            if (lpc_ != INVALID_HANDLE_VALUE) break;
            lpc_ = nullptr;
        }
        if (!lpc_) return false;
        if (!load_blob(lpc_, kPawnLpcIoBin, kPawnLpcIoBinSize)) {
            CloseHandle(lpc_);
            lpc_ = nullptr;
            return false;
        }
        /* Module MSR optionnel : sans lui, seules les temperatures CPU manquent. */
        msr_ = CreateFileW(kPaths[0], GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                           OPEN_EXISTING, 0, nullptr);
        if (msr_ == INVALID_HANDLE_VALUE) {
            msr_ = nullptr;
        } else if (!load_blob(msr_, kPawnIntelMsrBin, kPawnIntelMsrBinSize)) {
            CloseHandle(msr_);
            msr_ = nullptr;
        }
        return true;
    }

    ~PawnIo() override {
        if (msr_) CloseHandle(msr_);
        if (lpc_) CloseHandle(lpc_);
    }

    bool select_slot(int slot) override {
        uint64_t in[1] = {static_cast<uint64_t>(slot)};
        if (!exec(lpc_, "ioctl_select_slot", in, 1, nullptr, 0)) return false;
        slot_ = slot;
        cfg_port_ = (slot == 0) ? 0x2E : 0x4E;
        return true;
    }

    bool find_bars() override { return exec(lpc_, "ioctl_find_bars", nullptr, 0, nullptr, 0); }

    uint8_t inb(uint16_t port) override {
        uint64_t in[1] = {port};
        uint64_t out[1] = {0};
        if (!exec(lpc_, "ioctl_pio_inb", in, 1, out, 1)) return 0xFF;
        return static_cast<uint8_t>(out[0] & 0xFF);
    }

    void outb(uint16_t port, uint8_t value) override {
        uint64_t in[2] = {port, value};
        exec(lpc_, "ioctl_pio_outb", in, 2, nullptr, 0);
    }

    bool rdmsr(uint32_t index, uint32_t& eax, uint32_t& edx) override {
        if (!msr_) return false;
        uint64_t in[1] = {index};
        uint64_t out[1] = {0};
        if (!exec(msr_, "ioctl_read_msr", in, 1, out, 1)) return false;
        eax = static_cast<uint32_t>(out[0] & 0xFFFFFFFFu);
        edx = static_cast<uint32_t>(out[0] >> 32);
        return true;
    }

    const char* driver_name() const override { return "PawnIO"; }
    uint8_t backend_code() const override { return FB_BACKEND_PAWNIO; }

private:
    static bool load_blob(HANDLE h, const unsigned char* blob, size_t size) {
        DWORD read = 0;
        return DeviceIoControl(h, kIoctlLoadBinary, const_cast<unsigned char*>(blob), static_cast<DWORD>(size),
                               nullptr, 0, &read, nullptr) != FALSE;
    }

    static bool exec(HANDLE h, const char* fn, const uint64_t* in, size_t in_n, uint64_t* out, size_t out_n) {
        if (!h || in_n > kPawnMaxArgs) return false;
        unsigned char inbuf[kPawnFnNameLen + kPawnMaxArgs * sizeof(uint64_t)];
        std::memset(inbuf, 0, sizeof(inbuf));
        std::strncpy(reinterpret_cast<char*>(inbuf), fn, kPawnFnNameLen - 1);
        if (in_n) std::memcpy(inbuf + kPawnFnNameLen, in, in_n * sizeof(uint64_t));
        uint64_t outbuf[kPawnMaxArgs] = {};
        if (out_n > kPawnMaxArgs) return false;
        DWORD read = 0;
        const DWORD in_bytes = static_cast<DWORD>(kPawnFnNameLen + in_n * sizeof(uint64_t));
        const DWORD out_bytes = static_cast<DWORD>(out_n * sizeof(uint64_t));
        if (!DeviceIoControl(h, kIoctlExecuteFn, inbuf, in_bytes, out_n ? outbuf : nullptr, out_bytes, &read, nullptr)) {
            return false;
        }
        if (out && out_n) std::memcpy(out, outbuf, out_n * sizeof(uint64_t));
        return true;
    }

    HANDLE lpc_ = nullptr;
    HANDLE msr_ = nullptr;
    int slot_ = -1;
    uint16_t cfg_port_ = 0;
};

/* ---------- WinRing0 ---------- */

typedef BOOL(WINAPI* PfnInitializeOls)(void);
typedef VOID(WINAPI* PfnDeinitializeOls)(void);
typedef DWORD(WINAPI* PfnGetDllStatus)(void);
typedef BOOL(WINAPI* PfnIsInpOutDriverOpen)(void);
typedef BYTE(WINAPI* PfnReadIoPortByte)(WORD);
typedef VOID(WINAPI* PfnWriteIoPortByte)(WORD, BYTE);
typedef BOOL(WINAPI* PfnRdmsr)(DWORD, PDWORD, PDWORD);

class WinRing0Io final : public IoOps {
public:
    bool load() {
        h_ = LoadLibraryA("WinRing0x64.dll");
        if (!h_) return false;
        init_ = reinterpret_cast<PfnInitializeOls>(GetProcAddress(h_, "InitializeOls"));
        deinit_ = reinterpret_cast<PfnDeinitializeOls>(GetProcAddress(h_, "DeinitializeOls"));
        status_ = reinterpret_cast<PfnGetDllStatus>(GetProcAddress(h_, "GetDllStatus"));
        is_open_ = reinterpret_cast<PfnIsInpOutDriverOpen>(GetProcAddress(h_, "IsInpOutDriverOpen"));
        rd_ = reinterpret_cast<PfnReadIoPortByte>(GetProcAddress(h_, "ReadIoPortByte"));
        wr_ = reinterpret_cast<PfnWriteIoPortByte>(GetProcAddress(h_, "WriteIoPortByte"));
        rdmsr_ = reinterpret_cast<PfnRdmsr>(GetProcAddress(h_, "Rdmsr"));
        if (!init_ || !deinit_ || !rd_ || !wr_) {
            FreeLibrary(h_);
            h_ = nullptr;
            return false;
        }
        if (!init_()) {
            FreeLibrary(h_);
            h_ = nullptr;
            return false;
        }
        if (status_ && status_() != 0) {
            deinit_();
            FreeLibrary(h_);
            h_ = nullptr;
            return false;
        }
        if (is_open_ && !is_open_()) {
            deinit_();
            FreeLibrary(h_);
            h_ = nullptr;
            return false;
        }
        return true;
    }

    ~WinRing0Io() override {
        if (h_) {
            if (deinit_) deinit_();
            FreeLibrary(h_);
        }
    }

    uint8_t inb(uint16_t port) override { return static_cast<uint8_t>(rd_(port)); }
    void outb(uint16_t port, uint8_t value) override { wr_(port, value); }
    bool rdmsr(uint32_t index, uint32_t& eax, uint32_t& edx) override {
        if (!rdmsr_) return false;
        DWORD a = 0, d = 0;
        if (!rdmsr_(index, &a, &d)) return false;
        eax = a;
        edx = d;
        return true;
    }
    const char* driver_name() const override { return "WinRing0x64.dll"; }
    uint8_t backend_code() const override { return FB_BACKEND_WINRING0; }

private:
    HMODULE h_ = nullptr;
    PfnInitializeOls init_ = nullptr;
    PfnDeinitializeOls deinit_ = nullptr;
    PfnGetDllStatus status_ = nullptr;
    PfnIsInpOutDriverOpen is_open_ = nullptr;
    PfnReadIoPortByte rd_ = nullptr;
    PfnWriteIoPortByte wr_ = nullptr;
    PfnRdmsr rdmsr_ = nullptr;
};

/* ---------- InpOutx64 ---------- */

typedef BOOL(WINAPI* PfnInpOutOpen)(void);
typedef BYTE(WINAPI* PfnDlReadByte)(USHORT);
typedef VOID(WINAPI* PfnDlWriteByte)(USHORT, BYTE);
typedef short(WINAPI* PfnInp32)(short);
typedef void(WINAPI* PfnOut32)(short, short);

class InpOutIo final : public IoOps {
public:
    bool load() {
        h_ = LoadLibraryA("inpoutx64.dll");
        if (!h_) return false;
        is_open_ = reinterpret_cast<PfnInpOutOpen>(GetProcAddress(h_, "IsInpOutDriverOpen"));
        rd_ = reinterpret_cast<PfnDlReadByte>(GetProcAddress(h_, "DlPortReadPortUchar"));
        wr_ = reinterpret_cast<PfnDlWriteByte>(GetProcAddress(h_, "DlPortWritePortUchar"));
        if (!rd_ || !wr_) {
            rd_ = nullptr;
            wr_ = nullptr;
            inp32_ = reinterpret_cast<PfnInp32>(GetProcAddress(h_, "Inp32"));
            out32_ = reinterpret_cast<PfnOut32>(GetProcAddress(h_, "Out32"));
            if (!inp32_ || !out32_) {
                FreeLibrary(h_);
                h_ = nullptr;
                return false;
            }
        }
        if (!is_open_ || !is_open_()) {
            FreeLibrary(h_);
            h_ = nullptr;
            return false;
        }
        return true;
    }

    ~InpOutIo() override {
        if (h_) FreeLibrary(h_);
    }

    uint8_t inb(uint16_t port) override {
        if (rd_) return rd_(port);
        return static_cast<uint8_t>(inp32_(static_cast<short>(port)));
    }
    void outb(uint16_t port, uint8_t value) override {
        if (wr_) {
            wr_(port, value);
        } else {
            out32_(static_cast<short>(port), static_cast<short>(value));
        }
    }
    const char* driver_name() const override { return "inpoutx64.dll"; }
    uint8_t backend_code() const override { return FB_BACKEND_INPOUT; }

private:
    HMODULE h_ = nullptr;
    PfnInpOutOpen is_open_ = nullptr;
    PfnDlReadByte rd_ = nullptr;
    PfnDlWriteByte wr_ = nullptr;
    PfnInp32 inp32_ = nullptr;
    PfnOut32 out32_ = nullptr;
};

} // namespace

IoOps* create_io() {
    auto* p = new PawnIo();
    if (p->load()) return p;
    delete p;
    auto* w = new WinRing0Io();
    if (w->load()) return w;
    delete w;
    auto* i = new InpOutIo();
    if (i->load()) return i;
    delete i;
    return nullptr;
}

bool pawnio_installed() {
    wchar_t pf[MAX_PATH] = {};
    DWORD n = GetEnvironmentVariableW(L"ProgramW6432", pf, MAX_PATH);
    if (n == 0 || n >= MAX_PATH) n = GetEnvironmentVariableW(L"ProgramFiles", pf, MAX_PATH);
    if (n == 0 || n >= MAX_PATH) return false;
    std::wstring path(pf);
    path += L"\\PawnIO\\PawnIOLib.dll";
    return GetFileAttributesW(path.c_str()) != INVALID_FILE_ATTRIBUTES;
}

bool is_elevated() {
    HANDLE token = nullptr;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return false;
    TOKEN_ELEVATION elevation{};
    DWORD size = 0;
    bool ok = false;
    if (GetTokenInformation(token, TokenElevation, &elevation, sizeof(elevation), &size)) {
        ok = elevation.TokenIsElevated != 0;
    }
    CloseHandle(token);
    return ok;
}

} // namespace fb
