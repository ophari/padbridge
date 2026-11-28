#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameEntry {
    pub name: String,
    pub folder_path: String,
    pub exe_path: Option<String>,
    pub arch: String,
    pub dll_name: String,
    pub installed_date: String,
    pub installed_files: Vec<String>,
    pub has_anticheat: Option<bool>,
}
