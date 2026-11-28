use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl ConfigError {
    pub fn new(file: impl Into<String>, line: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IniEvent<'a> {
    Section {
        line: usize,
        name: &'a str,
    },
    KeyValue {
        line: usize,
        key: &'a str,
        value: &'a str,
    },
}

pub struct IniLines<'a> {
    file_name: &'a str,
    lines: std::iter::Enumerate<std::str::Lines<'a>>,
}

pub fn parse_ini<'a>(file_name: &'a str, text: &'a str) -> IniLines<'a> {
    let clean = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    IniLines {
        file_name,
        lines: clean.lines().enumerate(),
    }
}

impl<'a> Iterator for IniLines<'a> {
    type Item = Result<IniEvent<'a>, ConfigError>;

    fn next(&mut self) -> Option<Self::Item> {
        for (idx, raw_line) in self.lines.by_ref() {
            let line_no = idx + 1;
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            return Some(parse_non_empty_line(self.file_name, line_no, line));
        }
        None
    }
}

fn parse_non_empty_line<'a>(
    file_name: &str,
    line_no: usize,
    line: &'a str,
) -> Result<IniEvent<'a>, ConfigError> {
    if line.starts_with('[') && line.ends_with(']') {
        return Ok(IniEvent::Section {
            line: line_no,
            name: &line[1..line.len() - 1],
        });
    }

    let Some((raw_k, raw_v)) = line.split_once('=') else {
        return Err(ConfigError::new(
            file_name,
            line_no,
            "Expected 'key = value' or '[section]'",
        ));
    };
    let key = raw_k.trim();
    let value = raw_v.trim();
    if key.is_empty() {
        return Err(ConfigError::new(file_name, line_no, "Empty key name"));
    }

    Ok(IniEvent::KeyValue {
        line: line_no,
        key,
        value,
    })
}

pub fn parse_schema_version(
    file_name: &str,
    line: usize,
    value: &str,
    max_version: u32,
) -> Result<u32, ConfigError> {
    let ver = value.parse::<u32>().map_err(|_| {
        ConfigError::new(file_name, line, format!("Invalid schema version '{value}'"))
    })?;
    if ver == 0 || ver > max_version {
        return Err(ConfigError::new(
            file_name,
            line,
            format!("Unsupported schema version {ver}; supported version is {max_version}"),
        ));
    }
    Ok(ver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_bom_skips_comments_and_parses_sections_and_entries() {
        let input = "\u{FEFF}# header comment\r\n\
            \r\n\
            schema = 1\r\n\
            [device]\r\n\
            name = Pad = Pro\r\n";

        let events: Vec<IniEvent<'_>> = parse_ini("test.ini", input)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        assert_eq!(
            events,
            vec![
                IniEvent::KeyValue {
                    line: 3,
                    key: "schema",
                    value: "1",
                },
                IniEvent::Section {
                    line: 4,
                    name: "device",
                },
                IniEvent::KeyValue {
                    line: 5,
                    key: "name",
                    value: "Pad = Pro",
                },
            ]
        );
    }

    #[test]
    fn reports_file_and_line_for_malformed_lines() {
        let missing_eq = parse_ini("bad.ini", "schema = 1\nnot_an_entry\n")
            .collect::<Result<Vec<_>, _>>()
            .unwrap_err();
        assert_eq!(missing_eq.file, "bad.ini");
        assert_eq!(missing_eq.line, 2);

        let empty_key = parse_ini("bad.ini", "\n\n  = value\n")
            .collect::<Result<Vec<_>, _>>()
            .unwrap_err();
        assert_eq!(empty_key.file, "bad.ini");
        assert_eq!(empty_key.line, 3);
    }

    #[test]
    fn validates_schema_version_bounds() {
        assert_eq!(parse_schema_version("f.ini", 1, "1", 1).unwrap(), 1);
        assert_eq!(
            parse_schema_version("f.ini", 2, "0", 1).unwrap_err().line,
            2
        );
        assert_eq!(
            parse_schema_version("f.ini", 3, "2", 1).unwrap_err().line,
            3
        );
        assert_eq!(
            parse_schema_version("f.ini", 4, "abc", 1).unwrap_err().line,
            4
        );
    }
}
