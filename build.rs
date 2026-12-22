fn main() {
    println!("cargo:rerun-if-changed=assets");
    winresource::WindowsResource::new()
        .set_icon_with_id("assets/fiscaldoc.ico", "1")
        .set_manifest_file("assets/app.manifest")
        .set_language(0x0416)
        .set("CompanyName", "xp3z41x")
        .set("ProductName", "FiscalDoc")
        .set("FileDescription", "FiscalDoc")
        .set("Comments", "Visualizador e impressor de documentos fiscais eletrônicos")
        .set("OriginalFilename", "fiscaldoc.exe")
        .set("InternalName", "fiscaldoc")
        .compile()
        .expect("resource compiler");
}
