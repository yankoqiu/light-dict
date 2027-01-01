//! Current-user startup registration. Only an explicit toggle writes to Windows.
use crate::Result;
use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
            RegSetKeyValueW,
        },
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("LightDict");
const LIMIT: usize = 260;

fn command(exe: &Path) -> Vec<u16> {
    // The argument belongs outside the quoted path. Include the REG_SZ terminator.
    std::iter::once(b'"' as u16)
        .chain(exe.as_os_str().encode_wide())
        .chain("\" --tray\0".encode_utf16())
        .collect()
}

fn current_command() -> Result<Vec<u16>> {
    let exe = std::env::current_exe().map_err(|_| "无法定位轻词程序")?;
    Ok(command(&exe))
}

pub fn startup_enabled() -> Result<bool> {
    let mut value = [0u16; LIMIT + 1];
    let mut bytes = size_of_val(&value) as u32;
    // The output buffer is writable for the byte count passed to RegGetValueW.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS => Ok(value[..bytes as usize / 2] == current_command()?),
        _ => Err("无法读取开机自启状态"),
    }
}

pub fn set_startup(enabled: bool) -> Result<()> {
    let status = if enabled {
        let value = current_command()?;
        if value.len() > LIMIT + 1 {
            return Err("轻词所在路径过长，请移到较短的路径后重试");
        }
        // RegSetKeyValueW copies the UTF-16 string, including its final NUL.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                value.as_ptr().cast(),
                size_of_val(value.as_slice()) as u32,
            )
        }
    } else {
        // Leave other startup items and the Run key itself untouched.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) }
    };
    match status {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if !enabled => Ok(()),
        _ => Err("无法更改开机自启，请检查系统权限"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_executable_and_keeps_tray_as_a_separate_argument() {
        let path = Path::new(r"C:\用户\李 明\LightDict\light-dict.exe");
        assert_eq!(
            String::from_utf16(&command(path)).unwrap(),
            "\"C:\\用户\\李 明\\LightDict\\light-dict.exe\" --tray\0"
        );
    }
}
