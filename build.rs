// Embeds the app icon into xhair.exe (Explorer, taskbar, tray).
fn main() {
    embed_resource::compile("xhair.rc", embed_resource::NONE).manifest_optional().unwrap();
}
