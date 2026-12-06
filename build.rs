fn main() {
    // Embeds app.rc (icon + version info) into the executable.
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/phoenix-proxy.ico");
    // compile() panics on failure, so the returned handle is only discarded
    // to satisfy #[must_use]; it is not an error being swallowed.
    let _ = embed_resource::compile("app.rc", embed_resource::NONE);
}
