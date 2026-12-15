macro_rules! registry {
    ($($library:literal => [$($api:ident $(as $symbol:literal)? : $slots:literal),* $(,)?]),* $(,)?) => {
        #[derive(Clone,Copy,PartialEq,Eq,Debug)]
        #[repr(u16)]
        pub enum Api { $($($api,)*)* }
        impl Api{
            pub const ALL:&'static[Self]=&[$($(Self::$api,)*)*];
            pub fn lookup(library:&[u8],name:&[u8])->Option<Self>{
                $(
                    if library.eq_ignore_ascii_case($library) ||
                        ($library.starts_with(b"api-ms-win-crt-") &&
                            (library.eq_ignore_ascii_case(b"ucrtbase.dll") || library.eq_ignore_ascii_case(b"msvcrt.dll"))) ||
                        ($library==b"VCRUNTIME140.dll".as_slice() && library.eq_ignore_ascii_case(b"msvcrt.dll") &&
                            matches!(name,b"memcpy"|b"memset"|b"memmove"|b"memcmp")){
                        $(if name==registry!(@name $api $($symbol)?){return Some(Self::$api);})*
                    }
                )*
                None
            }

            pub fn symbol(self)->&'static[u8]{
                match self { $($(Self::$api=>registry!(@name $api $($symbol)?),)*)* }
            }

            pub fn slots(self)->usize{
                match self { $($(Self::$api=>$slots,)*)* }
            }
        }
    };
    (@name $api:ident $symbol:literal)=>{$symbol};
    (@name $api:ident)=>{stringify!($api).as_bytes()};
}

