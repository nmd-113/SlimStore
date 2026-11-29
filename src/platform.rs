use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

static PACKAGE_MANAGER_SETUP_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn package_manager_setup_running() -> bool {
    PACKAGE_MANAGER_SETUP_RUNNING.load(Ordering::Acquire)
}

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

pub fn registered_winget() -> Option<PathBuf> {
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS},
        Storage::Packaging::Appx::{
            GetPackagePathByFullName, GetPackagesByPackageFamily, GetStagedPackageOrigin,
            PackageOrigin_Inbox, PackageOrigin_Store,
        },
    };

    let family = wide("Microsoft.DesktopAppInstaller_8wekyb3d8bbwe");
    let (mut count, mut size) = (0, 0);
    let status = unsafe {
        GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_INSUFFICIENT_BUFFER || !(1..=64).contains(&count) || size > 16_384 {
        return None;
    }
    let mut packages = vec![std::ptr::null_mut(); count as usize];
    let mut buffer = vec![0u16; size as usize];
    if unsafe {
        GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            packages.as_mut_ptr(),
            &mut size,
            buffer.as_mut_ptr(),
        )
    } != ERROR_SUCCESS
    {
        return None;
    }

    // Only use package-managed code from the Microsoft family registered for this user.
    // Loose/developer and unsigned registrations must not substitute for App Installer.
    packages.into_iter().take(count as usize).find_map(|name| {
        let mut origin = 0;
        if name.is_null()
            || unsafe { GetStagedPackageOrigin(name, &mut origin) } != ERROR_SUCCESS
            || (origin != PackageOrigin_Store && origin != PackageOrigin_Inbox)
        {
            return None;
        }

        let mut size = 0;
        if unsafe { GetPackagePathByFullName(name, &mut size, std::ptr::null_mut()) }
            != ERROR_INSUFFICIENT_BUFFER
            || !(2..=32_768).contains(&size)
        {
            return None;
        }
        let mut path = vec![0u16; size as usize];
        if unsafe { GetPackagePathByFullName(name, &mut size, path.as_mut_ptr()) } != ERROR_SUCCESS
        {
            return None;
        }
        let path = PathBuf::from(OsString::from_wide(&path[..size as usize - 1]));
        let executable = path.join("winget.exe");
        (executable.is_absolute() && executable.is_file()).then_some(executable)
    })
}

pub fn message(text: &str) {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("SlimStore").as_ptr(),
            0x10,
        );
    }
}

pub fn open(target: &str) {
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(target).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}

/// Launch Microsoft's documented WinGet bootstrap/repair commands in a visible,
/// elevated Windows PowerShell process. No shell command or package name is
/// taken from user input.
pub fn repair_winget() -> Result<(), String> {
    let powershell = windows_powershell()?;

    let script = "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; $repairSucceeded = $false; try { Write-Host 'Installing WinGet PowerShell module from PSGallery...'; Install-PackageProvider -Name NuGet -Force | Out-Null; Install-Module -Name Microsoft.WinGet.Client -Force -Repository PSGallery | Out-Null; Write-Host 'Using Repair-WinGetPackageManager cmdlet to bootstrap WinGet...'; Repair-WinGetPackageManager -AllUsers; Write-Host 'WinGet repair completed.' -ForegroundColor Green; $repairSucceeded = $true } catch { Write-Host ('WinGet repair failed: ' + $_.Exception.Message) -ForegroundColor Red }; if ($repairSucceeded) { Start-Sleep -Seconds 2 } else { Read-Host 'Repair failed. Press Enter to close this window'; exit 1 }";
    let parameters = format!(
        "-NoLogo -NoProfile -Command {}",
        quote_windows_argument(script)
    );
    launch_package_manager_setup("runas", &powershell, &parameters, None, |_| {})
}

