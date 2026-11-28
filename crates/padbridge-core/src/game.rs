#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameEntry {
    pub name: String,
    pub folder_path: String,
    pub arch: String,
    pub dll_name: String,
    pub installed_date: String,
    pub installed_files: Vec<String>,
}