registry! {
    b"KERNEL32.dll"=>[
        ExitProcess:1,FindResourceA:3,FindResourceW:3,LoadResource:2,LockResource:1,SizeofResource:2,FreeResource:1,
        DeleteCriticalSection:1,EnterCriticalSection:1,LeaveCriticalSection:1,InitializeCriticalSection:1,
        GetCurrentProcess:0,GetCurrentThread:0,TerminateProcess:2,
        LoadLibraryA:1,LoadLibraryW:1,FreeLibrary:1,GetProcAddress:2,
        GetModuleFileNameA:3,GetModuleFileNameW:3,GetSystemDirectoryA:2,GetSystemDirectoryW:2,
        SearchPathA:6,SearchPathW:6,VirtualQuery:3,VirtualProtect:4,
        RtlAddFunctionTable:3,RtlDeleteFunctionTable:1,RtlCaptureContext:1,RtlLookupFunctionEntry:3,RtlVirtualUnwind:8,
        UnhandledExceptionFilter:1,
        GetStdHandle:1,WriteFile:5,ReadFile:5,WriteConsoleA:5,WriteConsoleW:5,
        ReadConsoleA:5,ReadConsoleW:5,GetLastError:0,SetLastError:1,GetConsoleMode:2,
        GetCommandLineA:0,GetCommandLineW:0,GetTickCount:0,GetTickCount64:0,Sleep:1,
        QueryPerformanceCounter:1,QueryPerformanceFrequency:1,GetCurrentProcessId:0,
        TlsAlloc:0,TlsGetValue:1,TlsSetValue:2,TlsFree:1,
        GetCurrentThreadId:0,GetModuleHandleA:1,GetModuleHandleW:1,GetProcessHeap:0,
        HeapAlloc:3,HeapFree:3,CreateFileA:7,CreateFileW:7,CloseHandle:1,GetFileSize:2,
        FlushFileBuffers:1,Beep:2,GetSystemTimeAsFileTime:1,InitializeSListHead:1,
        SetUnhandledExceptionFilter:1,IsProcessorFeaturePresent:1,GetStartupInfoW:1,GetStartupInfoA:1,
    ],
    b"USER32.dll"=>[
        MessageBoxA:4,MessageBoxW:4,MessageBeep:1,
        LoadStringA:4,LoadStringW:4,LoadIconA:2,LoadIconW:2,LoadCursorA:2,LoadCursorW:2,
        RegisterClassA:1,RegisterClassW:1,RegisterClassExA:1,RegisterClassExW:1,
        CreateWindowExA:12,CreateWindowExW:12,SetWindowTextA:2,SetWindowTextW:2,
        GetWindowTextA:3,GetWindowTextW:3,GetWindowTextLengthA:1,GetWindowTextLengthW:1,
        GetDlgItem:2,GetDlgCtrlID:1,GetParent:1,SetDlgItemTextA:3,SetDlgItemTextW:3,
        GetDlgItemTextA:4,GetDlgItemTextW:4,GetDlgItemInt:4,SetDlgItemInt:4,
        SetFocus:1,GetFocus:0,EnableWindow:2,IsWindowEnabled:1,IsWindow:1,IsWindowVisible:1,
        SendMessageA:4,SendMessageW:4,SendDlgItemMessageA:5,SendDlgItemMessageW:5,
        ShowWindow:2,UpdateWindow:1,GetClientRect:2,DestroyWindow:1,InvalidateRect:3,
        GetMessageA:4,GetMessageW:4,TranslateMessage:1,DispatchMessageA:1,DispatchMessageW:1,
        PostQuitMessage:1,DefWindowProcA:4,DefWindowProcW:4,
        BeginPaint:2,EndPaint:2,DrawTextW:5,DrawTextA:5,SetTimer:4,KillTimer:2,
    ],
    b"GDI32.dll"=>[SetBkMode:2,SetTextColor:2,TextOutW:5,TextOutA:5],
    b"WINMM.dll"=>[PlaySoundA:3,PlaySoundW:3],
    b"VCRUNTIME140.dll"=>[
        SpecificHandler as b"__C_specific_handler":4,CurrentException as b"__current_exception":0,
        ExceptionContext as b"__current_exception_context":0,
        ExceptHandler as b"_except_handler4_common":6,
        Memcpy as b"memcpy":3,Memmove as b"memmove":3,Memset as b"memset":3,Memcmp as b"memcmp":3,
    ],
    b"msvcrt.dll"=>[
        LconvInit as b"__lconv_init":0,LocaleConv as b"localeconv":0,
        MainArgs as b"__getmainargs":5,LegacyAppType as b"__set_app_type":1,
        LegacyIob as b"__iob_func":0,AmsgExit as b"_amsg_exit":1,
        DllOnExit as b"__dllonexit":3,OnExit as b"_onexit":1,
        Lock as b"_lock":1,Unlock as b"_unlock":1,Signal as b"signal":2,Raise as b"raise":1,
        Errno as b"_errno":0,SpawnVp as b"_spawnvp":3,CWait as b"_cwait":3,
        GetCwd as b"_getcwd":2,OpenFd as b"_open":2,CloseFd as b"_close":1,
        ReadFd as b"_read":3,WriteFd as b"_write":3,Dup as b"_dup":1,Lseek as b"_lseek":3,
        Unlink as b"_unlink":1,Fdopen as b"_fdopen":2,
        SetJmp as b"_setjmp":2,SetJmp3 as b"_setjmp3":2,
        Stricmp as b"_stricmp":2,Strnicmp as b"_strnicmp":3,Strlwr as b"_strlwr":1,
        Time32 as b"time":1,Time64 as b"_time64":1,
        Localtime as b"localtime":1,Localtime64 as b"_localtime64":1,
        Vsnprintf as b"_vsnprintf":4,Snprintf as b"_snprintf":3,
        CPrintf as b"printf":1,CFprintf as b"fprintf":2,CSprintf as b"sprintf":2,
        CVfprintf as b"vfprintf":3,Sscanf as b"sscanf":2,
    ],
    b"api-ms-win-crt-runtime-l1-1-0.dll"=>[
        WinMainArgs as b"_get_narrow_winmain_command_line":0,
        WideWinMainArgs as b"_get_wide_winmain_command_line":0,
        ConfigureWideArgv as b"_configure_wide_argv":1,InitializeWideEnv as b"_initialize_wide_environment":0,
        WideEnvironment as b"_get_initial_wide_environment":0,
        Argc as b"__p___argc":0,Argv as b"__p___argv":0,
        ConfigureArgv as b"_configure_narrow_argv":1,InitializeEnv as b"_initialize_narrow_environment":0,
        Environment as b"_get_initial_narrow_environment":0,
        InitTerm as b"_initterm":2,InitTermE as b"_initterm_e":2,
        SetAppType as b"_set_app_type":1,SehFilter as b"_seh_filter_exe":2,
        Exit as b"exit":1,ImmediateExit as b"_exit":1,CExit as b"_cexit":0,
        ImmediateCExit as b"_c_exit":0,Terminate as b"terminate":0,Abort as b"abort":0,
        RegisterTlsExit as b"_register_thread_local_exe_atexit_callback":1,
        InitializeOnexit as b"_initialize_onexit_table":1,RegisterOnexit as b"_register_onexit_function":2,
        ExecuteOnexit as b"_execute_onexit_table":1,AtExit as b"_crt_atexit":1,
        ControlFp as b"_controlfp_s":3,
    ],
    b"api-ms-win-crt-stdio-l1-1-0.dll"=>[
        FileMode as b"_set_fmode":1,Iob as b"__acrt_iob_func":1,
        Vfprintf as b"__stdio_common_vfprintf":6,Commode as b"__p__commode":0,
        Puts as b"puts":1,Putchar as b"putchar":1,
        Fopen as b"fopen":2,Fclose as b"fclose":1,Fseek as b"fseek":3,Ftell as b"ftell":1,
        Fwrite as b"fwrite":4,Fread as b"fread":4,Fputc as b"fputc":2,Fputs as b"fputs":2,
        Fgets as b"fgets":3,Fflush as b"fflush":1,Remove as b"remove":1,
    ],
    b"api-ms-win-crt-heap-l1-1-0.dll"=>[
        Realloc as b"realloc":2,NewMode as b"_set_new_mode":1,Calloc as b"calloc":2,Free as b"free":1,Malloc as b"malloc":1,
    ],
    b"api-ms-win-crt-string-l1-1-0.dll"=>[
        Strcat as b"strcat":2,Strncat as b"strncat":3,Strcpy as b"strcpy":2,Strncpy as b"strncpy":3,Strchr as b"strchr":2,Strrchr as b"strrchr":2,
        Strerror as b"strerror":1,Islower as b"islower":1,Isupper as b"isupper":1,Isspace as b"isspace":1,
        Strlen as b"strlen":1,Strcmp as b"strcmp":2,Strncmp as b"strncmp":3,
    ],
    b"api-ms-win-crt-convert-l1-1-0.dll"=>[
        Atoi as b"atoi":1,Strtol as b"strtol":3,Strtoul as b"strtoul":3,Strtod as b"strtod":2,
    ],
    b"api-ms-win-crt-utility-l1-1-0.dll"=>[Qsort as b"qsort":4],
    b"api-ms-win-crt-environment-l1-1-0.dll"=>[Getenv as b"getenv":1],
    b"api-ms-win-crt-math-l1-1-0.dll"=>[Ldexp as b"ldexp":3,SetMathError as b"__setusermatherr":1],
    b"api-ms-win-crt-locale-l1-1-0.dll"=>[ThreadLocale as b"_configthreadlocale":1],
}

