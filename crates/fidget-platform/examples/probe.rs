//! Prints what the platform layer sees, and checks whether a zero-pixel
//! move and a real move reset the idle timer. Don't touch the mouse while
//! it runs: `cargo run -p fidget-platform --example probe`
use std::thread::sleep;
use std::time::Duration;

fn main() {
    let mut p = fidget_platform::native();
    println!("permission: {:?}", p.move_permission());
    println!("pointer:    {:?}", p.pointer());
    println!("screen:     {:?}", p.screen_at(None));
    println!("battery:    {:?}", p.battery());
    println!("idle:       {:?}", p.idle_time());
    sleep(Duration::from_secs(2));
    let before = p.idle_time();
    p.nudge().unwrap();
    sleep(Duration::from_millis(200));
    println!("nudge:      idle {before:?} -> {:?}", p.idle_time());
    sleep(Duration::from_secs(2));
    let before = p.idle_time();
    p.move_by(5, 0).unwrap();
    sleep(Duration::from_millis(20));
    p.move_by(-5, 0).unwrap();
    sleep(Duration::from_millis(200));
    println!(
        "move:       idle {before:?} -> {:?}, pointer {:?}",
        p.idle_time(),
        p.pointer()
    );
    p.hold_awake(true).unwrap();
    println!("holding; see `pmset -g assertions | grep Fidget`");
    sleep(Duration::from_secs(1));
    let out = std::process::Command::new("pmset")
        .args(["-g", "assertions"])
        .output()
        .unwrap();
    for l in String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("Fidget"))
    {
        println!("  {l}");
    }
    p.release_awake();
}
