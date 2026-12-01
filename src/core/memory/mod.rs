use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::sync::OnceLock;

use arrayvec::ArrayString;
use bytemuck::{bytes_of_mut, Pod};
use windows::core::PCSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows::Win32::System::Memory::{
    VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS,
};
use windows::Win32::System::ProcessStatus::{
    EnumProcessModulesEx, GetModuleInformation, LIST_MODULES_64BIT, MODULEINFO,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
};

type NtReadVirtualMemoryFn = unsafe extern "system" fn(
    process_handle: HANDLE,
    base_address: *const c_void,
    buffer: *mut c_void,
    number_of_bytes_to_read: usize,
    number_of_bytes_read: *mut usize,
) -> i32;

type NtWriteVirtualMemoryFn = unsafe extern "system" fn(
    process_handle: HANDLE,
    base_address: *mut c_void,
    buffer: *const c_void,
    number_of_bytes_to_write: usize,
    number_of_bytes_written: *mut usize,
) -> i32;

struct NtFunctions {
    read_virtual_memory: NtReadVirtualMemoryFn,
    write_virtual_memory: NtWriteVirtualMemoryFn,
}

static NT_FUNCTIONS: OnceLock<Option<NtFunctions>> = OnceLock::new();

fn nt_functions() -> Option<&'static NtFunctions> {
    NT_FUNCTIONS
        .get_or_init(|| unsafe {
            let ntdll = GetModuleHandleA(PCSTR(b"ntdll.dll\0".as_ptr())).ok()?;
            let read_proc = GetProcAddress(ntdll, PCSTR(b"NtReadVirtualMemory\0".as_ptr()))?;
            let write_proc = GetProcAddress(ntdll, PCSTR(b"NtWriteVirtualMemory\0".as_ptr()))?;
            Some(NtFunctions {
                read_virtual_memory: std::mem::transmute::<_, NtReadVirtualMemoryFn>(read_proc),
                write_virtual_memory: std::mem::transmute::<_, NtWriteVirtualMemoryFn>(write_proc),
            })
        })
        .as_ref()
}

/// RAII wrapper around a Win32 `HANDLE` that closes it on drop.
#[derive(Debug)]
pub struct ProcessHandle(pub HANDLE);

unsafe impl Send for ProcessHandle {}
unsafe impl Sync for ProcessHandle {}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Thread-safe wrapper around a Win32 `HWND`.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct SafeHwnd(pub isize);

unsafe impl Send for SafeHwnd {}
unsafe impl Sync for SafeHwnd {}

impl SafeHwnd {
    #[inline]
    pub fn from_hwnd(hwnd: HWND) -> Self {
        Self(hwnd.0 as isize)
    }

