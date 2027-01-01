//! The stop the web app still sends when it crashes
use super::*;

/// what a crash of the web app still sends: nothing while the laser rests, its own stop while it works
#[test]
fn a_crash_has_the_right_stop_at_hand() {
    let mut l = laser::Laser::default();
    assert!(l.crash_stop().is_empty());
    l.attach(Box::new(Deaf), false);
    assert!(l.crash_stop().is_empty(), "connected, at rest");
    l.set_job(laser::Job::Running);
    assert_eq!(l.crash_stop(), [vec![b'!', 0x18]]);
    l.marlin = true;
    assert!(l.crash_stop()[0].starts_with(b"M410\nM5"));
}
struct Deaf;
impl laser::Link for Deaf {
    fn send(&mut self, _: &[u8]) {}
    fn recv(&mut self) -> Vec<u8> {
        Vec::new()
    }
    fn name(&self) -> String {
        "deaf".into()
    }
}
