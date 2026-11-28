mod parser;
mod sections;
mod serialize;
mod store;
mod values;

#[cfg(test)]
mod tests;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

pub use crate::ini::ConfigError;
pub use parser::parse_profile_str;
pub use serialize::serialize_profile;
pub use store::{
    ProfileScanResult, find_matching_profile, find_matching_profile_with_warnings,
    parse_profile_file, profile_filename_for_device, save_profile_file,
};
