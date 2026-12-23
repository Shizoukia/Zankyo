use super::*;

#[test]
fn startup_is_an_argument_vector() {
    let agent = launch_agent("/Applications/A & B<1>.app/Contents/MacOS/zankyo");
    assert!(agent.contains("A &amp; B&lt;1&gt;"));
    assert!(agent.contains("zankyo</string><string>--tray"));
}