/// Run the official per-user Scoop bootstrap in a visible, non-elevated
/// PowerShell process. The installer URL and command are fixed, not user input.
pub fn install_scoop(on_finished: impl FnOnce(bool) + Send + 'static) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::IsUserAnAdmin;

    if unsafe { IsUserAnAdmin() } != 0 {
        return Err(
            "Scoop must be installed for a standard Windows user. Close SlimStore and reopen it without administrator privileges, then try again.".into(),
        );
    }

    let powershell = windows_powershell()?;
    let script = "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; $setupSucceeded = $false; $changedPolicy = $false; try { Write-Host 'Downloading the official Scoop installer...'; $installer = Invoke-RestMethod -Uri 'https://get.scoop.sh' -ErrorAction Stop; if ($installer -isnot [string] -or [string]::IsNullOrWhiteSpace($installer) -or $installer.Length -gt 524288 -or -not $installer.Contains('function Install-Scoop')) { throw 'The response from get.scoop.sh was empty, too large, or did not look like the official Scoop installer.' }; $policy = Get-ExecutionPolicy; if ($policy -notin @('RemoteSigned', 'Unrestricted', 'Bypass')) { $configuredPolicies = @(Get-ExecutionPolicy -List | Where-Object { $_.ExecutionPolicy -ne 'Undefined' }); if ($configuredPolicies.Count -gt 0) { throw ('The effective PowerShell policy is ' + $policy + '. SlimStore will not override an explicitly configured execution policy. Review it with your administrator or set an appropriate policy yourself.') }; Write-Host 'Setting PowerShell execution policy to RemoteSigned for this Windows user...'; $changedPolicy = $true; Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser -Force; if ((Get-ExecutionPolicy) -ne 'RemoteSigned') { throw 'The current-user execution policy could not be set to RemoteSigned.' } }; Write-Host 'Running the official Scoop installer...'; Invoke-Expression $installer; $scoopRoot = if ($env:SCOOP) { $env:SCOOP } else { Join-Path $env:USERPROFILE 'scoop' }; $scoopLauncher = [IO.Path]::Combine($scoopRoot, 'apps', 'scoop', 'current', 'bin', 'scoop.ps1'); if (-not (Test-Path -LiteralPath $scoopLauncher -PathType Leaf)) { throw 'Scoop setup finished without a verifiable launcher at the expected user location.' }; Write-Host 'Scoop was installed and its launcher was verified.' -ForegroundColor Green; $setupSucceeded = $true } catch { Write-Host ('Scoop setup failed: ' + $_.Exception.Message) -ForegroundColor Red; if ($changedPolicy) { try { Set-ExecutionPolicy -ExecutionPolicy Undefined -Scope CurrentUser -Force; Write-Host 'Restored the prior undefined current-user execution policy.' } catch { Write-Host ('Could not restore the current-user execution policy: ' + $_.Exception.Message) -ForegroundColor Yellow } } }; if ($setupSucceeded) { Start-Sleep -Seconds 2 } else { Read-Host 'Setup failed. Press Enter to close this window'; exit 1 }";
    let parameters = format!(
        "-NoLogo -NoProfile -Command {}",
        quote_windows_argument(script)
    );
    let working_directory = std::env::var_os("USERPROFILE").map(PathBuf::from);
    launch_package_manager_setup(
        "open",
        &powershell,
        &parameters,
        working_directory.as_deref(),
        on_finished,
    )
}

fn launch_package_manager_setup(
    verb: &str,
    executable: &Path,
    parameters: &str,
    directory: Option<&Path>,
    on_finished: impl FnOnce(bool) + Send + 'static,
) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, HANDLE},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
    };

    if PACKAGE_MANAGER_SETUP_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("A package-manager setup or repair is already running. Wait for its PowerShell window to close before starting another.".into());
    }

    let mut process_started = false;
    let result = (|| {
        let verb = wide(verb);
        let executable = wide(executable);
        let parameters = wide(parameters);
        let directory = directory.map(wide);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verb.as_ptr(),
            lpFile: executable.as_ptr(),
            lpParameters: parameters.as_ptr(),
            lpDirectory: directory
                .as_ref()
                .map_or(std::ptr::null(), |value| value.as_ptr()),
            nShow: 1,
            ..unsafe { std::mem::zeroed() }
        };
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            let code = unsafe { GetLastError() };
            return Err(if code == 1223 {
                "Administrator approval was canceled. No package-manager setup commands were run."
                    .into()
            } else {
                format!(
                    "Windows could not start the package-manager setup (error {code}). No setup commands were run."
                )
            });
        }
        process_started = true;
        if info.hProcess.is_null() {
            return Err("Windows launched setup but did not provide a process handle. Wait for its PowerShell window to close. Restart SlimStore if the setup button remains blocked.".into());
        }
        let handle = info.hProcess as usize;
        std::thread::spawn(move || {
            let handle = handle as HANDLE;
            let wait = unsafe { WaitForSingleObject(handle, INFINITE) };
            let mut exit_code = u32::MAX;
            let success = wait == windows_sys::Win32::Foundation::WAIT_OBJECT_0
                && unsafe { GetExitCodeProcess(handle, &mut exit_code) } != 0
                && exit_code == 0;
            unsafe { CloseHandle(handle) };
            PACKAGE_MANAGER_SETUP_RUNNING.store(false, Ordering::Release);
            on_finished(success);
        });
        Ok(())
    })();

    if result.is_err() && !process_started {
        PACKAGE_MANAGER_SETUP_RUNNING.store(false, Ordering::Release);
    }
    result
}

