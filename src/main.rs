fn main() {
    if let Err(e) = wimback::run() {
        eprintln!("ERROR: {e:#}");
        std::process::exit(1);
    }
}
