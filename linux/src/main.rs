//! LazyPoe2 on Linux: upstream's app (../src-tauri/src, compiled as it is), started once the
//! platform has chosen its mode, before GTK.

fn main() {
    lazypoe2_platform::prepare();
    lazy_poe2_lib::run()
}
