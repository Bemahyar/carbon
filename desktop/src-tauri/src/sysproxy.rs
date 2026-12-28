#[cfg(target_os = "windows")]
#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(
        h_internet: *mut std::ffi::c_void,
        dw_option: u32,
        lp_buffer: *mut std::ffi::c_void,
        dw_buffer_length: u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
fn notify_wininet() {
    unsafe {
        // INTERNET_OPTION_SETTINGS_CHANGED (39) & INTERNET_OPTION_REFRESH (37)
        InternetSetOptionW(std::ptr::null_mut(), 39, std::ptr::null_mut(), 0);
        InternetSetOptionW(std::ptr::null_mut(), 37, std::ptr::null_mut(), 0);
    }
}

#[cfg(target_os = "windows")]
pub fn set_system_proxy(port: u16) -> Result<(), String> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    let key = hkcu
        .open_subkey_with_flags(path, KEY_WRITE)
        .map_err(|e| format!("Failed opening Internet Settings registry: {}", e))?;

    let server = format!("127.0.0.1:{}", port);
    let bypass = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

    key.set_value("ProxyEnable", &1u32)
        .map_err(|e| format!("Failed enabling system proxy: {}", e))?;
    key.set_value("ProxyServer", &server)
        .map_err(|e| format!("Failed setting proxy server: {}", e))?;
    let _ = key.set_value("ProxyOverride", &bypass);

    notify_wininet();
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn clear_system_proxy() {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    if let Ok(key) = hkcu.open_subkey_with_flags(path, KEY_WRITE) {
        let _ = key.set_value("ProxyEnable", &0u32);
        notify_wininet();
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_system_proxy(_port: u16) -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn clear_system_proxy() {}
