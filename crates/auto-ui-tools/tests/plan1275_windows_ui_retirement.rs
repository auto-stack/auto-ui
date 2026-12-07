//! PLAN-1275 negative control tests for retired Windows UI/VM entrypoints.

#![cfg(windows)]

use std::process::Command;

#[test]
fn p1275_internal_vm_http_server_is_retired() {
    let tool = env!("CARGO_BIN_EXE_auto-ui-tool");
    let out = Command::new(tool)
        .args(["--internal-vm-http-server", "dummy.at"])
        .output()
        .expect("spawn auto-ui-tool");
    assert!(!out.status.success(), "--internal-vm-http-server must fail");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("ace.ui/vm-http-retired"),
        "expected ace.ui/vm-http-retired, got:\n{stderr}"
    );
}

#[test]
fn p1275_internal_vm_exec_requires_ace_engine_on_windows() {
    let tool = env!("CARGO_BIN_EXE_auto-ui-tool");

    let out_unset = Command::new(tool)
        .args(["--internal-vm-exec", "dummy.at"])
        .env_remove("AUTO_UI_ENGINE")
        .output()
        .expect("spawn auto-ui-tool");
    assert!(!out_unset.status.success(), "unset AUTO_UI_ENGINE must fail");
    let stderr_unset = String::from_utf8_lossy(&out_unset.stderr);
    assert!(
        stderr_unset.contains("ace.ui/vm-retired"),
        "expected ace.ui/vm-retired when unset, got:\n{stderr_unset}"
    );

    let out_vm = Command::new(tool)
        .args(["--internal-vm-exec", "dummy.at"])
        .env("AUTO_UI_ENGINE", "vm")
        .output()
        .expect("spawn auto-ui-tool");
    assert!(!out_vm.status.success(), "AUTO_UI_ENGINE=vm must fail");
    let stderr_vm = String::from_utf8_lossy(&out_vm.stderr);
    assert!(
        stderr_vm.contains("ace.ui/vm-retired"),
        "expected ace.ui/vm-retired when vm, got:\n{stderr_vm}"
    );
}
