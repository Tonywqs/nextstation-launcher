//! 伴生玻璃窗口：垫在主窗口下面，用 host backdrop brush 模糊桌面壁纸。
//!
//! 模糊由 DWM 合成，不依赖窗口是否激活，所以失焦也不会退回纯色。
//! 正式方案只有这一种。历史上的 backdrop / blur / acrylic / system / hybrid
//! 五种实验模式已在 0.1.5 全部删除，理由与实测结论见 `docs/05-窗口与玻璃.md`。
//!
//! 三条不能破的规矩：
//! 1. 禁止 `SetWindowRgn`：GDI region 会让 DWM 退出 backdrop 采样，圆角一律交给 DWM 属性；
//! 2. 每次同步都要校验 z-order，伴生窗口必须紧贴主窗口下方；
//! 3. `SetWindowPos` 之后 `DwmFlush`，并关闭伴生窗口的 DWM 过渡，压掉唤起时的一帧错位。

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicPtr, Ordering};
use std::sync::mpsc;

use windows::core::{s, w, Interface, PCWSTR};
use windows_numerics::Vector2;
use windows::UI::Composition::{Compositor, ContainerVisual, SpriteVisual};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute, DWMWINDOWATTRIBUTE,
    DWMWA_USE_HOSTBACKDROPBRUSH,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible, PostMessageW, PostQuitMessage,
    RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, GWLP_USERDATA,
    GW_HWNDNEXT, MSG, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOZORDER, WINEVENT_OUTOFCONTEXT, WM_CLOSE,
    WM_DESTROY, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_TIMER, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

const WC_ACCENT_POLICY: i32 = 19;
const ACCENT_ENABLE_HOSTBACKDROP: i32 = 5;
const TIMER_SYNC: usize = 1;
const WM_BLUR_OPACITY: u32 = 0x8000 + 1; // WM_APP + 1
const DWMWA_WINDOW_CORNER_PREFERENCE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(33);
const DWMWA_TRANSITIONS_FORCEDISABLED: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(3);

#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: i32,
    gradient_color: u32,
    animation_id: i32,
}

#[repr(C)]
struct WindowCompositionAttributeData {
    attribute: i32,
    data: *mut c_void,
    size_of_data: usize,
}

struct Glass {
    own: HWND,
    main: HWND,
    placed: bool,
    was_visible: bool,
    applied_opacity: u32,
    visual: Option<SpriteVisual>,
    _root: Option<ContainerVisual>,
    _dispatcher: Option<windows::System::DispatcherQueueController>,
    _compositor: Option<Compositor>,
    _target: Option<windows::UI::Composition::Desktop::DesktopWindowTarget>,
}

static GLASS: AtomicPtr<Glass> = AtomicPtr::new(std::ptr::null_mut());
static COMPANION: AtomicIsize = AtomicIsize::new(0);
static BLUR_OPACITY_MILLI: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(1000);

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let ptr = GLASS.load(Ordering::Relaxed);
    if ptr.is_null() {
        return;
    }
    let glass = &mut *ptr;
    if hwnd != glass.main {
        return;
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE {
        sync(glass);
    } else if event == EVENT_SYSTEM_FOREGROUND {
        // 主窗口回到前台时重排一次 z-order：从底层唤起时它可能已经被压到别的窗口下面。
        place_below(glass);
        sync(glass);
    }
}

