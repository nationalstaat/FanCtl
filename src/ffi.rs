//! Declarations FFI et enveloppe sure autour de fanbridge.dll (ABI C, structures POD).
//! Sous Linux, le meme pont `Bridge` est expose par le module `hwmon` (sysfs + simulation).

#![allow(dead_code)]

use std::sync::Arc;

pub const FB_API_VERSION: u32 = 4;
pub const FB_MAX_FANS: usize = 16;
pub const FB_MAX_TEMPS: usize = 24;
pub const FB_MAX_CHIPS: usize = 4;
pub const FB_NAME_LEN: usize = 48;
pub const FB_REPORT_LEN: usize = 4096;

pub const FB_BACKEND_SIM: u8 = 0;
pub const FB_BACKEND_WINRING0: u8 = 1;
pub const FB_BACKEND_INPOUT: u8 = 2;
pub const FB_BACKEND_PAWNIO: u8 = 3;
pub const FB_BACKEND_HWMON: u8 = 4;

pub const FB_STATUS_OK: i32 = 0;
pub const FB_STATUS_NEED_ADMIN: i32 = 1;
pub const FB_STATUS_NEED_DRIVER: i32 = 2;
pub const FB_STATUS_NO_SUPERIO: i32 = 3;
pub const FB_STATUS_NOT_INIT: i32 = 4;

pub const FB_CAP_CONTROL: u32 = 1;
pub const FB_CAP_RPM: u32 = 2;
pub const FB_CAP_READONLY: u32 = 4;

pub const FB_MODE_AUTO: u8 = 0;
pub const FB_MODE_MANUAL: u8 = 1;

pub const FB_TEMP_CPU: u8 = 0;
pub const FB_TEMP_GPU: u8 = 1;
pub const FB_TEMP_BOARD: u8 = 2;

/// Copie d'un instantane materiel deja decode.
#[derive(Clone)]
pub struct RawSnapshot {
    pub backend: u8,
    pub admin: bool,
    pub poll_us: u32,
    pub chips: Vec<RawChip>,
    pub fans: Vec<RawFan>,
    pub temps: Vec<RawTemp>,
}

#[derive(Clone)]
pub struct RawChip {
    pub index: i32,
    pub name: String,
    pub driver: String,
}

#[derive(Clone)]
pub struct RawFan {
    pub id: i32,
    pub chip_index: i32,
    pub capabilities: u32,
    pub rpm: f32,
    pub pwm: f32,
    pub pwm_set: f32,
    pub mode: u8,
    pub name: String,
}

