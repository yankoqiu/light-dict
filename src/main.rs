#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod ui;
fn main() {
    #[cfg(windows)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--ocr-worker")
    {
        light_dict::platform::native::worker();
        return;
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--smoke-test")
    {
        app::smoke_test();
        return;
    }
    #[cfg(windows)]
    let name = "LightDict-Desktop-1";
    #[cfg(target_os = "macos")]
    let name = &light_dict::data_dir()
        .expect("LightDict directory")
        .join("instance.lock")
        .to_string_lossy()
        .into_owned();
    let Ok(instance) = single_instance::SingleInstance::new(name) else {
        return;
    };
    if instance.is_single() {
        app::run();
    }
}