fn windows_powershell() -> Result<PathBuf, String> {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    let mut system_dir = vec![0u16; 32_768];
    let len = unsafe { GetSystemDirectoryW(system_dir.as_mut_ptr(), system_dir.len() as u32) };
    if len == 0 || len as usize >= system_dir.len() {
        return Err(format!(
            "Could not locate Windows PowerShell (Windows error {}).",
            std::io::Error::last_os_error()
        ));
    }
    let system_dir = PathBuf::from(OsString::from_wide(&system_dir[..len as usize]));
    let powershell = system_dir
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    if !powershell.is_file() {
        return Err("Windows PowerShell was not found in the Windows system directory.".into());
    }
    Ok(powershell)
}

fn quote_windows_argument(argument: &str) -> String {
    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('"');
    let mut backslashes = 0;
    for character in argument.chars() {
        if character == '\\' {
            backslashes += 1;
        } else if character == '"' {
            quoted.push_str(&"\\".repeat(backslashes * 2 + 1));
            quoted.push(character);
            backslashes = 0;
        } else {
            quoted.push_str(&"\\".repeat(backslashes));
            quoted.push(character);
            backslashes = 0;
        }
    }
    quoted.push_str(&"\\".repeat(backslashes * 2));
    quoted.push('"');
    quoted
}

/// Accept direct HTTPS browser links with a DNS host and no embedded credentials.
pub fn browser_link(value: &str) -> Option<&str> {
    if value.len() > 2048
        || value
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"' | '<' | '>'))
    {
        return None;
    }
    let host = value
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    let valid_host = host.len() <= 253
        && host.contains('.')
        && host
            .rsplit('.')
            .next()?
            .as_bytes()
            .first()?
            .is_ascii_alphabetic()
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        });
    valid_host.then_some(value)
}

pub fn information(text: &str, cancel: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONINFORMATION, MB_OK, MB_OKCANCEL, MessageBoxW,
    };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("SlimStore").as_ptr(),
            MB_ICONINFORMATION | if cancel { MB_OKCANCEL } else { MB_OK },
        ) == IDOK
    }
}

fn registry_dword(path: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::*;
    let mut value = 0u32;
    let mut len = 4u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut len,
        )
    };
    (result == 0).then_some(value)
}
pub fn system_dark() -> bool {
    registry_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        "AppsUseLightTheme",
    )
    .is_some_and(|v| v == 0)
}
pub fn accent() -> Option<slint::Color> {
    registry_dword("Software\\Microsoft\\Windows\\DWM", "AccentColor").map(|v| {
        slint::Color::from_rgb_u8(
            (v & 255) as u8,
            ((v >> 8) & 255) as u8,
            ((v >> 16) & 255) as u8,
        )
    })
}

pub fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 0x1 | 0x8) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Diagnostic probe only. Never install a COM shim, package identity, or DLL.
pub fn probe_com() -> String {
    use windows_sys::Win32::System::Com::*;
    use windows_sys::core::GUID;
    unsafe {
        let initialized = CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        if initialized < 0 {
            return format!("COM initialization: 0x{:08X}", initialized as u32);
        }
        let clsid = GUID::from_u128(0xc53a4f16_787e_42a4_b304_29effb4bf597);
        let iid = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
        let mut object: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &clsid,
            std::ptr::null_mut(),
            CLSCTX_LOCAL_SERVER,
            &iid,
            &mut object,
        );
        if hr >= 0 && !object.is_null() {
            // IUnknown vtable: QueryInterface, AddRef, Release.
            let table = *(object as *mut *mut *mut std::ffi::c_void);
            let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
                std::mem::transmute(*table.add(2));
            release(object);
        }
        CoUninitialize();
        if hr >= 0 {
            "COM activation available; CLI selected for portable compatibility".into()
        } else {
            format!(
                "COM unavailable to unpackaged caller (0x{:08X}); using CLI",
                hr as u32
            )
        }
    }
}