#[derive(Clone)]
pub struct RawTemp {
    pub id: i32,
    pub chip_index: i32,
    pub celsius: f32,
    pub kind: u8,
    pub name: String,
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::ffi::{c_char, c_uint};

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct FbFan {
        pub id: i32,
        pub chip_index: i32,
        pub channel: i32,
        pub capabilities: u32,
        pub rpm: f32,
        pub pwm: f32,
        pub pwm_set: f32,
        pub mode: u8,
        pub reserved: [u8; 3],
        pub name: [c_char; FB_NAME_LEN],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct FbTemp {
        pub id: i32,
        pub chip_index: i32,
        pub celsius: f32,
        pub kind: u8,
        pub reserved: [u8; 3],
        pub name: [c_char; FB_NAME_LEN],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct FbChip {
        pub index: i32,
        pub flags: u32,
        pub fan_count: i32,
        pub temp_count: i32,
        pub name: [c_char; FB_NAME_LEN],
        pub driver: [c_char; FB_NAME_LEN],
    }

    #[repr(C)]
    pub struct FbSnapshot {
        pub api_version: u32,
        pub backend: u8,
        pub admin: u8,
        pub reserved0: u16,
        pub chip_count: i32,
        pub fan_count: i32,
        pub temp_count: i32,
        pub poll_us: u32,
        pub reserved1: u32,
        pub chips: [FbChip; FB_MAX_CHIPS],
        pub fans: [FbFan; FB_MAX_FANS],
        pub temps: [FbTemp; FB_MAX_TEMPS],
    }

    impl Default for FbSnapshot {
        fn default() -> Self {
            // Toute la structure est en entiers/flottants : zero est une valeur valide.
            unsafe { std::mem::zeroed() }
        }
    }

    extern "C" {
        fn fb_api_version() -> c_uint;
        fn fb_init() -> i32;
        fn fb_shutdown();
        fn fb_poll(out: *mut FbSnapshot) -> i32;
        fn fb_set_pwm(fan_id: i32, percent: f32) -> i32;
        fn fb_set_auto(fan_id: i32) -> i32;
        fn fb_identify(buffer: *mut c_char, length: i32) -> i32;
        fn fb_status() -> i32;
    }

    fn cstr_to_string(raw: &[c_char]) -> String {
        let bytes: Vec<u8> = raw
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Poignee sans etat : le pont C++ serialise lui-meme les acces.
    #[derive(Clone, Copy)]
    pub struct Bridge;

    impl Bridge {
        pub fn version() -> u32 {
            unsafe { fb_api_version() }
        }

        pub fn init() -> u8 {
            unsafe { fb_init() as u8 }
        }

        pub fn status() -> i32 {
            unsafe { fb_status() }
        }

        pub fn shutdown(&self) {
            unsafe { fb_shutdown() }
        }

        pub fn poll(&self) -> Option<RawSnapshot> {
            let mut snap = FbSnapshot::default();
            let rc = unsafe { fb_poll(&mut snap) };
            if rc != 0 {
                return None;
            }
            let mut chips = Vec::with_capacity(snap.chip_count.clamp(0, FB_MAX_CHIPS as i32) as usize);
            for c in snap.chips.iter().take(snap.chip_count.clamp(0, FB_MAX_CHIPS as i32) as usize) {
                chips.push(RawChip {
                    index: c.index,
                    name: cstr_to_string(&c.name),
                    driver: cstr_to_string(&c.driver),
                });
            }
            let mut fans = Vec::with_capacity(snap.fan_count.clamp(0, FB_MAX_FANS as i32) as usize);
            for f in snap.fans.iter().take(snap.fan_count.clamp(0, FB_MAX_FANS as i32) as usize) {
                fans.push(RawFan {
                    id: f.id,
                    chip_index: f.chip_index,
                    capabilities: f.capabilities,
                    rpm: f.rpm,
                    pwm: f.pwm,
                    pwm_set: f.pwm_set,
                    mode: f.mode,
                    name: cstr_to_string(&f.name),
                });
            }
            let mut temps = Vec::with_capacity(snap.temp_count.clamp(0, FB_MAX_TEMPS as i32) as usize);
            for t in snap.temps.iter().take(snap.temp_count.clamp(0, FB_MAX_TEMPS as i32) as usize) {
                temps.push(RawTemp {
                    id: t.id,
                    chip_index: t.chip_index,
                    celsius: t.celsius,
                    kind: t.kind,
                    name: cstr_to_string(&t.name),
                });
            }
            Some(RawSnapshot {
                backend: snap.backend,
                admin: snap.admin != 0,
                poll_us: snap.poll_us,
                chips,
                fans,
                temps,
            })
        }

        /// Ecriture immediate du duty (aucune file d'attente).
        pub fn set_pwm(&self, fan_id: i32, percent: f32) -> i32 {
            unsafe { fb_set_pwm(fan_id, percent) }
        }

        pub fn set_auto(&self, fan_id: i32) -> i32 {
            unsafe { fb_set_auto(fan_id) }
        }

        pub fn identify(&self) -> String {
            let needed = unsafe { fb_identify(std::ptr::null_mut(), 0) };
            let cap = (needed.max(1) as usize).clamp(256, 1 << 20);
            let mut buf = vec![0u8; cap];
            let n = unsafe { fb_identify(buf.as_mut_ptr() as *mut c_char, buf.len() as i32) };
            if n <= 0 {
                return String::new();
            }
            let n = (n as usize).min(buf.len().saturating_sub(1));
            String::from_utf8_lossy(&buf[..n]).into_owned()
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::Bridge;

#[cfg(target_os = "linux")]
#[path = "hwmon.rs"]
mod hwmon;

#[cfg(target_os = "linux")]
pub use self::hwmon::Bridge;

/// Petit utilitaire pour partager un pont entre threads sans ref-counting inutile.
pub fn bridge_arc() -> Arc<Bridge> {
    Arc::new(Bridge)
}
