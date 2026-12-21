// Puts the Emulsion icon and name into emulsion.exe (Task Manager, Explorer, tray).
fn main() {
    #[cfg(windows)]
    embed_resource::compile("emulsion.rc", embed_resource::NONE);
}
