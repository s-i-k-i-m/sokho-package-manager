#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win_gui {
    use sokho_core::{
        AnyInstall, InstalledPackage, PackageManifest, Scope, SearchHit, SearchOrigin, SokhoEngine,
        SourceMode,
    };
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const WS_GROUP: u32 = 0x0002_0000;
    const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

    const BS_PUSHBUTTON: u32 = 0x0000_0000;
    const BS_DEFPUSHBUTTON: u32 = 0x0000_0001;
    const BS_AUTORADIOBUTTON: u32 = 0x0000_0009;
    const ES_AUTOHSCROLL: u32 = 0x0080;
    const ES_READONLY: u32 = 0x0800;
    const CBS_DROPDOWNLIST: u32 = 0x0003;
    const WS_VSCROLL: u32 = 0x0020_0000;
    const SS_LEFT: u32 = 0x0000_0000;
    const SS_CENTERIMAGE: u32 = 0x0000_0200;
    const SS_PATHELLIPSIS: u32 = 0x0000_8000;

    const LVS_REPORT: u32 = 0x0001;
    const LVS_SINGLESEL: u32 = 0x0004;
    const LVS_SHOWSELALWAYS: u32 = 0x0008;
    const LVS_EX_FULLROWSELECT: usize = 0x0020;
    const LVS_EX_GRIDLINES: usize = 0x0001;
    const LVS_EX_DOUBLEBUFFER: usize = 0x0001_0000;

    const WM_CREATE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_SIZE: u32 = 0x0005;
    const WM_GETMINMAXINFO: u32 = 0x0024;
    const WM_SETFONT: u32 = 0x0030;
    const WM_NOTIFY: u32 = 0x004E;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_COMMAND: u32 = 0x0111;
    const WM_CTLCOLORSTATIC: u32 = 0x0138;
    const WM_APP_JOB_DONE: u32 = 0x8001;
    const VK_RETURN: usize = 0x0D;

    const CB_ADDSTRING: u32 = 0x0143;
    const CB_GETCURSEL: u32 = 0x0147;
    const CB_SETCURSEL: u32 = 0x014E;

    const BM_SETCHECK: u32 = 0x00F1;
    const BST_CHECKED: usize = 1;
    const BN_CLICKED: u16 = 0;
    const EN_CHANGE: u16 = 0x0300;
    const SW_SHOW: i32 = 5;
    const SW_HIDE: i32 = 0;

    const LVM_DELETEALLITEMS: u32 = 0x1009;
    const LVM_GETNEXTITEM: u32 = 0x100C;
    const LVM_SETCOLUMNWIDTH: u32 = 0x101E;
    const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = 0x1036;
    const LVM_INSERTITEMW: u32 = 0x104D;
    const LVM_INSERTCOLUMNW: u32 = 0x1061;
    const LVM_SETITEMTEXTW: u32 = 0x1074;
    const LVNI_SELECTED: usize = 0x0002;
    const LVCF_FMT: u32 = 0x0001;
    const LVCF_WIDTH: u32 = 0x0002;
    const LVCF_TEXT: u32 = 0x0004;
    const LVCF_SUBITEM: u32 = 0x0008;
    const LVCFMT_LEFT: i32 = 0;
    const LVIF_TEXT: u32 = 0x0001;

    const NM_DBLCLK: u32 = 0u32.wrapping_sub(3);
    const GWLP_USERDATA: i32 = -21;
    const COLOR_BTNFACE: i32 = 15;
    const TRANSPARENT: i32 = 1;
    const DEFAULT_CHARSET: u32 = 1;
    const CLEARTYPE_QUALITY: u32 = 5;
    const FW_NORMAL: i32 = 400;
    const FW_SEMIBOLD: i32 = 600;
    const CW_USEDEFAULT: i32 = -2147483648;
    const IDC_ARROW: usize = 32512;

    const ICC_LISTVIEW_CLASSES: u32 = 0x0000_0001;
    const ICC_STANDARD_CLASSES: u32 = 0x0000_4000;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

    const ID_SCOPE_USER: i32 = 101;
    const ID_SCOPE_MACHINE: i32 = 102;
    const ID_MODE_REGISTRY: i32 = 103;
    const ID_MODE_LOCAL: i32 = 104;
    const ID_BTN_REFRESH: i32 = 105;
    const ID_EDIT_SHIMS: i32 = 106;
    const ID_LBL_PATH_STATUS: i32 = 107;
    const ID_BTN_ADD_PATH: i32 = 108;
    const ID_EDIT_ANY: i32 = 109;
    const ID_BTN_BROWSE_ANY: i32 = 110;
    const ID_BTN_INSTALL_ANY: i32 = 111;
    const ID_LBL_SEARCH: i32 = 112;
    const ID_EDIT_SEARCH: i32 = 113;
    const ID_BTN_CLEAR_SEARCH: i32 = 114;
    const ID_BTN_INSTALL_REG: i32 = 115;
    const ID_LV_REGISTRY: i32 = 116;
    const ID_CMB_SEARCH_SCOPE: i32 = 126;
    const ID_BTN_SEARCH_ALL: i32 = 127;
    const ID_LBL_LOCAL: i32 = 117;
    const ID_EDIT_LOCAL: i32 = 118;
    const ID_BTN_BROWSE_LOCAL: i32 = 119;
    const ID_BTN_INSTALL_LOCAL: i32 = 120;
    const ID_LBL_LOCAL_HINT: i32 = 121;
    const ID_LBL_INSTALLED: i32 = 122;
    const ID_BTN_UNINSTALL: i32 = 123;
    const ID_LV_INSTALLED: i32 = 124;
    const ID_LBL_STATUS: i32 = 125;

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MinMaxInfo {
        pt_reserved: Point,
        pt_max_size: Point,
        pt_max_position: Point,
        pt_min_track_size: Point,
        pt_max_track_size: Point,
    }

    #[repr(C)]
    struct InitCommonControlsEx {
        dw_size: u32,
        dw_icc: u32,
    }

    #[repr(C)]
    struct LvColumnW {
        mask: u32,
        fmt: i32,
        cx: i32,
        psz_text: *mut u16,
        cch_text_max: i32,
        i_sub_item: i32,
        i_image: i32,
        i_order: i32,
    }

    #[repr(C)]
    struct LvItemW {
        mask: u32,
        i_item: i32,
        i_sub_item: i32,
        state: u32,
        state_mask: u32,
        psz_text: *mut u16,
        cch_text_max: i32,
        i_image: i32,
        l_param: isize,
    }

    #[repr(C)]
    struct NmHdr {
        hwnd_from: isize,
        id_from: usize,
        code: u32,
    }

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[repr(C)]
    struct ActCtxW {
        cb_size: u32,
        dw_flags: u32,
        lp_source: *const u16,
        w_processor_architecture: u16,
        w_lang_id: u16,
        lp_assembly_directory: *const u16,
        lp_resource_name: *const u16,
        lp_application_name: *const u16,
        h_module: isize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        fn GetModuleHandleA(lp_module_name: *const u8) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
        fn CreateActCtxW(p_act_ctx: *const ActCtxW) -> isize;
        fn ActivateActCtx(h_act_ctx: isize, lp_cookie: *mut usize) -> i32;
        fn DeactivateActCtx(dw_flags: u32, ul_cookie: usize) -> i32;
        fn ReleaseActCtx(h_act_ctx: isize);
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: isize,
            h_menu: isize,
            h_instance: isize,
            lp_param: *mut c_void,
        ) -> isize;
        fn ShowWindow(h_wnd: isize, n_cmd_show: i32) -> i32;
        fn UpdateWindow(h_wnd: isize) -> i32;
        fn DestroyWindow(h_wnd: isize) -> i32;
        fn PostQuitMessage(n_exit_code: i32);
        fn DefWindowProcW(h_wnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(
            lp_msg: *mut Msg,
            h_wnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn IsDialogMessageW(h_dlg: isize, lp_msg: *const Msg) -> i32;
        fn PostMessageW(h_wnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn SendMessageW(h_wnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn MoveWindow(
            h_wnd: isize,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            b_repaint: i32,
        ) -> i32;
        fn GetClientRect(h_wnd: isize, lp_rect: *mut Rect) -> i32;
        fn EnableWindow(h_wnd: isize, b_enable: i32) -> i32;
        fn SetWindowTextW(h_wnd: isize, lp_string: *const u16) -> i32;
        fn GetWindowTextLengthW(h_wnd: isize) -> i32;
        fn GetWindowTextW(h_wnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn SetWindowLongPtrW(h_wnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn GetWindowLongPtrW(h_wnd: isize, n_index: i32) -> isize;
        fn LoadCursorW(h_instance: isize, lp_cursor_name: usize) -> isize;
        fn GetSysColorBrush(n_index: i32) -> isize;
        fn InvalidateRect(h_wnd: isize, lp_rect: *const Rect, b_erase: i32) -> i32;
        fn GetDpiForWindow(h_wnd: isize) -> u32;
        fn GetFocus() -> isize;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> isize;
        fn DeleteObject(ho: isize) -> i32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
        fn SetBkMode(hdc: isize, mode: i32) -> i32;
    }

    #[link(name = "comctl32")]
    extern "system" {
        fn InitCommonControlsEx(picce: *const InitCommonControlsEx) -> i32;
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn get_window_text(hwnd: isize) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied <= 0 {
                return String::new();
            }
            String::from_utf16_lossy(&buf[..copied as usize])
        }
    }

    fn set_window_text(hwnd: isize, text: &str) {
        let w = wide(text);
        unsafe {
            SetWindowTextW(hwnd, w.as_ptr());
        }
    }

    fn enable_dpi_awareness() {
        unsafe {
            let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
            if user32 == 0 {
                return;
            }
            let proc = GetProcAddress(user32, b"SetProcessDpiAwarenessContext\0".as_ptr());
            if !proc.is_null() {
                let func: unsafe extern "system" fn(isize) -> i32 = std::mem::transmute(proc);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
                if func(-4) != 0 {
                    return;
                }
            }
            let proc_old = GetProcAddress(user32, b"SetProcessDPIAware\0".as_ptr());
            if !proc_old.is_null() {
                let func: unsafe extern "system" fn() -> i32 = std::mem::transmute(proc_old);
                func();
            }
        }
    }

    fn enable_modern_styles() -> (isize, usize) {
        const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>"#;
        let path = std::env::temp_dir().join("sokho-comctl6.manifest");
        let _ = std::fs::write(&path, MANIFEST);
        let path_w = wide(&path.to_string_lossy());
        let act_ctx = ActCtxW {
            cb_size: std::mem::size_of::<ActCtxW>() as u32,
            dw_flags: 0,
            lp_source: path_w.as_ptr(),
            w_processor_architecture: 0,
            w_lang_id: 0,
            lp_assembly_directory: null(),
            lp_resource_name: null(),
            lp_application_name: null(),
            h_module: 0,
        };
        unsafe {
            let h_ctx = CreateActCtxW(&act_ctx);
            if h_ctx != -1 && h_ctx != 0 {
                let mut cookie = 0usize;
                if ActivateActCtx(h_ctx, &mut cookie) != 0 {
                    return (h_ctx, cookie);
                }
                ReleaseActCtx(h_ctx);
            }
        }
        (0, 0)
    }

    enum StatusTone {
        Neutral,
        Success,
        Error,
        Busy,
    }

    enum JobOutcome {
        Refreshed {
            scope: Scope,
            catalog: Vec<PackageManifest>,
            installed: Vec<InstalledPackage>,
            shims_dir: String,
            shims_in_path: bool,
            clear_any_edit: bool,
            status: Option<(String, StatusTone)>,
        },
        SearchDone {
            query: String,
            hits: Vec<SearchHit>,
        },
        Error(String),
    }

    struct AppState {
        hwnd: isize,
        dpi: i32,
        font_ui: isize,
        font_title: isize,
        font_mono: isize,

        scope: Scope,
        source_mode: SourceMode,
        busy: bool,
        catalog: Vec<PackageManifest>,
        search_hits: Vec<SearchHit>,
        has_global_results: bool,
        installed: Vec<InstalledPackage>,
        shims_in_path: bool,
        status_tone: StatusTone,

        // Controls
        r_user: isize,
        r_machine: isize,
        r_registry: isize,
        r_local: isize,
        btn_refresh: isize,
        lbl_shims: isize,
        edit_shims: isize,
        lbl_path_status: isize,
        btn_add_path: isize,
        lbl_any: isize,
        edit_any: isize,
        btn_browse_any: isize,
        btn_install_any: isize,

        lbl_search: isize,
        edit_search: isize,
        cmb_search_scope: isize,
        btn_search_all: isize,
        btn_clear_search: isize,
        btn_install_reg: isize,
        lv_registry: isize,

        lbl_local: isize,
        edit_local: isize,
        btn_browse_local: isize,
        btn_install_local: isize,
        lbl_local_hint: isize,

        lbl_installed: isize,
        btn_uninstall: isize,
        lv_installed: isize,
        lbl_status: isize,
    }

    impl AppState {
        fn scale(&self, px: i32) -> i32 {
            (px * self.dpi + 48) / 96
        }

        fn create_controls(&mut self, h_inst: isize) {
            self.dpi = unsafe {
                let d = GetDpiForWindow(self.hwnd);
                if d == 0 { 96 } else { d as i32 }
            };

            let ui_face = wide("Segoe UI");
            let mono_face = wide("Consolas");
            unsafe {
                self.font_ui = CreateFontW(
                    -self.scale(14),
                    0,
                    0,
                    0,
                    FW_NORMAL,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    ui_face.as_ptr(),
                );
                self.font_title = CreateFontW(
                    -self.scale(15),
                    0,
                    0,
                    0,
                    FW_SEMIBOLD,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    ui_face.as_ptr(),
                );
                self.font_mono = CreateFontW(
                    -self.scale(13),
                    0,
                    0,
                    0,
                    FW_NORMAL,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    mono_face.as_ptr(),
                );
            }

            let make = |class: &str, text: &str, style: u32, ex: u32, id: i32, font: isize| -> isize {
                let c = wide(class);
                let t = wide(text);
                unsafe {
                    let h = CreateWindowExW(
                        ex,
                        c.as_ptr(),
                        t.as_ptr(),
                        WS_CHILD | WS_VISIBLE | style,
                        0,
                        0,
                        100,
                        24,
                        self.hwnd,
                        id as isize,
                        h_inst,
                        null_mut(),
                    );
                    if font != 0 {
                        SendMessageW(h, WM_SETFONT, font as usize, 1);
                    }
                    h
                }
            };

            self.r_user = make(
                "BUTTON",
                "User",
                BS_AUTORADIOBUTTON | WS_GROUP | WS_TABSTOP,
                0,
                ID_SCOPE_USER,
                self.font_ui,
            );
            self.r_machine = make(
                "BUTTON",
                "Machine",
                BS_AUTORADIOBUTTON | WS_TABSTOP,
                0,
                ID_SCOPE_MACHINE,
                self.font_ui,
            );
            self.r_registry = make(
                "BUTTON",
                "Registry",
                BS_AUTORADIOBUTTON | WS_GROUP | WS_TABSTOP,
                0,
                ID_MODE_REGISTRY,
                self.font_ui,
            );
            self.r_local = make(
                "BUTTON",
                "Local (.json)",
                BS_AUTORADIOBUTTON | WS_TABSTOP,
                0,
                ID_MODE_LOCAL,
                self.font_ui,
            );
            self.btn_refresh = make(
                "BUTTON",
                "بروزرسانی",
                BS_PUSHBUTTON | WS_GROUP | WS_TABSTOP,
                0,
                ID_BTN_REFRESH,
                self.font_ui,
            );

            self.lbl_shims = make(
                "STATIC",
                "پوشه شیم‌ها:",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                0,
                self.font_ui,
            );
            self.edit_shims = make(
                "EDIT",
                "",
                ES_AUTOHSCROLL | ES_READONLY | WS_TABSTOP,
                WS_EX_CLIENTEDGE,
                ID_EDIT_SHIMS,
                self.font_mono,
            );
            self.lbl_path_status = make(
                "STATIC",
                "",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                ID_LBL_PATH_STATUS,
                self.font_title,
            );
            self.btn_add_path = make(
                "BUTTON",
                "افزودن به PATH",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_ADD_PATH,
                self.font_ui,
            );

            self.lbl_any = make(
                "STATIC",
                "نصب سریع (URL/فایل):",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                0,
                self.font_ui,
            );
            self.edit_any = make(
                "EDIT",
                "",
                ES_AUTOHSCROLL | WS_TABSTOP,
                WS_EX_CLIENTEDGE,
                ID_EDIT_ANY,
                self.font_ui,
            );
            self.btn_browse_any = make(
                "BUTTON",
                "فایل...",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_BROWSE_ANY,
                self.font_ui,
            );
            self.btn_install_any = make(
                "BUTTON",
                "نصب",
                BS_DEFPUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_INSTALL_ANY,
                self.font_title,
            );

            // Registry / Search Everywhere controls
            self.lbl_search = make(
                "STATIC",
                "جستجو (همه‌جا):",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                ID_LBL_SEARCH,
                self.font_ui,
            );
            self.edit_search = make(
                "EDIT",
                "",
                ES_AUTOHSCROLL | WS_TABSTOP,
                WS_EX_CLIENTEDGE,
                ID_EDIT_SEARCH,
                self.font_ui,
            );
            self.cmb_search_scope = make(
                "COMBOBOX",
                "",
                CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP,
                0,
                ID_CMB_SEARCH_SCOPE,
                self.font_ui,
            );
            self.btn_search_all = make(
                "BUTTON",
                "جستجوی همه‌جا",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_SEARCH_ALL,
                self.font_title,
            );
            self.btn_clear_search = make(
                "BUTTON",
                "پاک",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_CLEAR_SEARCH,
                self.font_ui,
            );
            self.btn_install_reg = make(
                "BUTTON",
                "نصب انتخابی",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_INSTALL_REG,
                self.font_title,
            );
            self.lv_registry = make(
                "SysListView32",
                "",
                LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | WS_BORDER | WS_TABSTOP,
                0,
                ID_LV_REGISTRY,
                self.font_ui,
            );

            // Local manifest controls
            self.lbl_local = make(
                "STATIC",
                "مسیر مانیفست محلی (.json):",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                ID_LBL_LOCAL,
                self.font_ui,
            );
            self.edit_local = make(
                "EDIT",
                "",
                ES_AUTOHSCROLL | WS_TABSTOP,
                WS_EX_CLIENTEDGE,
                ID_EDIT_LOCAL,
                self.font_ui,
            );
            self.btn_browse_local = make(
                "BUTTON",
                "فایل...",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_BROWSE_LOCAL,
                self.font_ui,
            );
            self.btn_install_local = make(
                "BUTTON",
                "نصب محلی",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_INSTALL_LOCAL,
                self.font_title,
            );
            self.lbl_local_hint = make(
                "STATIC",
                "منبع مانیفست می‌تواند ZIP، آرشیو، نصب‌کننده یا پوشه باشد (بررسی خودکار SHA-256).",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                ID_LBL_LOCAL_HINT,
                self.font_ui,
            );

            // Installed controls
            self.lbl_installed = make(
                "STATIC",
                "بسته‌های نصب‌شده:",
                SS_LEFT | SS_CENTERIMAGE,
                0,
                ID_LBL_INSTALLED,
                self.font_title,
            );
            self.btn_uninstall = make(
                "BUTTON",
                "حذف بسته انتخابی",
                BS_PUSHBUTTON | WS_TABSTOP,
                0,
                ID_BTN_UNINSTALL,
                self.font_ui,
            );
            self.lv_installed = make(
                "SysListView32",
                "",
                LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | WS_BORDER | WS_TABSTOP,
                0,
                ID_LV_INSTALLED,
                self.font_ui,
            );
            self.lbl_status = make(
                "STATIC",
                "آماده به‌کار",
                SS_LEFT | SS_CENTERIMAGE | SS_PATHELLIPSIS,
                0,
                ID_LBL_STATUS,
                self.font_title,
            );

            unsafe {
                SendMessageW(self.r_user, BM_SETCHECK, BST_CHECKED, 0);
                SendMessageW(self.r_registry, BM_SETCHECK, BST_CHECKED, 0);
                for label in [
                    "همه منابع (آنلاین + سیستم)",
                    "فقط سیستم / آفلاین",
                    "رجیستری SPM",
                    "Winget و Store",
                    "Scoop",
                    "GitHub",
                ] {
                    let w = wide(label);
                    SendMessageW(self.cmb_search_scope, CB_ADDSTRING, 0, w.as_ptr() as isize);
                }
                SendMessageW(self.cmb_search_scope, CB_SETCURSEL, 0, 0);

                let ex_lv = LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES | LVS_EX_DOUBLEBUFFER;
                SendMessageW(self.lv_registry, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_lv, ex_lv as isize);
                SendMessageW(self.lv_installed, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_lv, ex_lv as isize);
            }

            Self::add_column(self.lv_registry, 0, "منبع", self.scale(100));
            Self::add_column(self.lv_registry, 1, "نام", self.scale(160));
            Self::add_column(self.lv_registry, 2, "شناسه", self.scale(175));
            Self::add_column(self.lv_registry, 3, "نسخه", self.scale(80));
            Self::add_column(self.lv_registry, 4, "توضیح / مسیر", self.scale(240));

            Self::add_column(self.lv_installed, 0, "نام", self.scale(140));
            Self::add_column(self.lv_installed, 1, "نسخه", self.scale(75));
            Self::add_column(self.lv_installed, 2, "نوع", self.scale(75));
            Self::add_column(self.lv_installed, 3, "منبع", self.scale(75));
            Self::add_column(self.lv_installed, 4, "شیم / مسیر", self.scale(300));

            self.update_mode_visibility();
            self.layout();
        }

        fn add_column(lv: isize, index: i32, title: &str, width: i32) {
            let mut text_w = wide(title);
            let mut col = LvColumnW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
                fmt: LVCFMT_LEFT,
                cx: width,
                psz_text: text_w.as_mut_ptr(),
                cch_text_max: text_w.len() as i32,
                i_sub_item: index,
                i_image: 0,
                i_order: 0,
            };
            unsafe {
                SendMessageW(
                    lv,
                    LVM_INSERTCOLUMNW,
                    index as usize,
                    (&mut col as *mut LvColumnW) as isize,
                );
            }
        }

        fn set_lv_cell(lv: isize, row: i32, col: i32, text: &str) {
            let mut text_w = wide(text);
            let mut item = LvItemW {
                mask: LVIF_TEXT,
                i_item: row,
                i_sub_item: col,
                state: 0,
                state_mask: 0,
                psz_text: text_w.as_mut_ptr(),
                cch_text_max: text_w.len() as i32,
                i_image: 0,
                l_param: 0,
            };
            unsafe {
                let msg = if col == 0 {
                    LVM_INSERTITEMW
                } else {
                    LVM_SETITEMTEXTW
                };
                SendMessageW(lv, msg, row as usize, (&mut item as *mut LvItemW) as isize);
            }
        }

        fn selected_index(lv: isize) -> Option<usize> {
            let idx = unsafe {
                SendMessageW(
                    lv,
                    LVM_GETNEXTITEM,
                    usize::MAX,
                    LVNI_SELECTED as isize,
                )
            };
            if idx >= 0 { Some(idx as usize) } else { None }
        }

        fn update_mode_visibility(&self) {
            let reg_show = if self.source_mode == SourceMode::Registry {
                SW_SHOW
            } else {
                SW_HIDE
            };
            let loc_show = if self.source_mode == SourceMode::Local {
                SW_SHOW
            } else {
                SW_HIDE
            };
            unsafe {
                for h in [
                    self.lbl_search,
                    self.edit_search,
                    self.cmb_search_scope,
                    self.btn_search_all,
                    self.btn_clear_search,
                    self.btn_install_reg,
                    self.lv_registry,
                ] {
                    ShowWindow(h, reg_show);
                }
                for h in [
                    self.lbl_local,
                    self.edit_local,
                    self.btn_browse_local,
                    self.btn_install_local,
                    self.lbl_local_hint,
                ] {
                    ShowWindow(h, loc_show);
                }
            }
        }

        fn layout(&self) {
            let mut rect = Rect {
                left: 0,
                top: 0,
                right: 800,
                bottom: 600,
            };
            unsafe {
                GetClientRect(self.hwnd, &mut rect);
            }
            let w = (rect.right - rect.left).max(400);
            let h = (rect.bottom - rect.top).max(360);
            let pad = self.scale(12);
            let gap = self.scale(8);
            let row_h = self.scale(26);
            let inner_w = w - 2 * pad;

            let mv = |hwnd: isize, x: i32, y: i32, cx: i32, cy: i32| unsafe {
                MoveWindow(hwnd, x, y, cx.max(10), cy.max(10), 1);
            };

            let mut y = pad;
            // Row 1: Scope & Mode + Refresh
            let r_w = self.scale(85);
            let mode_w = self.scale(100);
            let ref_w = self.scale(96);
            mv(self.r_user, pad, y, r_w, row_h);
            mv(self.r_machine, pad + r_w + gap, y, r_w + self.scale(10), row_h);
            mv(
                self.r_registry,
                pad + r_w * 2 + self.scale(24),
                y,
                mode_w,
                row_h,
            );
            mv(
                self.r_local,
                pad + r_w * 2 + mode_w + self.scale(30),
                y,
                mode_w + self.scale(12),
                row_h,
            );
            mv(self.btn_refresh, w - pad - ref_w, y, ref_w, row_h);

            y += row_h + gap;
            // Row 2: Shims
            let lbl_w = self.scale(105);
            let status_w = self.scale(95);
            let add_path_w = self.scale(116);
            let edit_shims_w = (inner_w - lbl_w - status_w - add_path_w - gap * 3).max(80);
            mv(self.lbl_shims, pad, y, lbl_w, row_h);
            mv(self.edit_shims, pad + lbl_w + gap, y, edit_shims_w, row_h);
            mv(
                self.lbl_path_status,
                pad + lbl_w + gap * 2 + edit_shims_w,
                y,
                status_w,
                row_h,
            );
            mv(self.btn_add_path, w - pad - add_path_w, y, add_path_w, row_h);

            y += row_h + gap;
            // Row 3: Install any
            let any_lbl_w = self.scale(135);
            let browse_w = self.scale(68);
            let inst_w = self.scale(76);
            let any_edit_w = (inner_w - any_lbl_w - browse_w - inst_w - gap * 3).max(100);
            mv(self.lbl_any, pad, y, any_lbl_w, row_h);
            mv(self.edit_any, pad + any_lbl_w + gap, y, any_edit_w, row_h);
            mv(
                self.btn_browse_any,
                pad + any_lbl_w + gap * 2 + any_edit_w,
                y,
                browse_w,
                row_h,
            );
            mv(self.btn_install_any, w - pad - inst_w, y, inst_w, row_h);

            y += row_h + self.scale(12);
            let footer_h = row_h + pad;
            let avail_h = (h - y - footer_h - gap).max(180);

            if self.source_mode == SourceMode::Registry {
                let top_panel_h = (avail_h * 50) / 100;
                let s_lbl_w = self.scale(100);
                let cmb_w = self.scale(165);
                let s_all_w = self.scale(108);
                let clear_w = self.scale(48);
                let inst_reg_w = self.scale(96);
                let search_edit_w =
                    (inner_w - s_lbl_w - cmb_w - s_all_w - clear_w - inst_reg_w - gap * 5)
                        .max(80);
                let mut sx = pad;
                mv(self.lbl_search, sx, y, s_lbl_w, row_h);
                sx += s_lbl_w + gap;
                mv(self.edit_search, sx, y, search_edit_w, row_h);
                sx += search_edit_w + gap;
                mv(self.cmb_search_scope, sx, y, cmb_w, self.scale(170));
                sx += cmb_w + gap;
                mv(self.btn_search_all, sx, y, s_all_w, row_h);
                sx += s_all_w + gap;
                mv(self.btn_clear_search, sx, y, clear_w, row_h);
                mv(self.btn_install_reg, w - pad - inst_reg_w, y, inst_reg_w, row_h);

                let lv_y = y + row_h + gap;
                let lv_h = (top_panel_h - row_h - gap).max(80);
                mv(self.lv_registry, pad, lv_y, inner_w, lv_h);

                let col0 = self.scale(105);
                let col1 = self.scale(145);
                let col2 = self.scale(170);
                let col3 = self.scale(75);
                let col4 = (inner_w - col0 - col1 - col2 - col3 - self.scale(24)).max(120);
                unsafe {
                    SendMessageW(self.lv_registry, LVM_SETCOLUMNWIDTH, 0, col0 as isize);
                    SendMessageW(self.lv_registry, LVM_SETCOLUMNWIDTH, 1, col1 as isize);
                    SendMessageW(self.lv_registry, LVM_SETCOLUMNWIDTH, 2, col2 as isize);
                    SendMessageW(self.lv_registry, LVM_SETCOLUMNWIDTH, 3, col3 as isize);
                    SendMessageW(self.lv_registry, LVM_SETCOLUMNWIDTH, 4, col4 as isize);
                }
                y = lv_y + lv_h + self.scale(12);
            } else {
                let loc_lbl_w = self.scale(155);
                let inst_loc_w = self.scale(96);
                let loc_edit_w = (inner_w - loc_lbl_w - browse_w - inst_loc_w - gap * 3).max(100);
                mv(self.lbl_local, pad, y, loc_lbl_w, row_h);
                mv(self.edit_local, pad + loc_lbl_w + gap, y, loc_edit_w, row_h);
                mv(
                    self.btn_browse_local,
                    pad + loc_lbl_w + gap * 2 + loc_edit_w,
                    y,
                    browse_w,
                    row_h,
                );
                mv(self.btn_install_local, w - pad - inst_loc_w, y, inst_loc_w, row_h);
                mv(self.lbl_local_hint, pad, y + row_h + gap, inner_w, row_h);
                y += row_h * 2 + gap * 2;
            }

            // Installed section
            let uninst_w = self.scale(130);
            mv(self.lbl_installed, pad, y, inner_w - uninst_w - gap, row_h);
            mv(self.btn_uninstall, w - pad - uninst_w, y, uninst_w, row_h);
            let inst_lv_y = y + row_h + gap;
            let inst_lv_h = (h - inst_lv_y - footer_h - gap).max(70);
            mv(self.lv_installed, pad, inst_lv_y, inner_w, inst_lv_h);

            let c0 = self.scale(130);
            let c1 = self.scale(70);
            let c2 = self.scale(75);
            let c3 = self.scale(75);
            let c4 = (inner_w - c0 - c1 - c2 - c3 - self.scale(24)).max(140);
            unsafe {
                SendMessageW(self.lv_installed, LVM_SETCOLUMNWIDTH, 0, c0 as isize);
                SendMessageW(self.lv_installed, LVM_SETCOLUMNWIDTH, 1, c1 as isize);
                SendMessageW(self.lv_installed, LVM_SETCOLUMNWIDTH, 2, c2 as isize);
                SendMessageW(self.lv_installed, LVM_SETCOLUMNWIDTH, 3, c3 as isize);
                SendMessageW(self.lv_installed, LVM_SETCOLUMNWIDTH, 4, c4 as isize);
            }

            mv(self.lbl_status, pad, h - pad - row_h, inner_w, row_h);
        }

        fn set_status(&mut self, text: &str, tone: StatusTone) {
            self.status_tone = tone;
            set_window_text(self.lbl_status, text);
            unsafe {
                InvalidateRect(self.lbl_status, null(), 1);
            }
        }

        fn set_busy(&mut self, busy: bool) {
            self.busy = busy;
            let enable = if busy { 0 } else { 1 };
            unsafe {
                for h in [
                    self.r_user,
                    self.r_machine,
                    self.btn_refresh,
                    self.btn_add_path,
                    self.btn_install_any,
                    self.btn_search_all,
                    self.btn_install_reg,
                    self.btn_install_local,
                    self.btn_uninstall,
                ] {
                    EnableWindow(h, enable);
                }
                if !busy {
                    EnableWindow(self.btn_add_path, if self.shims_in_path { 0 } else { 1 });
                }
            }
        }

        fn selected_search_origins(&self) -> Vec<SearchOrigin> {
            let sel = unsafe { SendMessageW(self.cmb_search_scope, CB_GETCURSEL, 0, 0) };
            match sel {
                1 => SearchOrigin::offline().to_vec(),
                2 => vec![SearchOrigin::Registry],
                3 => vec![SearchOrigin::Winget, SearchOrigin::MsStore],
                4 => vec![SearchOrigin::Scoop],
                5 => vec![SearchOrigin::GitHub],
                _ => SearchOrigin::all().to_vec(),
            }
        }

        fn render_search_hits(&self) {
            unsafe {
                SendMessageW(self.lv_registry, LVM_DELETEALLITEMS, 0, 0);
            }
            for (i, hit) in self.search_hits.iter().enumerate() {
                let row = i as i32;
                Self::set_lv_cell(self.lv_registry, row, 0, &hit.source_detail);
                Self::set_lv_cell(self.lv_registry, row, 1, &hit.name);
                Self::set_lv_cell(self.lv_registry, row, 2, &hit.id);
                Self::set_lv_cell(self.lv_registry, row, 3, &hit.version);
                Self::set_lv_cell(self.lv_registry, row, 4, &hit.summary);
            }
        }

        fn apply_local_catalog_filter(&mut self) {
            self.has_global_results = false;
            let query = get_window_text(self.edit_search);
            self.search_hits = SokhoEngine::filter_catalog(&self.catalog, &query)
                .into_iter()
                .map(|p| SearchHit {
                    install_target: p.id.clone(),
                    source_detail: "sokho".to_string(),
                    summary: if p.aliases.is_empty() {
                        p.source_url_or_path
                    } else {
                        format!("aliases: {}", p.aliases.join(", "))
                    },
                    id: p.id,
                    name: p.name,
                    version: p.version,
                    origin: SearchOrigin::Registry,
                    installable: true,
                })
                .collect();
            self.render_search_hits();
        }

        fn trigger_search_everywhere(&mut self) {
            let query = get_window_text(self.edit_search).trim().to_string();
            let origins = self.selected_search_origins();
            if query.is_empty() {
                self.apply_local_catalog_filter();
                self.set_status(
                    "برای جستجوی همه‌جا نام یک برنامه یا ابزار بنویسید و Enter بزنید.",
                    StatusTone::Neutral,
                );
                return;
            }
            self.spawn_job(
                &format!("در حال جستجو در همه منابع برای '{query}' ..."),
                move |scope| {
                    let engine = match SokhoEngine::new(scope) {
                        Ok(e) => e,
                        Err(e) => return JobOutcome::Error(format!("خطا در موتور: {e}")),
                    };
                    let hits = engine.search_sources(&query, &origins);
                    JobOutcome::SearchDone { query, hits }
                },
            );
        }

        fn populate_installed(&self) {
            set_window_text(
                self.lbl_installed,
                &format!(
                    "بسته‌های نصب‌شده ({:?}) — {} مورد:",
                    self.scope,
                    self.installed.len()
                ),
            );
            unsafe {
                SendMessageW(self.lv_installed, LVM_DELETEALLITEMS, 0, 0);
            }
            for (i, item) in self.installed.iter().enumerate() {
                let row = i as i32;
                Self::set_lv_cell(self.lv_installed, row, 0, &item.name);
                Self::set_lv_cell(self.lv_installed, row, 1, &item.version);
                Self::set_lv_cell(self.lv_installed, row, 2, item.kind.as_str());
                Self::set_lv_cell(
                    self.lv_installed,
                    row,
                    3,
                    &format!("{:?}", item.source_mode),
                );
                Self::set_lv_cell(
                    self.lv_installed,
                    row,
                    4,
                    &item.shim_path.display().to_string(),
                );
            }
        }

        fn spawn_job<F>(&mut self, status_msg: &str, work: F)
        where
            F: FnOnce(Scope) -> JobOutcome + Send + 'static,
        {
            if self.busy {
                return;
            }
            self.set_busy(true);
            self.set_status(status_msg, StatusTone::Busy);
            let hwnd = self.hwnd;
            let scope = self.scope;
            std::thread::spawn(move || {
                let outcome = work(scope);
                let ptr = Box::into_raw(Box::new(outcome));
                unsafe {
                    PostMessageW(hwnd, WM_APP_JOB_DONE, 0, ptr as isize);
                }
            });
        }

        fn trigger_refresh(&mut self) {
            self.spawn_job("در حال بارگذاری کاتالوگ و بسته‌ها...", |scope| {
                collect_snapshot(scope, None)
            });
        }

        fn handle_job_done(&mut self, outcome: JobOutcome) {
            match outcome {
                JobOutcome::Refreshed {
                    scope,
                    catalog,
                    installed,
                    shims_dir,
                    shims_in_path,
                    clear_any_edit,
                    status,
                } => {
                    if clear_any_edit {
                        set_window_text(self.edit_any, "");
                    }
                    if scope == self.scope {
                        self.catalog = catalog;
                        self.installed = installed;
                        self.shims_in_path = shims_in_path;
                        set_window_text(self.edit_shims, &shims_dir);
                        set_window_text(
                            self.lbl_path_status,
                            if shims_in_path {
                                "در PATH"
                            } else {
                                "در PATH نیست"
                            },
                        );
                        unsafe {
                            InvalidateRect(self.lbl_path_status, null(), 1);
                        }
                        if !self.has_global_results {
                            self.apply_local_catalog_filter();
                        }
                        self.populate_installed();
                    }
                    self.set_busy(false);
                    if let Some((msg, tone)) = status {
                        self.set_status(&msg, tone);
                    } else if matches!(self.status_tone, StatusTone::Busy) {
                        self.set_status("آماده به‌کار", StatusTone::Neutral);
                    }
                }
                JobOutcome::SearchDone { query, hits } => {
                    let count = hits.len();
                    self.search_hits = hits;
                    self.has_global_results = true;
                    self.render_search_hits();
                    self.set_busy(false);
                    if count == 0 {
                        self.set_status(
                            &format!("موردی برای '{query}' پیدا نشد."),
                            StatusTone::Neutral,
                        );
                    } else {
                        self.set_status(
                            &format!("{count} نتیجه برای '{query}' پیدا شد."),
                            StatusTone::Success,
                        );
                    }
                }
                JobOutcome::Error(err) => {
                    self.set_busy(false);
                    self.set_status(&err, StatusTone::Error);
                }
            }
        }

        fn browse_file(&self, title: &str, filter: &str, target_edit: isize) {
            let mut file_buf = vec![0u16; 1024];
            let title_w = wide(title);
            let filter_w: Vec<u16> = filter.encode_utf16().collect();
            let mut ofn = OpenFileNameW {
                l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
                hwnd_owner: self.hwnd,
                h_instance: 0,
                lpstr_filter: filter_w.as_ptr(),
                lpstr_custom_filter: null_mut(),
                n_max_cust_filter: 0,
                n_filter_index: 1,
                lpstr_file: file_buf.as_mut_ptr(),
                n_max_file: file_buf.len() as u32,
                lpstr_file_title: null_mut(),
                n_max_file_title: 0,
                lpstr_initial_dir: null(),
                lpstr_title: title_w.as_ptr(),
                flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
                n_file_offset: 0,
                n_file_extension: 0,
                lpstr_def_ext: null(),
                l_cust_data: 0,
                lpfn_hook: 0,
                lp_template_name: null(),
                pv_reserved: null_mut(),
                dw_reserved: 0,
                flags_ex: 0,
            };
            unsafe {
                if GetOpenFileNameW(&mut ofn) != 0 {
                    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
                    let path = String::from_utf16_lossy(&file_buf[..end]);
                    set_window_text(target_edit, &path);
                }
            }
        }

        fn install_selected_registry(&mut self) {
            let Some(idx) = Self::selected_index(self.lv_registry) else {
                self.set_status("ابتدا یک مورد را از فهرست جستجو انتخاب کنید.", StatusTone::Error);
                return;
            };
            let Some(hit) = self.search_hits.get(idx).cloned() else {
                return;
            };
            if !hit.installable || hit.install_target.is_empty() {
                self.set_status(
                    &format!("مورد محلی / نصب‌شده: {}", hit.summary),
                    StatusTone::Neutral,
                );
                return;
            }
            let target = hit.install_target.clone();
            let name = hit.name.clone();
            self.spawn_job(&format!("در حال نصب {name} ..."), move |scope| {
                let engine = match SokhoEngine::new(scope) {
                    Ok(e) => e,
                    Err(e) => return JobOutcome::Error(format!("خطا در موتور: {e}")),
                };
                match engine.install_smart(&target) {
                    Ok(installed) => collect_snapshot(
                        scope,
                        Some((
                            format!(
                                "نصب موفق {} v{} در {:?}",
                                installed.name, installed.version, installed.scope
                            ),
                            StatusTone::Success,
                        )),
                    ),
                    Err(e) => JobOutcome::Error(format!("خطا در نصب: {e}")),
                }
            });
        }
    }

    fn collect_snapshot(scope: Scope, status: Option<(String, StatusTone)>) -> JobOutcome {
        let engine = match SokhoEngine::new(scope) {
            Ok(e) => e,
            Err(e) => return JobOutcome::Error(format!("خطا در مقداردهی موتور: {e}")),
        };
        let catalog = engine.registry_catalog();
        let shims_dir = engine.shims_dir().display().to_string();
        let shims_in_path = engine.is_shims_in_path();
        match engine.list() {
            Ok(installed) => JobOutcome::Refreshed {
                scope,
                catalog,
                installed,
                shims_dir,
                shims_in_path,
                clear_any_edit: false,
                status,
            },
            Err(e) => JobOutcome::Error(format!("خطا در دریافت لیست: {e}")),
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: isize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if msg == WM_CREATE {
            let cs = &*(l_param as *const sokho_createstruct::CreateStructW);
            let state_ptr = cs.lp_create_params as *mut AppState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let state = &mut *state_ptr;
            state.hwnd = hwnd;
            state.create_controls(cs.h_instance);
            state.trigger_refresh();
            return 0;
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, w_param, l_param);
        }
        let state = &mut *ptr;

        match msg {
            WM_GETMINMAXINFO => {
                let mmi = &mut *(l_param as *mut MinMaxInfo);
                mmi.pt_min_track_size.x = state.scale(640);
                mmi.pt_min_track_size.y = state.scale(480);
                0
            }
            WM_SIZE => {
                state.layout();
                0
            }
            WM_CTLCOLORSTATIC => {
                let hdc = w_param as isize;
                if l_param == state.lbl_status {
                    let color = match state.status_tone {
                        StatusTone::Success => 0x0010_7C10, // BGR dark green
                        StatusTone::Error => 0x001C_2BC4,   // BGR crimson red
                        StatusTone::Busy => 0x009E_5A00,    // BGR blue
                        StatusTone::Neutral => 0x0033_3333,
                    };
                    SetTextColor(hdc, color);
                } else if l_param == state.lbl_path_status {
                    let color = if state.shims_in_path {
                        0x0010_7C10
                    } else {
                        0x0000_68B0
                    };
                    SetTextColor(hdc, color);
                }
                SetBkMode(hdc, TRANSPARENT);
                GetSysColorBrush(COLOR_BTNFACE)
            }
            WM_NOTIFY => {
                let hdr = &*(l_param as *const NmHdr);
                if hdr.id_from == ID_LV_REGISTRY as usize && hdr.code == NM_DBLCLK {
                    state.install_selected_registry();
                    return 0;
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_APP_JOB_DONE => {
                let outcome = *Box::from_raw(l_param as *mut JobOutcome);
                state.handle_job_done(outcome);
                0
            }
            WM_COMMAND => {
                let id = (w_param & 0xFFFF) as i32;
                let code = ((w_param >> 16) & 0xFFFF) as u16;
                match (id, code) {
                    (ID_SCOPE_USER, BN_CLICKED) if state.scope != Scope::User => {
                        state.scope = Scope::User;
                        state.trigger_refresh();
                    }
                    (ID_SCOPE_MACHINE, BN_CLICKED) if state.scope != Scope::Machine => {
                        state.scope = Scope::Machine;
                        if !sokho_core::is_elevated() {
                            state.set_status(
                                "محدوده Machine انتخاب شد (برای تغییر سیستم دسترسی مدیر لازم است).",
                                StatusTone::Neutral,
                            );
                        }
                        state.trigger_refresh();
                    }
                    (ID_MODE_REGISTRY, BN_CLICKED) => {
                        state.source_mode = SourceMode::Registry;
                        state.update_mode_visibility();
                        state.layout();
                    }
                    (ID_MODE_LOCAL, BN_CLICKED) => {
                        state.source_mode = SourceMode::Local;
                        state.update_mode_visibility();
                        state.layout();
                    }
                    (ID_BTN_REFRESH, BN_CLICKED) => {
                        state.trigger_refresh();
                    }
                    (ID_EDIT_SEARCH, EN_CHANGE) => {
                        state.apply_local_catalog_filter();
                    }
                    (ID_BTN_SEARCH_ALL, BN_CLICKED) => {
                        state.trigger_search_everywhere();
                    }
                    (ID_BTN_CLEAR_SEARCH, BN_CLICKED) => {
                        set_window_text(state.edit_search, "");
                        state.apply_local_catalog_filter();
                    }
                    (ID_BTN_BROWSE_ANY, BN_CLICKED) => {
                        state.browse_file(
                            "انتخاب فایل یا نصب‌کننده",
                            "Installers & Archives\0*.exe;*.msi;*.msix;*.zip;*.7z;*.rar;*.tar;*.gz\0All Files\0*.*\0\0",
                            state.edit_any,
                        );
                    }
                    (ID_BTN_BROWSE_LOCAL, BN_CLICKED) => {
                        state.browse_file(
                            "انتخاب فایل مانیفست JSON",
                            "JSON Manifest\0*.json\0All Files\0*.*\0\0",
                            state.edit_local,
                        );
                    }
                    (ID_BTN_INSTALL_ANY, BN_CLICKED) => {
                        let source = get_window_text(state.edit_any).trim().to_string();
                        if source.is_empty() {
                            state.set_status(
                                "منبع خالی است. یک URL یا مسیر فایل بده.",
                                StatusTone::Error,
                            );
                        } else {
                            state.spawn_job("در حال دریافت و نصب منبع...", move |scope| {
                                let engine = match SokhoEngine::new(scope) {
                                    Ok(e) => e,
                                    Err(e) => return JobOutcome::Error(format!("خطا در موتور: {e}")),
                                };
                                let req = AnyInstall::new(&source);
                                match engine.install_any(&req) {
                                    Ok(pkg) => JobOutcome::Refreshed {
                                        scope,
                                        catalog: engine.registry_catalog(),
                                        installed: engine.list().unwrap_or_default(),
                                        shims_dir: engine.shims_dir().display().to_string(),
                                        shims_in_path: engine.is_shims_in_path(),
                                        clear_any_edit: true,
                                        status: Some((
                                            format!(
                                                "نصب موفق {} [{}]",
                                                pkg.name,
                                                pkg.kind.as_str()
                                            ),
                                            StatusTone::Success,
                                        )),
                                    },
                                    Err(e) => JobOutcome::Error(format!("خطا در نصب: {e}")),
                                }
                            });
                        }
                    }
                    (ID_BTN_INSTALL_REG, BN_CLICKED) => {
                        state.install_selected_registry();
                    }
                    (ID_BTN_INSTALL_LOCAL, BN_CLICKED) => {
                        let path = get_window_text(state.edit_local).trim().to_string();
                        if path.is_empty() {
                            state.set_status("مسیر مانیفست خالی است.", StatusTone::Error);
                        } else {
                            state.spawn_job("در حال نصب مانیفست محلی...", move |scope| {
                                let engine = match SokhoEngine::new(scope) {
                                    Ok(e) => e,
                                    Err(e) => return JobOutcome::Error(format!("خطا در موتور: {e}")),
                                };
                                match engine.install(&path, SourceMode::Local) {
                                    Ok(pkg) => collect_snapshot(
                                        scope,
                                        Some((
                                            format!(
                                                "نصب موفق {} v{} در {:?}",
                                                pkg.name, pkg.version, pkg.scope
                                            ),
                                            StatusTone::Success,
                                        )),
                                    ),
                                    Err(e) => JobOutcome::Error(format!("خطا در نصب: {e}")),
                                }
                            });
                        }
                    }
                    (ID_BTN_UNINSTALL, BN_CLICKED) => {
                        let Some(idx) = AppState::selected_index(state.lv_installed) else {
                            state.set_status(
                                "ابتدا یک بسته نصب‌شده را برای حذف انتخاب کنید.",
                                StatusTone::Error,
                            );
                            return 0;
                        };
                        let Some(item) = state.installed.get(idx).cloned() else {
                            return 0;
                        };
                        state.spawn_job(&format!("در حال حذف {} ...", item.name), move |scope| {
                            let engine = match SokhoEngine::new(scope) {
                                Ok(e) => e,
                                Err(e) => return JobOutcome::Error(format!("خطا در موتور: {e}")),
                            };
                            match engine.uninstall(&item.id) {
                                Ok(pkg) => collect_snapshot(
                                    scope,
                                    Some((
                                        format!("حذف موفق {} از {:?}", pkg.name, pkg.scope),
                                        StatusTone::Success,
                                    )),
                                ),
                                Err(e) => JobOutcome::Error(format!("خطا در حذف: {e}")),
                            }
                        });
                    }
                    (ID_BTN_ADD_PATH, BN_CLICKED) => {
                        state.spawn_job("در حال افزودن پوشه شیم‌ها به PATH...", |scope| {
                            let engine = match SokhoEngine::new(scope) {
                                Ok(e) => e,
                                Err(e) => return JobOutcome::Error(format!("خطا در موتور: {e}")),
                            };
                            match engine.add_shims_to_path() {
                                Ok(true) => {
                                    let target = match scope {
                                        Scope::User => "کاربر",
                                        Scope::Machine => "سیستم",
                                    };
                                    collect_snapshot(
                                        scope,
                                        Some((
                                            format!(
                                                "پوشه شیم‌ها به PATH {target} اضافه شد. ترمینال‌های باز را دوباره باز کنید."
                                            ),
                                            StatusTone::Success,
                                        )),
                                    )
                                }
                                Ok(false) => collect_snapshot(
                                    scope,
                                    Some((
                                        "پوشه شیم‌ها از قبل در PATH بود.".to_string(),
                                        StatusTone::Neutral,
                                    )),
                                ),
                                Err(e) => JobOutcome::Error(format!("خطا در به‌روزرسانی PATH: {e}")),
                            }
                        });
                    }
                    _ => return DefWindowProcW(hwnd, msg, w_param, l_param),
                }
                0
            }
            WM_DESTROY => {
                for f in [state.font_ui, state.font_title, state.font_mono] {
                    if f != 0 {
                        DeleteObject(f);
                    }
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }

    mod sokho_createstruct {
        use std::ffi::c_void;

        #[repr(C)]
        pub struct CreateStructW {
            pub lp_create_params: *mut c_void,
            pub h_instance: isize,
            pub h_menu: isize,
            pub hwnd_parent: isize,
            pub cy: i32,
            pub cx: i32,
            pub y: i32,
            pub x: i32,
            pub style: i32,
            pub lpsz_name: *const u16,
            pub lpsz_class: *const u16,
            pub dw_ex_style: u32,
        }
    }

    pub fn run() {
        enable_dpi_awareness();
        let (act_ctx, cookie) = enable_modern_styles();
        unsafe {
            let icc = InitCommonControlsEx {
                dw_size: std::mem::size_of::<InitCommonControlsEx>() as u32,
                dw_icc: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES,
            };
            InitCommonControlsEx(&icc);

            let h_inst = GetModuleHandleW(null());
            let class_name = wide("SokhoManagerWindow");
            let title = wide("SOKHO Package Manager");

            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: h_inst,
                h_icon: 0,
                h_cursor: LoadCursorW(0, IDC_ARROW),
                hbr_background: GetSysColorBrush(COLOR_BTNFACE),
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: 0,
            };

            if RegisterClassExW(&wc) == 0 {
                return;
            }

            let state = Box::new(AppState {
                hwnd: 0,
                dpi: 96,
                font_ui: 0,
                font_title: 0,
                font_mono: 0,
                scope: Scope::User,
                source_mode: SourceMode::Registry,
                busy: false,
                catalog: Vec::new(),
                search_hits: Vec::new(),
                has_global_results: false,
                installed: Vec::new(),
                shims_in_path: false,
                status_tone: StatusTone::Neutral,
                r_user: 0,
                r_machine: 0,
                r_registry: 0,
                r_local: 0,
                btn_refresh: 0,
                lbl_shims: 0,
                edit_shims: 0,
                lbl_path_status: 0,
                btn_add_path: 0,
                lbl_any: 0,
                edit_any: 0,
                btn_browse_any: 0,
                btn_install_any: 0,
                lbl_search: 0,
                edit_search: 0,
                cmb_search_scope: 0,
                btn_search_all: 0,
                btn_clear_search: 0,
                btn_install_reg: 0,
                lv_registry: 0,
                lbl_local: 0,
                edit_local: 0,
                btn_browse_local: 0,
                btn_install_local: 0,
                lbl_local_hint: 0,
                lbl_installed: 0,
                btn_uninstall: 0,
                lv_installed: 0,
                lbl_status: 0,
            });
            let state_ptr = Box::into_raw(state);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                820,
                620,
                0,
                0,
                h_inst,
                state_ptr.cast(),
            );

            if hwnd == 0 {
                drop(Box::from_raw(state_ptr));
                return;
            }

            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);

            let edit_search_hwnd = (*state_ptr).edit_search;
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                if msg.message == WM_KEYDOWN && msg.w_param == VK_RETURN && GetFocus() == edit_search_hwnd
                {
                    PostMessageW(hwnd, WM_COMMAND, ID_BTN_SEARCH_ALL as usize, 0);
                    continue;
                }
                if IsDialogMessageW(hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            if act_ctx != 0 {
                DeactivateActCtx(0, cookie);
                ReleaseActCtx(act_ctx);
            }
            let _ = DestroyWindow(hwnd);
        }
    }
}

fn main() {
    #[cfg(windows)]
    win_gui::run();

    #[cfg(not(windows))]
    eprintln!("sokho-gui is only supported on Windows.");
}
