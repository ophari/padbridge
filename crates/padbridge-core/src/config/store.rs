use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{ConfigError, parse_profile_str, serialize_profile};
use crate::mapping::MappingProfile;
use crate::state::DeviceInfo;

pub fn parse_profile_file(path: &Path) -> Result<MappingProfile, ConfigError> {
    let file_label = path.display().to_string();
    let content = fs::read_to_string(path).map_err(|err| {
        ConfigError::new(
            &file_label,
            1,
            format!("Failed to read profile file: {err}"),
        )
    })?;
    parse_profile_str(&file_label, &content)
}

pub fn save_profile_file(path: &Path, profile: &MappingProfile) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    let body = serialize_profile(profile);
    fs::write(path, body).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

pub fn profile_filename_for_device(dev: &DeviceInfo) -> String {
    let slug = slugify_device_name(&dev.name);
    let guid_tag = guid_prefix(&dev.guid);
    if guid_tag.is_empty() {
        format!("{slug}-{:04x}-{:04x}.padbridge", dev.vid, dev.pid)
    } else {
        format!(
            "{slug}-{:04x}-{:04x}-{guid_tag}.padbridge",
            dev.vid, dev.pid
        )
    }
}

#[derive(Clone, Debug)]
pub struct ProfileScanResult {
    pub matched: Option<(PathBuf, MappingProfile)>,
    pub warnings: Vec<ConfigError>,
}

pub fn find_matching_profile_with_warnings(dir: &Path, dev: &DeviceInfo) -> ProfileScanResult {
    let mut warnings = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return ProfileScanResult {
            matched: None,
            warnings,
        };
    };
    let mut best: Option<(u8, PathBuf, MappingProfile)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("padbridge") {
            continue;
        }
        let profile = match parse_profile_file(&path) {
            Ok(p) => p,
            Err(err) => {
                warnings.push(err);
                continue;
            }
        };
        let score = profile_match_score(&profile, dev);
        if score > 0 && best.as_ref().is_none_or(|(best_s, _, _)| score > *best_s) {
            best = Some((score, path, profile));
        }
    }

    ProfileScanResult {
        matched: best.map(|(_, path, profile)| (path, profile)),
        warnings,
    }
}

pub fn find_matching_profile(dir: &Path, dev: &DeviceInfo) -> Option<(PathBuf, MappingProfile)> {
    find_matching_profile_with_warnings(dir, dev).matched
}

fn slugify_device_name(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("controller");
    }
    slug
}

fn guid_prefix(guid: &str) -> String {
    guid.chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn profile_match_score(profile: &MappingProfile, dev: &DeviceInfo) -> u8 {
    if !dev.guid.is_empty()
        && !profile.device_guid.is_empty()
        && profile.device_guid.eq_ignore_ascii_case(&dev.guid)
    {
        3
    } else if profile.device_vid == dev.vid
        && profile.device_pid == dev.pid
        && profile.device_name.eq_ignore_ascii_case(&dev.name)
    {
        2
    } else if dev.vid != 0 && profile.device_vid == dev.vid && profile.device_pid == dev.pid {
        1
    } else {
        0
    }
}