/// 把伴生窗口贴到主窗口正下方，尺寸对齐客户区；返回前 `DwmFlush` 把合成结果刷出去。
fn place_below(glass: &mut Glass) {
    unsafe {
        let mut rect = RECT::default();
        if GetClientRect(glass.main, &mut rect).is_err() {
            return;
        }
        let mut origin = POINT { x: 0, y: 0 };
        let _ = ClientToScreen(glass.main, &mut origin);
        let _ = SetWindowPos(
            glass.own,
            Some(glass.main),
            origin.x,
            origin.y,
            (rect.right - rect.left).max(1),
            (rect.bottom - rect.top).max(1),
            windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                | windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW,
        );
        // 让 DWM 在返回前把这次 z-order 变更合成完，减少从底层唤起时的一帧错位。
        let _ = DwmFlush();
        glass.placed = true;
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => LRESULT(-1),
        WM_MOUSEACTIVATE => LRESULT(3),
        WM_BLUR_OPACITY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Glass;
            if let Some(glass) = ptr.as_mut() {
                apply_opacity(glass);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SYNC {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Glass;
                if let Some(glass) = ptr.as_mut() {
                    sync(glass);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn sync(glass: &mut Glass) {
    unsafe {
        // 最小化或窗口本身不可见时隐藏伴生窗口；下次回到可见要重挂画刷。
        if IsIconic(glass.main).as_bool() || !IsWindowVisible(glass.main).as_bool() {
            let _ = ShowWindow(glass.own, SW_HIDE);
            glass.was_visible = false;
            return;
        }

        let mut rect = RECT::default();
        if GetClientRect(glass.main, &mut rect).is_err() {
            return;
        }
        let mut origin = POINT { x: 0, y: 0 };
        let _ = ClientToScreen(glass.main, &mut origin);
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);

        if !glass.placed {
            place_below(glass);
        }
        if !glass.was_visible {
            // 最小化期间 DWM 可能丢掉画刷，回来时重挂一次，避免整窗全透明。
            rearm_host_backdrop(glass);
        }
        let _ = SetWindowPos(
            glass.own,
            None,
            origin.x,
            origin.y,
            w,
            h,
            SWP_NOZORDER
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                | windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW,
        );
        glass.was_visible = true;

        // 每次同步都校验 z-order：伴生窗口必须紧贴主窗口下方。
        let next = GetWindow(glass.main, GW_HWNDNEXT).ok();
        if next != Some(glass.own) {
            place_below(glass);
        }

        if let Some(visual) = &glass.visual {
            let _ = visual.SetSize(Vector2 {
                X: w as f32,
                Y: h as f32,
            });
        }
        apply_opacity(glass);
    }
}

fn create_companion(main: HWND) -> Result<Glass, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let instance = GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?;
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("NextStation_Launcher"),
            ..Default::default()
        };
        RegisterClassW(&class);

        let own = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            w!("NextStation_Launcher"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        )
        .map_err(|e| e.to_string())?;

        // 圆角交给 DWM，不要用 SetWindowRgn：GDI region 会让 DWM 退出 backdrop 采样。
        let round: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            own,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        // 关闭 DWM 过渡：从底层唤起时少一帧错位。
        let no_transition: i32 = 1;
        let _ = DwmSetWindowAttribute(
            own,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &no_transition as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(own, &margins);

        // host backdrop：DWM 属性 + accent policy，两步都要。
        apply_host_accent(own);

        let dq_options = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        };
        let dispatcher = CreateDispatcherQueueController(dq_options).map_err(|e| e.to_string())?;

        let compositor = Compositor::new().map_err(|e| e.to_string())?;
        let interop: ICompositorDesktopInterop = compositor.cast().map_err(|e| e.to_string())?;
        let target = interop
            .CreateDesktopWindowTarget(own, false)
            .map_err(|e| e.to_string())?;
        let root = compositor.CreateContainerVisual().map_err(|e| e.to_string())?;
        target.SetRoot(&root).map_err(|e| e.to_string())?;
        let brush = compositor
            .CreateHostBackdropBrush()
            .map_err(|e| e.to_string())?;
        let visual = compositor.CreateSpriteVisual().map_err(|e| e.to_string())?;
        visual.SetBrush(&brush).map_err(|e| e.to_string())?;
        root.Children()
            .map_err(|e| e.to_string())?
            .InsertAtTop(&visual)
            .map_err(|e| e.to_string())?;

        Ok(Glass {
            own,
            main,
            placed: false,
            was_visible: false,
            applied_opacity: 0,
            visual: Some(visual),
            _root: Some(root),
            _dispatcher: Some(dispatcher),
            _compositor: Some(compositor),
            _target: Some(target),
        })
    }
}

/// 启用伴生玻璃。失败时退回系统 Acrylic：能糊窗口，但失焦会变实色，属已知降级。
pub fn apply(win: &tauri::WebviewWindow, main: isize, transparency: u8) -> Result<(), String> {
    match start(main) {
        Ok(()) => Ok(()),
        Err(error) => {
            let alpha = crate::config::backdrop_alpha(transparency);
            let _ = window_vibrancy::apply_acrylic(win, Some((10, 16, 15, alpha)));
            Err(format!("伴生玻璃窗口创建失败，已回退 Acrylic：{error}"))
        }
    }
}

/// 启动伴生玻璃窗口线程；返回前确保已创建成功。
pub fn start(main: isize) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let mut glass = match create_companion(HWND(main as *mut c_void)) {
            Ok(g) => {
                let _ = tx.send(Ok(()));
                g
            }
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        };

        unsafe {
            SetWindowLongPtrW(glass.own, GWLP_USERDATA, &mut glass as *mut Glass as isize);
            GLASS.store(&mut glass as *mut Glass, Ordering::Relaxed);
            COMPANION.store(glass.own.0 as isize, Ordering::Relaxed);
            let _hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(win_event),
                std::process::id(),
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            sync(&mut glass);
            let _ = ShowWindow(glass.own, SW_SHOWNOACTIVATE);
            SetTimer(Some(glass.own), TIMER_SYNC, 120, None);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            GLASS.store(std::ptr::null_mut(), Ordering::Relaxed);
            COMPANION.store(0, Ordering::Relaxed);
        }
    });

    rx.recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|_| "glass companion timeout".to_string())?
}

