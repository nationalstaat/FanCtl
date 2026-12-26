//! Native notification icon. All window callbacks run on eframe's UI thread.
use crate::{config::Mode, engine::Engine};
use egui::{Context, ViewportCommand as Cmd};
use std::{cell::RefCell, ptr::{null, null_mut}};
use windows_sys::{core::w, Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*}}};

const CALLBACK: u32 = WM_APP + 37;
const OPEN: usize = 1;
const QUIT: usize = 2;
const AUTO: usize = 3;

struct State {
    ctx: Context,
    pending: Vec<usize>,
    restart: u32,
    gpu: bool,
}
thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

unsafe fn icon(hwnd: HWND, op: u32) -> bool {
    let mut data = NOTIFYICONDATAW::default();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = CALLBACK;
    data.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
    if data.hIcon.is_null() {
        data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    }
    for (dst, src) in data.szTip.iter_mut().zip("FanCtl".encode_utf16()) {
        *dst = src;
    }
    Shell_NotifyIconW(op, &data) != 0
}

unsafe fn popup(hwnd: HWND) -> usize {
    let menu = CreatePopupMenu();
    if menu.is_null() { return 0; }
    AppendMenuW(menu, MF_STRING, OPEN, w!("Ouvrir FanCtl"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    if STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.gpu)) {
        AppendMenuW(menu, MF_DISABLED, 0, w!("Tous les ventilateurs GPU"));
        AppendMenuW(menu, MF_STRING, AUTO, w!("Automatique"));
        for pct in [40, 50, 60, 70, 80, 90, 100] {
            let label: Vec<_> = format!("{pct} %\0").encode_utf16().collect();
            AppendMenuW(menu, MF_STRING, pct, label.as_ptr());
        }
    } else {
        AppendMenuW(menu, MF_DISABLED, 0, w!("Commande GPU indisponible"));
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, QUIT, w!("Quitter FanCtl"));
    let mut pos = POINT::default();
    GetCursorPos(&mut pos);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pos.x, pos.y, 0, hwnd, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    id as usize
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let action = if msg == CALLBACK {
        match lp as u32 {
            WM_LBUTTONUP => OPEN,
            WM_RBUTTONUP => popup(hwnd),
            _ => 0,
        }
    } else if msg != 0 && STATE.with_borrow(|s| s.as_ref().is_some_and(|s| msg == s.restart)) {
        if icon(hwnd, NIM_ADD) { 0 } else { OPEN }
    } else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    if action != 0 {
        STATE.with_borrow_mut(|state| {
            if let Some(s) = state {
                s.pending.push(action);
                s.ctx.request_repaint();
            }
        });
    }
    0
}

pub struct Tray {
    hwnd: HWND,
    pub quitting: bool,
}

impl Tray {
    pub fn new(ctx: &Context) -> Option<Self> {
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: w!("FanCtlNotify"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class.lpszClassName, w!("FanCtl Tray"),
                WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), class.hInstance, null());
            if hwnd.is_null() { return None; }
            if !icon(hwnd, NIM_ADD) {
                DestroyWindow(hwnd);
                return None;
            }
            STATE.replace(Some(State { ctx: ctx.clone(), pending: vec![], gpu: false,
                restart: RegisterWindowMessageW(w!("TaskbarCreated")) }));
            Some(Self { hwnd, quitting: false })
        }
    }

    pub fn logic(&mut self, ctx: &Context, engine: &Engine) {
        let view = engine.view();
        let fans = || view.fans.iter().filter(|f| f.gpu && f.controllable);
        let actions = STATE.with_borrow_mut(|s| {
            let s = s.as_mut().unwrap();
            s.gpu = fans().next().is_some();
            std::mem::take(&mut s.pending)
        });
        if !self.quitting && ctx.input(|i| i.viewport().close_requested())
            && unsafe { icon(self.hwnd, NIM_MODIFY) || icon(self.hwnd, NIM_ADD) } {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            ctx.send_viewport_cmd(Cmd::Visible(false));
        }
        for action in actions {
            match action {
                QUIT => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(Cmd::Close);
                    break;
                }
                OPEN => Self::open(ctx),
                _ => {
                    for f in fans() {
                        if action == AUTO { engine.set_mode(f.id, Mode::Auto); }
                        else { engine.set_manual(f.id, action as f32); }
                    }
                    if engine.view().fans.iter().any(|f| f.gpu && f.error.is_some()) {
                        Self::open(ctx);
                    }
                }
            }
        }
    }

    fn open(ctx: &Context) {
        ctx.send_viewport_cmd(Cmd::Visible(true));
        ctx.send_viewport_cmd(Cmd::Minimized(false));
        ctx.send_viewport_cmd(Cmd::Focus);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        STATE.replace(None);
        unsafe {
            icon(self.hwnd, NIM_DELETE);
            DestroyWindow(self.hwnd);
        }
    }
}
