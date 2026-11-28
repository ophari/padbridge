use std::fs::File;
use std::io::Read;
use std::path::Path;

const IMAGE_FILE_MACHINE_I386: u16 = 0x014C;
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PeArch {
    X64,
    X86,
}

impl PeArch {
    pub const fn as_str(self) -> &'static str {
        match self {
            PeArch::X64 => "x64",
            PeArch::X86 => "x86",
        }
    }
}

pub fn detect_pe_arch(bytes: &[u8]) -> Result<PeArch, String> {
    if bytes.len() < 0x40 {
        return Err("File is too small to be a valid Windows executable".to_string());
    }
    if bytes[0] != b'M' || bytes[1] != b'Z' {
        return Err("Missing MZ DOS header".to_string());
    }
    let lfanew = u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    if lfanew.checked_add(6).is_none_or(|end| end > bytes.len()) {
        return Err("PE header offset out of bounds".to_string());
    }
    if &bytes[lfanew..lfanew + 4] != b"PE\0\0" {
        return Err("Invalid PE signature".to_string());
    }
    let machine = u16::from_le_bytes([bytes[lfanew + 4], bytes[lfanew + 5]]);
    match machine {
        IMAGE_FILE_MACHINE_AMD64 => Ok(PeArch::X64),
        IMAGE_FILE_MACHINE_I386 => Ok(PeArch::X86),
        other => Err(format!("Unsupported PE machine architecture 0x{other:04X}")),
    }
}

pub fn detect_exe_arch(path: &Path) -> Result<PeArch, String> {
    let mut file =
        File::open(path).map_err(|e| format!("Failed to open '{}': {e}", path.display()))?;
    let mut buf = vec![0_u8; 4096];
    let n = file
        .read(&mut buf)
        .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
    buf.truncate(n);
    if buf.len() >= 0x40 && buf[0] == b'M' && buf[1] == b'Z' {
        let lfanew = u32::from_le_bytes([buf[0x3C], buf[0x3D], buf[0x3E], buf[0x3F]]) as usize;
        if let Some(need) = lfanew.checked_add(6)
            && need > buf.len()
            && need <= 1024 * 1024
        {
            buf.resize(need, 0);
            use std::io::Seek;
            file.seek(std::io::SeekFrom::Start(0))
                .map_err(|e| format!("Seek failed: {e}"))?;
            file.read_exact(&mut buf)
                .map_err(|e| format!("Failed to read PE header: {e}"))?;
        }
    }
    detect_pe_arch(&buf)
}

pub fn is_uwp_game_folder(folder: &Path) -> bool {
    let lower = folder.to_string_lossy().to_ascii_lowercase();
    if lower.contains("windowsapps") {
        return true;
    }
    folder.join("AppxManifest.xml").is_file() || folder.join("appxmanifest.xml").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn synthetic_pe(machine: u16) -> Vec<u8> {
        let mut buf = vec![0_u8; 0x90];
        buf[0] = b'M';
        buf[1] = b'Z';
        buf[0x3C..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        buf[0x80..0x84].copy_from_slice(b"PE\0\0");
        buf[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        buf
    }

    #[test]
    fn detects_x64_and_x86_pe_headers() {
        assert_eq!(detect_pe_arch(&synthetic_pe(0x8664)).unwrap(), PeArch::X64);
        assert_eq!(detect_pe_arch(&synthetic_pe(0x014C)).unwrap(), PeArch::X86);
    }

    #[test]
    fn rejects_invalid_or_truncated_pe() {
        assert!(detect_pe_arch(b"not a pe").is_err());
        assert!(detect_pe_arch(&[b'M', b'Z', 0, 0]).is_err());
        assert!(detect_pe_arch(&synthetic_pe(0xAA64)).is_err());
    }

    #[test]
    fn detects_pe_arch_from_file_on_disk() {
        let temp =
            std::env::temp_dir().join(format!("padbridge_pe_file_{}.exe", std::process::id()));
        std::fs::write(&temp, synthetic_pe(0x8664)).unwrap();
        assert_eq!(detect_exe_arch(&temp).unwrap(), PeArch::X64);
        let _ = std::fs::remove_file(&temp);
    }

    #[test]
    fn detects_uwp_windowsapps_paths_and_manifest() {
        assert!(is_uwp_game_folder(Path::new(
            "C:\\Program Files\\WindowsApps\\SomeGame"
        )));
        let temp = std::env::temp_dir().join(format!("padbridge_uwp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        assert!(!is_uwp_game_folder(&temp));
        std::fs::write(temp.join("AppxManifest.xml"), "<Package/>").unwrap();
        assert!(is_uwp_game_folder(&temp));
        let _ = std::fs::remove_dir_all(&temp);
    }
}
