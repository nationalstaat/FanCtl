//! Integration Windows : controle d'elevation, relance UAC, installation du pilote PawnIO.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr;

/// Installeur officiel PawnIO 2.2.0 (signe namazso.eu, SHA-256 1F519A22...3032), embarque dans l'exe.
const PAWNIO_SETUP: &[u8] = include_bytes!("../../drivers/PawnIO_setup.exe");

#[repr(C)]
struct TokenElevation {
    token_is_elevated: u32,
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
    fn GetTokenInformation(
        token: *mut c_void,
        class: u32,
        info: *mut c_void,
        len: u32,
        ret: *mut u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, len: u32) -> u32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: *mut c_void,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Vrai si le processus courant possede un jeton administrateur actif (UAC valide).
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: *mut c_void = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x0008, &mut token) == 0 {
            return false;
        }
        let mut elev = TokenElevation { token_is_elevated: 0 };
        let mut size = 0u32;
        let ok = GetTokenInformation(
            token,
            20, // TokenElevation
            &mut elev as *mut TokenElevation as *mut c_void,
            std::mem::size_of::<TokenElevation>() as u32,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && elev.token_is_elevated != 0
    }
}

pub fn exe_path() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    loop {
        let n = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n == 0 {
            return PathBuf::new();
        }
        if n < buf.len() - 1 {
            buf.truncate(n);
            return PathBuf::from(String::from_utf16_lossy(&buf));
        }
        buf.resize(buf.len() * 2, 0);
    }
}

/// Relance l'executable courant avec l'invite UAC (ShellExecuteW "runas").
pub fn relaunch_elevated() -> bool {
    let exe = exe_path();
    if exe.as_os_str().is_empty() {
        return false;
    }
    let file = wide(exe.as_os_str());
    let op = wide(OsStr::new("runas"));
    let dir = exe.parent().map(|p| wide(p.as_os_str()));
    let rc = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            dir.as_ref().map_or(ptr::null(), |d| d.as_ptr()),
            1, // SW_SHOWNORMAL
        )
    };
    rc > 32
}

/// Au demarrage : si le processus n'est pas eleve, se relance via UAC et quitte l'instance courante.
/// FANCTL_NO_ELEVATE=1 desactive cette relance (developpement / tests).
pub fn ensure_elevated() {
    if std::env::var_os("FANCTL_NO_ELEVATE").is_some() || is_elevated() {
        return;
    }
    if relaunch_elevated() {
        std::process::exit(0);
    }
}

/// Extrait l'installeur PawnIO embarque, l'execute en mode silencieux et le supprime.
pub fn install_pawnio() -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("PawnIO_setup_fanctl_{}.exe", std::process::id()));
    std::fs::write(&path, PAWNIO_SETUP).map_err(|e| format!("Écriture de l'installeur impossible : {e}"))?;
    let status = Command::new(&path).args(["-install", "-silent"]).status();
    let _ = std::fs::remove_file(&path);
    match status {
        Ok(s) if s.success() || s.code() == Some(3010) => Ok(()),
        Ok(s) => Err(format!("PawnIO Setup a échoué (code {:?})", s.code())),
        Err(e) => Err(format!("Lancement de PawnIO Setup impossible : {e}")),
    }
}

pub fn admin_label(elevated: bool) -> &'static str {
    if elevated {
        "Administrateur"
    } else {
        "Sans élévation"
    }
}

pub fn driver_label() -> &'static str {
    "Pilote"
}

pub fn readonly_hint() -> &'static str {
    "Ventilateur GPU piloté par le pilote graphique : lecture seule (RPM et PWM)."
}

pub fn msg_need_admin() -> &'static str {
    "Contrôle matériel inactif : relancez FanCtl en administrateur pour accéder aux ports d'E/S."
}

pub fn msg_need_driver() -> &'static str {
    "Pilote PawnIO absent. Installez-le pour activer le contrôle réel des ventilateurs."
}

pub fn msg_no_superio() -> &'static str {
    "Pilote chargé, mais aucun contrôleur Super I/O compatible détecté. Consultez le rapport."
}

pub fn msg_fallback() -> &'static str {
    "Contrôle matériel indisponible : mode simulation actif."
}

pub fn msg_unreachable() -> &'static str {
    "Pont matériel injoignable : vérifiez fanbridge.dll à côté de l'exécutable."
}

pub fn msg_empty_fans() -> &'static str {
    "Installez le pilote d'accès matériel ou consultez le rapport d'identification."
}
