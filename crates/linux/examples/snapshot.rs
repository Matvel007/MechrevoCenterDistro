fn main() {
    let mut monitor = mechrevo_linux::Monitor::default();
    monitor.snapshot();
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!(
        "{}",
        serde_json::to_string_pretty(&monitor.snapshot()).unwrap()
    );
}
