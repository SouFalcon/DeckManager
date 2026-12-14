fn main() {
    // Official editor branding is optional. Public builds use the studio artwork by default.
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for name in ["ani","deck","effect","film","grid","pdf","photo","sound","vector","word"] {
        let path=format!("src/art/editors/{name}craft.webp");
        let src=if std::path::Path::new(&path).is_file(){&path}else{"src/art/craft.webp"};
        std::fs::copy(src,out.join(format!("{name}craft.webp"))).unwrap();
    }

    tauri_winres::WindowsResource::new()
        .set_icon("DeckManager.ico")
        .set("ProductName", "DeckManager")
        .set("FileDescription", "DeckManager")
        .compile()
        .unwrap();
}
