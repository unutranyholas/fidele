fn main() {
    // GPUI takes the icon of a window from the program.
    #[cfg(windows)]
    {
        const ICON: &str = "packaging/icon.ico";
        println!("cargo:rerun-if-changed={ICON}");
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .compile()
            .expect("the icon can't be put in the program");
    }
}