const _: () = assert!((Api::ALL.len() + 2) * 16 <= super::memory::GATE_BYTES);

impl Api {
    pub fn name(self) -> &'static str {
        core::str::from_utf8(self.symbol()).unwrap_or("unknown function")
    }

    pub fn cdecl(self) -> bool {
        (self as u16) >= Self::SpecificHandler as u16
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imports([u64; 8]);

impl Imports {
    pub fn allow(&mut self, api: Api) {
        let n = api as usize;
        self.0[n / 64] |= 1u64 << (n % 64);
    }

    pub fn resolve(&self, id: u64) -> Option<Api> {
        let index = usize::try_from(id).ok()?;
        let api = *Api::ALL.get(index)?;
        (self.0[index / 64] & (1u64 << (index % 64)) != 0).then_some(api)
    }

    pub fn count(&self) -> u32 {
        self.0.iter().map(|word| word.count_ones()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_bits_are_independent_across_words() {
        for &api in Api::ALL {
            let mut imports = Imports::default();
            imports.allow(api);
            assert_eq!(imports.count(), 1);
            for &candidate in Api::ALL {
                assert_eq!(
                    imports.resolve(candidate as u64),
                    (candidate == api).then_some(api)
                );
            }
            assert!(imports.resolve(u64::MAX).is_none());
        }
        assert_eq!(
            Api::lookup(b"api-ms-win-crt-stdio-l1-1-0.dll", b"puts"),
            Some(Api::Puts)
        );
        assert_eq!(Api::lookup(b"UCRTBASE.dll", b"calloc"), Some(Api::Calloc));
        assert_eq!(Api::lookup(b"helper.dll", b"exit"), None);
    }
}
