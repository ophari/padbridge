use std::fs;
use std::path::Path;

use crate::config::{CURRENT_SCHEMA_VERSION, ConfigError};
use crate::game::GameEntry;

pub fn parse_games_list_str(file_name: &str, text: &str) -> Result<Vec<GameEntry>, ConfigError> {
    let clean = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if clean.trim().is_empty() {
        return Ok(Vec::new());
    }

    let mut schema_seen = false;
    let mut current: Option<PartialGame> = None;
    let mut games = Vec::new();

    for (idx, raw_line) in clean.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if !schema_seen {
                return Err(ConfigError::new(
                    file_name,
                    line_no,
                    "Missing mandatory 'schema = 1' before first section",
                ));
            }
            if let Some(prev) = current.take() {
                games.push(prev.finish(file_name)?);
            }
            let sec = &line[1..line.len() - 1];
            if !sec.starts_with("game.") {
                return Err(ConfigError::new(
                    file_name,
                    line_no,
                    format!("Unknown section '[{sec}]'"),
                ));
            }
            current = Some(PartialGame {
                line: line_no,
                ..Default::default()
            });
            continue;
        }

        let Some((k_raw, v_raw)) = line.split_once('=') else {
            return Err(ConfigError::new(
                file_name,
                line_no,
                "Expected 'key = value' or '[game.<n>]'",
            ));
        };
        let key = k_raw.trim();
        let val = v_raw.trim();

        let Some(active) = current.as_mut() else {
            if key != "schema" {
                return Err(ConfigError::new(
                    file_name,
                    line_no,
                    format!("Expected 'schema = 1', got '{key}'"),
                ));
            }
            let ver = val.parse::<u32>().map_err(|_| {
                ConfigError::new(file_name, line_no, format!("Invalid schema '{val}'"))
            })?;
            if ver == 0 || ver > CURRENT_SCHEMA_VERSION {
                return Err(ConfigError::new(
                    file_name,
                    line_no,
                    format!("Unsupported schema {ver}"),
                ));
            }
            schema_seen = true;
            continue;
        };

        match key {
            "name" => active.name = Some(val.to_string()),
            "folder" => active.folder = Some(val.to_string()),
            "exe" => {
                if !val.is_empty() {
                    active.exe = Some(val.to_string());
                }
            }
            "arch" => {
                if val != "x64" && val != "x86" {
                    return Err(ConfigError::new(
                        file_name,
                        line_no,
                        format!("arch must be 'x64' or 'x86' (got '{val}')"),
                    ));
                }
                active.arch = Some(val.to_string());
            }
            "dll" => active.dll = Some(val.to_string()),
            "installed_at" => active.installed_at = Some(val.to_string()),
            "installed_files" => {
                active.installed_files = val
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "has_anticheat" => {
                active.has_anticheat = match val {
                    "true" => Some(true),
                    "false" => Some(false),
                    "unknown" => None,
                    _ => {
                        return Err(ConfigError::new(
                            file_name,
                            line_no,
                            format!(
                                "has_anticheat must be 'true', 'false', or 'unknown' (got '{val}')"
                            ),
                        ));
                    }
                };
            }
            _ => {
                return Err(ConfigError::new(
                    file_name,
                    line_no,
                    format!("Unknown key '{key}' in games.list"),
                ));
            }
        }
    }

    if let Some(last) = current {
        games.push(last.finish(file_name)?);
    }

    Ok(games)
}

pub fn serialize_games_list(games: &[GameEntry]) -> String {
    let mut out = String::new();
    out.push_str("# PadBridge installed games list\n");
    out.push_str(&format!("schema = {CURRENT_SCHEMA_VERSION}\n"));
    for (idx, g) in games.iter().enumerate() {
        out.push_str(&format!("\n[game.{idx}]\n"));
        out.push_str(&format!("name = {}\n", g.name));
        out.push_str(&format!("folder = {}\n", g.folder_path));
        if let Some(exe) = &g.exe_path
            && !exe.is_empty()
        {
            out.push_str(&format!("exe = {exe}\n"));
        }
        out.push_str(&format!("arch = {}\n", g.arch));
        out.push_str(&format!("dll = {}\n", g.dll_name));
        out.push_str(&format!("installed_at = {}\n", g.installed_date));
        if !g.installed_files.is_empty() {
            out.push_str(&format!(
                "installed_files = {}\n",
                g.installed_files.join(", ")
            ));
        }
        if let Some(ac) = g.has_anticheat {
            out.push_str(&format!("has_anticheat = {ac}\n"));
        }
    }
    out
}

