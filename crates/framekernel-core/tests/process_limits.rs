use framekernel_core::process;
use std::{
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn kills_process_after_timeout() {
    let started = Instant::now();
    let result = process::run(
        Command::new("python3").args(["-c", "import time; time.sleep(2)"]),
        Duration::from_millis(100),
        1024,
    );
    assert!(result.unwrap_err().to_string().contains("timed out"));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn rejects_unbounded_output() {
    let result = process::run(
        Command::new("python3").args(["-c", "print('x'*1000)"]),
        Duration::from_secs(2),
        100,
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("output exceeded limit")
    );
}