unsafe fn apply_host_accent(hwnd: HWND) {
    let on: i32 = 1;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_HOSTBACKDROPBRUSH,
        &on as *const i32 as *const c_void,
        std::mem::size_of::<i32>() as u32,
    );
    let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
        return;
    };
    let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
        return;
    };
    let set_accent: unsafe extern "system" fn(HWND, *mut WindowCompositionAttributeData) -> i32 =
        std::mem::transmute(proc);
    let mut policy = AccentPolicy {
        state: ACCENT_ENABLE_HOSTBACKDROP,
        flags: 0,
        gradient_color: 0,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttributeData {
        attribute: WC_ACCENT_POLICY,
        data: &mut policy as *mut AccentPolicy as *mut c_void,
        size_of_data: std::mem::size_of::<AccentPolicy>(),
    };
    let _ = set_accent(hwnd, &mut data);
}

/// 从「不可见」回到「可见」时重挂一次 host backdrop，避免 DWM 丢掉画刷后一直透明。
unsafe fn rearm_host_backdrop(glass: &mut Glass) {
    apply_host_accent(glass.own);
    if let (Some(comp), Some(visual)) = (&glass._compositor, &glass.visual) {
        if let Ok(brush) = comp.CreateHostBackdropBrush() {
            let _ = visual.SetBrush(&brush);
        }
    }
}

fn apply_opacity(glass: &mut Glass) {
    let want = BLUR_OPACITY_MILLI.load(Ordering::Relaxed);
    if glass.applied_opacity == want {
        return;
    }
    if let Some(visual) = &glass.visual {
        if let Ok(v) = visual.cast::<windows::UI::Composition::Visual>() {
            let _ = v.SetOpacity(want as f32 / 1000.0);
        }
    }
    glass.applied_opacity = want;
}

/// 模糊层不透明度（0–1）。立即 PostMessage 给伴生线程应用，不等定时器。
pub fn set_blur_opacity(value: f32) {
    let milli = (value.clamp(0.0, 1.0) * 1000.0).round() as u32;
    BLUR_OPACITY_MILLI.store(milli, Ordering::Relaxed);
    let h = COMPANION.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(h as *mut c_void)),
                WM_BLUR_OPACITY,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}
