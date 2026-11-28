mod parser;
mod sections;
mod serialize;
mod store;
mod values;

#[cfg(test)]
mod tests;

use std::fmt;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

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

pub use parser::parse_profile_str;
pub use serialize::serialize_profile;
pub use store::{
    find_matching_profile, parse_profile_file, profile_filename_for_device, save_profile_file,
};