    #[inline]
    pub fn as_hwnd(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    #[inline]
    pub fn is_null(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub fn is_valid_window(self) -> bool {
        !self.is_null() && unsafe { IsWindow(self.as_hwnd()).as_bool() }
    }
}

#[derive(Debug, Default, Copy, Clone)]
pub struct ProcessModule {
    pub base: usize,
    pub size: usize,
}

pub struct Process {
    pub pid: u32,
    pub handle: Option<ProcessHandle>,
    pub hwnd: parking_lot::Mutex<SafeHwnd>,
    pub main_module: ProcessModule,
}

impl Process {
    pub fn attach(process_name: &str) -> Result<Self, AttachError> {
        let pid = find_process_id_by_name(process_name).ok_or(AttachError::NotFound)?;

        let mut access = PROCESS_QUERY_INFORMATION | PROCESS_VM_OPERATION | PROCESS_VM_READ;
        if cfg!(debug_assertions) {
            access |= PROCESS_VM_WRITE;
        }

        let handle = unsafe { OpenProcess(access, false, pid) }
            .map_err(|_| AttachError::InsufficientPermissions(pid))?;

        let main_module = get_primary_module(handle).unwrap_or_default();
        let hwnd = find_window_for_pid(pid).unwrap_or_default();

        Ok(Self {
            pid,
            handle: Some(ProcessHandle(handle)),
            hwnd: parking_lot::Mutex::new(hwnd),
            main_module,
        })
    }

    #[inline]
    fn raw_handle(&self) -> Option<HANDLE> {
        self.handle.as_ref().map(|h| h.0)
    }

    pub fn hwnd(&self) -> SafeHwnd {
        *self.hwnd.lock()
    }

    pub fn update_hwnd(&self) -> bool {
        if let Some(found) = find_window_for_pid(self.pid) {
            *self.hwnd.lock() = found;
            true
        } else {
            false
        }
    }

    pub fn get_module(&self, module_name: &str) -> Option<ProcessModule> {
        let target_w: Vec<u16> = module_name.encode_utf16().collect();
        let snap =
            unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, self.pid) }
                .ok()?;
        let _snap_guard = ProcessHandle(snap);

        let mut entry: MODULEENTRY32W = unsafe { zeroed() };
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;

        let mut ok = unsafe { Module32FirstW(snap, &mut entry).is_ok() };
        while ok {
            let len = entry
                .szModule
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szModule.len());
            if wide_eq_ignore_ascii_case(&entry.szModule[..len], &target_w) {
                return Some(ProcessModule {
                    base: entry.modBaseAddr as usize,
                    size: entry.modBaseSize as usize,
                });
            }
            ok = unsafe { Module32NextW(snap, &mut entry).is_ok() };
        }

        None
    }

    /// Reads raw bytes from target process memory via `NtReadVirtualMemory`.
    pub fn read_raw(&self, address: usize, buf: &mut [u8]) -> bool {
        if address == 0 || buf.is_empty() {
            return false;
        }
        let Some(handle) = self.raw_handle() else {
            return false;
        };
        let Some(nt) = nt_functions() else {
            return false;
        };

        let mut bytes_read: usize = 0;
        let status = unsafe {
            (nt.read_virtual_memory)(
                handle,
                address as *const c_void,
                buf.as_mut_ptr() as *mut c_void,
                buf.len(),
                &mut bytes_read,
            )
        };
        status >= 0 && bytes_read == buf.len()
    }

    #[inline]
    pub fn read_pod<T: Pod>(&self, address: usize) -> Option<T> {
        let mut val = T::zeroed();
        if self.read_raw(address, bytes_of_mut(&mut val)) {
            Some(val)
        } else {
            None
        }
    }

    #[inline]
    pub fn read_bool(&self, address: usize) -> Option<bool> {
        self.read_pod::<u8>(address).map(|v| v != 0)
    }

    #[inline]
    pub fn read_ptr(&self, address: usize) -> Option<usize> {
        self.read_pod::<u64>(address).map(|v| v as usize)
    }

    pub fn read_cstr<const N: usize>(&self, address: usize) -> Option<ArrayString<N>> {
        let mut buf = [0u8; N];
        if !self.read_raw(address, &mut buf) {
            return None;
        }
        let nul_pos = buf.iter().position(|&b| b == 0).unwrap_or(N);
        let text = String::from_utf8_lossy(&buf[..nul_pos]);
        let mut out = ArrayString::new();
        for ch in text.chars() {
            if out.try_push(ch).is_err() {
                break;
            }
        }
        Some(out)
    }

    pub fn write_pod<T: Pod>(&self, address: usize, val: T) -> bool {
        if address == 0 {
            return false;
        }
        let Some(handle) = self.raw_handle() else {
            return false;
        };
        let Some(nt) = nt_functions() else {
            return false;
        };
        let bytes = bytemuck::bytes_of(&val);
        let mut written: usize = 0;
        let status = unsafe {
            (nt.write_virtual_memory)(
                handle,
                address as *mut c_void,
                bytes.as_ptr() as *const c_void,
                bytes.len(),
                &mut written,
            )
        };
        status >= 0 && written == bytes.len()
    }

    /// Enumerates committed, readable memory regions inside `[start, end)`.
    pub fn query_readable_regions(&self, start: usize, end: usize) -> Vec<(usize, usize)> {
        let Some(handle) = self.raw_handle() else {
            return Vec::new();
        };
        let mut regions = Vec::new();
        let mut cur = start;

        while cur < end {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { zeroed() };
            let ret = unsafe {
                VirtualQueryEx(
                    handle,
                    Some(cur as *const c_void),
                    &mut mbi,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if ret == 0 || mbi.RegionSize == 0 {
                break;
            }

            let reg_start = mbi.BaseAddress as usize;
            let reg_end = reg_start.saturating_add(mbi.RegionSize).min(end);
            let readable = mbi.State == MEM_COMMIT
                && (mbi.Protect & PAGE_NOACCESS) == windows::Win32::System::Memory::PAGE_PROTECTION_FLAGS(0)
                && (mbi.Protect & PAGE_GUARD) == windows::Win32::System::Memory::PAGE_PROTECTION_FLAGS(0);

            if readable && reg_end > cur {
                regions.push((cur, reg_end - cur));
            }

            if reg_end <= cur {
                break;
            }
            cur = reg_end;
        }

        regions
    }
}

#[derive(Debug)]
pub enum AttachError {
    NotFound,
    InsufficientPermissions(u32),
}

fn wide_eq_ignore_ascii_case(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(&x, &y)| {
            let lx = u8::try_from(x).map(|c| c.to_ascii_lowercase());
            let ly = u8::try_from(y).map(|c| c.to_ascii_lowercase());
            match (lx, ly) {
                (Ok(cx), Ok(cy)) => cx == cy,
                _ => x == y,
            }
        })
}

