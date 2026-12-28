fn main() {
    if let Err(e) = awback::run() {
        eprintln!("ERROR: {e:#}");
        std::process::exit(1);
    }
}
