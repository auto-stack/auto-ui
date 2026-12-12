//! PLAN-062 T-03 —— Linux 本地 IPC 双进程证据（UDS + mmap 段 + claim）。
//!
//! 走 lib 单元测试（`--lib`）：集成测试目标会因 dev-deps 特性合并要求
//! `ace-bridge` 而无法在 Linux 编译（见计划 062 §9）。双进程用测试二进制
//! 自我再执行（`OS062_LINUX_IPC_CHILD` 分流）。
#![cfg(all(test, unix))]

use super::message::{ControlMsg, ProtocolMsg};
use super::shm::SharedFrameBuffer;
use super::transport::{self, Transport, TransportError};
use super::{linux_ipc};

const CHILD_ENV: &str = "OS062_LINUX_IPC_CHILD";
const MOD: &str = "ui::desktop_protocol::linux_ipc_tests";

fn unique_name(tag: &str) -> String {
    format!(
        "os062-t03-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

fn child_name() -> Option<String> {
    std::env::var(CHILD_ENV).ok()
}

fn spawn_child(name: &str, test: &str) -> std::process::Child {
    let exe = std::env::current_exe().expect("current_exe");
    std::process::Command::new(exe)
        .args(["--exact", &format!("{MOD}::{test}"), "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, name)
        .spawn()
        .expect("spawn child")
}

fn wait_child(mut child: std::process::Child) {
    let status = child.wait().expect("wait child");
    assert!(status.success(), "child test failed: {status:?}");
}

fn recv_one(end: &mut dyn Transport) -> ProtocolMsg {
    for _ in 0..2000 {
        if let Some(r) = end.recv_wait(1) {
            return r.expect("decode");
        }
    }
    panic!("no message within 2s");
}

#[test]
fn uds_two_process_roundtrip() {
    let guard = child_name();
    let name = guard.clone().unwrap_or_else(|| unique_name("rt"));

    if guard.is_some() {
        let mut end = transport::connect(&name, 5000).expect("child connect");
        match recv_one(end.as_mut()) {
            ProtocolMsg::Control(ControlMsg::Close { wid }) => assert_eq!(wid, 7),
            other => panic!("unexpected: {other:?}"),
        }
        end.send(&ProtocolMsg::Control(ControlMsg::Focus { wid: 7, focused: true }))
            .expect("child send");
        return;
    }

    let server = transport::listen(&name).expect("listen");
    let child = spawn_child(&name, "uds_two_process_roundtrip");
    let mut server_end = server.wait_connect().expect("wait_connect");
    server_end
        .send(&ProtocolMsg::Control(ControlMsg::Close { wid: 7 }))
        .expect("send close");
    match recv_one(server_end.as_mut()) {
        ProtocolMsg::Control(ControlMsg::Focus { wid, focused }) => {
            assert_eq!((wid, focused), (7, true));
        }
        other => panic!("unexpected: {other:?}"),
    }
    wait_child(child);
}

#[test]
fn segment_two_process_share() {
    let guard = child_name();
    let name = guard.clone().unwrap_or_else(|| unique_name("seg"));

    if guard.is_some() {
        let buf = SharedFrameBuffer::open(&name, 2, 4096).expect("child open segment");
        buf.write_slot(1, b"hello-from-child").expect("child write slot");
        return;
    }

    let buf = SharedFrameBuffer::create(&name, 2, 4096).expect("create segment");
    let child = spawn_child(&name, "segment_two_process_share");
    wait_child(child);
    assert_eq!(buf.read_slot(1).expect("read slot"), b"hello-from-child");
}

#[test]
fn claim_is_single_instance() {
    let name = unique_name("claim");
    let first = transport::try_claim_pipe(&name).expect("first claim");
    match transport::try_claim_pipe(&name) {
        Err(TransportError::Io(msg)) => assert_eq!(msg, transport::CLAIM_DENIED_MARKER),
        _other => panic!("second claim must be denied, got another claim"),
    }
    drop(first);
    transport::try_claim_pipe(&name).expect("claim released on drop");
}

#[test]
fn stale_socket_is_reclaimed_and_live_listener_is_not() {
    let guard = child_name();
    let name = guard.clone().unwrap_or_else(|| unique_name("stale"));

    if guard.is_some() {
        // 子进程：宿主正持有活动监听者，跨进程 listen 必须失败（不得摘除）。
        match transport::listen(&name) {
            Err(_) => std::process::exit(0),
            Ok(_) => {
                eprintln!("cross-process listen unexpectedly succeeded");
                std::process::exit(1);
            }
        }
    }

    let live = transport::listen(&name).expect("first listen");
    // 同进程同名 listen 共享底层 socket（Windows 多实例等价），不算冲突。
    let shared = transport::listen(&name).expect("same-process listen shares");
    drop(shared);
    wait_child(spawn_child(&name, "stale_socket_is_reclaimed_and_live_listener_is_not"));
    drop(live);
    // 监听者全部释放后，socket 文件残留 → 重 bind 时按陈旧 socket 回收。
    let _reclaimed = transport::listen(&name).expect("reclaim stale socket");
}

#[test]
fn segment_length_overrun_is_rejected_before_mmap() {
    let name = unique_name("overrun");
    let buf = SharedFrameBuffer::create(&name, 2, 4096).expect("create");
    drop(buf);
    let path = linux_ipc::seg_path(&name).expect("path");
    let f = linux_ipc::open_private(&path, true).expect("create small file");
    f.set_len(4096).expect("set len");
    drop(f);
    match SharedFrameBuffer::open(&name, 2, 4096 * 2) {
        Err(TransportError::Io(msg)) => assert!(msg.contains("declared"), "unexpected: {msg}"),
        _other => panic!("overrun must be rejected, got an opened segment"),
    }
    let _ = std::fs::remove_file(path);
}
