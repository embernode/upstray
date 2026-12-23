//! Runs the QML component tests in tests/qml with Qt's own test runner, which
//! ships with qt6-declarative.

use std::process::Command;

#[test]
fn qml_components() {
    let root = env!("CARGO_MANIFEST_DIR");
    let output = Command::new("/usr/lib/qt6/bin/qmltestrunner")
        .args(["-input", &format!("{root}/tests/qml")])
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QT_QUICK_CONTROLS_STYLE", "Basic")
        .output()
        .expect("qmltestrunner from qt6-declarative");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
