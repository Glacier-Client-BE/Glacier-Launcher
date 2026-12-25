use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum InjectionError {
    #[error("This only works on Windows.")]
    Unsupported,
}

pub type Result<T> = std::result::Result<T, InjectionError>;

pub fn inject_dll(_process_id: u32, _dll_path: &Path, _verify: bool) -> Result<()> {
    Err(InjectionError::Unsupported)
}
pub fn activate_application(_aumid: &str, _arguments: Option<&str>) -> Result<u32> {
    Err(InjectionError::Unsupported)
}
pub fn find_process_by_name(_exe_name: &str) -> Option<u32> {
    None
}
pub fn find_processes_by_name(_exe_name: &str) -> Vec<u32> {
    Vec::new()
}
pub fn process_package_family_name(_process_id: u32) -> Option<String> {
    None
}
pub fn is_target_window_visible(_process_id: u32, _class_name: &str) -> bool {
    false
}
pub fn process_is_alive(_process_id: u32) -> bool {
    false
}
pub fn process_start_time_unix(_process_id: u32) -> Option<u64> {
    None
}
pub fn set_launcher_background_priority(_background: bool) -> bool {
    false
}
pub fn wait_for_process_exit(_process_id: u32) {}
pub fn set_prevent_suspend(_prevent: bool) {}
pub fn kill_processes_by_name(_exe_name: &str) {}