pub fn load_games_list(path: &Path) -> Result<Vec<GameEntry>, ConfigError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let label = path.display().to_string();
    let text = fs::read_to_string(path)
        .map_err(|e| ConfigError::new(&label, 1, format!("Failed to read games list: {e}")))?;
    parse_games_list_str(&label, &text)
}

pub fn save_games_list(path: &Path, games: &[GameEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }
    fs::write(path, serialize_games_list(games))
        .map_err(|e| format!("Failed to write '{}': {e}", path.display()))
}

#[derive(Default)]
struct PartialGame {
    line: usize,
    name: Option<String>,
    folder: Option<String>,
    exe: Option<String>,
    arch: Option<String>,
    dll: Option<String>,
    installed_at: Option<String>,
    installed_files: Vec<String>,
    has_anticheat: Option<bool>,
}

impl PartialGame {
    fn finish(self, file_name: &str) -> Result<GameEntry, ConfigError> {
        let name = self
            .name
            .ok_or_else(|| ConfigError::new(file_name, self.line, "Missing 'name'"))?;
        let folder_path = self
            .folder
            .ok_or_else(|| ConfigError::new(file_name, self.line, "Missing 'folder'"))?;
        let arch = self
            .arch
            .ok_or_else(|| ConfigError::new(file_name, self.line, "Missing 'arch'"))?;
        let dll_name = self
            .dll
            .ok_or_else(|| ConfigError::new(file_name, self.line, "Missing 'dll'"))?;
        let installed_date = self
            .installed_at
            .ok_or_else(|| ConfigError::new(file_name, self.line, "Missing 'installed_at'"))?;
        // Intentional filename (not a typo): `installer.rs` writes the per-game standalone
        // profile as `padbridge.padbridge` (using the `.padbridge` profile extension scanned
        // by `padbridge-proxy/src/standalone.rs::find_local_profile`).
        let installed_files = if self.installed_files.is_empty() {
            vec![dll_name.clone(), "padbridge.padbridge".to_string()]
        } else {
            self.installed_files
        };
        Ok(GameEntry {
            name,
            folder_path,
            exe_path: self.exe,
            arch,
            dll_name,
            installed_date,
            installed_files,
            has_anticheat: self.has_anticheat,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_games_list() {
        let list = vec![
            GameEntry {
                name: "Hades".to_string(),
                folder_path: "C:\\Games\\Hades".to_string(),
                exe_path: Some("C:\\Games\\Hades\\Hades.exe".to_string()),
                arch: "x64".to_string(),
                dll_name: "xinput1_3.dll".to_string(),
                installed_date: "2026-11-28".to_string(),
                installed_files: vec![
                    "xinput1_3.dll".to_string(),
                    "padbridge.padbridge".to_string(),
                ],
                has_anticheat: Some(false),
            },
            GameEntry {
                name: "Celeste".to_string(),
                folder_path: "C:\\Games\\Celeste".to_string(),
                exe_path: None,
                arch: "x86".to_string(),
                dll_name: "xinput1_3.dll".to_string(),
                installed_date: "2026-11-28".to_string(),
                installed_files: vec!["xinput1_3.dll".to_string()],
                has_anticheat: None,
            },
            GameEntry {
                name: "OnlineShooter".to_string(),
                folder_path: "C:\\Games\\OnlineShooter".to_string(),
                exe_path: Some("C:\\Games\\OnlineShooter\\Shooter.exe".to_string()),
                arch: "x64".to_string(),
                dll_name: "xinput1_4.dll".to_string(),
                installed_date: "2026-11-28".to_string(),
                installed_files: vec!["xinput1_4.dll".to_string()],
                has_anticheat: Some(true),
            },
        ];

        let serialized = serialize_games_list(&list);
        let parsed = parse_games_list_str("games.list", &serialized).unwrap();
        assert_eq!(parsed, list);
    }

    #[test]
    fn legacy_games_list_without_anticheat_parses_as_unknown() {
        let legacy = "\
schema = 1
[game.0]
name = OldEntry
folder = C:\\Games\\OldEntry
arch = x64
dll = xinput1_3.dll
installed_at = 2026-11-28
";
        let parsed = parse_games_list_str("games.list", legacy).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].exe_path, None);
        assert_eq!(parsed[0].has_anticheat, None);
    }

    #[test]
    fn rejects_invalid_games_list_entries() {
        let err = parse_games_list_str("games.list", "schema = 9\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err2 =
            parse_games_list_str("games.list", "schema = 1\n[game.0]\narch = arm64\n").unwrap_err();
        assert_eq!(err2.line, 3);
        let err3 = parse_games_list_str(
            "games.list",
            "schema = 1\n[game.0]\nhas_anticheat = maybe\n",
        )
        .unwrap_err();
        assert_eq!(err3.line, 3);
    }
}