fn find_process_id_by_name(process_name: &str) -> Option<u32> {
    let target_w: Vec<u16> = process_name.encode_utf16().collect();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let _snap_guard = ProcessHandle(snap);

    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

    let mut ok = unsafe { Process32FirstW(snap, &mut entry).is_ok() };
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        if wide_eq_ignore_ascii_case(&entry.szExeFile[..len], &target_w) {
            return Some(entry.th32ProcessID);
        }
        ok = unsafe { Process32NextW(snap, &mut entry).is_ok() };
    }
    None
}

fn get_primary_module(handle: HANDLE) -> Option<ProcessModule> {
    let mut modules = [windows::Win32::Foundation::HMODULE::default(); 1];
    let mut needed: u32 = 0;
    unsafe {
        EnumProcessModulesEx(
            handle,
            modules.as_mut_ptr(),
            size_of::<windows::Win32::Foundation::HMODULE>() as u32,
            &mut needed,
            LIST_MODULES_64BIT,
        )
        .ok()?;
    }
    let mut info: MODULEINFO = unsafe { zeroed() };
    unsafe {
        GetModuleInformation(
            handle,
            modules[0],
            &mut info,
            size_of::<MODULEINFO>() as u32,
        )
        .ok()?;
    }
    Some(ProcessModule {
        base: modules[0].0 as usize,
        size: info.SizeOfImage as usize,
    })
}

struct FindWindowCtx {
    pid: u32,
    found: Option<SafeHwnd>,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut FindWindowCtx);
    let mut window_pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
    if window_pid == ctx.pid && IsWindowVisible(hwnd).as_bool() {
        let mut title = [0u16; 260];
        let len = GetWindowTextW(hwnd, &mut title);
        if len > 0 {
            ctx.found = Some(SafeHwnd::from_hwnd(hwnd));
            return BOOL(0);
        }
    }
    BOOL(1)
}

pub fn find_window_for_pid(pid: u32) -> Option<SafeHwnd> {
    let mut ctx = FindWindowCtx { pid, found: None };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_cb),
            LPARAM(&mut ctx as *mut FindWindowCtx as isize),
        );
    }
    ctx.found
}
