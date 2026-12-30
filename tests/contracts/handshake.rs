use super::*;
#[test]
#[ignore = "Requiere procesos y sockets Unix reales fuera del verificador aislado. Usar --include-ignored."]
fn reject_before_database_open() {
    let h = host();
    let start = json!({"op":"start","project":Uuid::new_v4(),"thread":Uuid::new_v4(),"task":Uuid::new_v4()});
    assert_eq!(
        h.raw().version(json!({"op":"hello"}), 2)["code"],
        "incompatible_version"
    );
    assert_eq!(h.raw().call(start.clone())["code"], "hello_required");
    let mut client = h.raw();
    let ready = client
        .call(json!({"op":"negotiate","requested":{"desktop":["computer_use"],"engine":["git"]}}));
    assert_eq!(ready["capabilities"], json!([]));
    assert_eq!(client.call(start)["code"], "permission_denied");
    assert_eq!(
        client.call(json!({"op":"hello"}))["code"],
        "already_negotiated"
    );
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
}

#[test]
fn error_code_wire_contract() {
    use legion_protocol::{ErrorCode, Reply};

    let cases = [
        (ErrorCode::InvalidRequest, "invalid_request"),
        (ErrorCode::IncompatibleVersion, "incompatible_version"),
        (ErrorCode::AlreadyNegotiated, "already_negotiated"),
        (ErrorCode::HelloRequired, "hello_required"),
        (ErrorCode::PermissionDenied, "permission_denied"),
        (ErrorCode::InvalidCursor, "invalid_cursor"),
        (ErrorCode::TaskConflict, "task_conflict"),
        (ErrorCode::UnknownTask, "unknown_task"),
        (ErrorCode::NotActive, "not_active"),
        (ErrorCode::NotCompleted, "not_completed"),
        (ErrorCode::ConnectionLimit, "connection_limit"),
        (ErrorCode::ProfileBusy, "profile_busy"),
        (ErrorCode::UnknownProject, "unknown_project"),
        (
            ErrorCode::ProjectIdentityConflict,
            "project_identity_conflict",
        ),
        (ErrorCode::InvalidTransition, "invalid_transition"),
        (ErrorCode::StorageError, "storage_error"),
        (ErrorCode::MemoryConflict, "memory_conflict"),
        (ErrorCode::ClockStartFailed, "clock_start_failed"),
        (ErrorCode::GitIndexLocked, "git_index_locked"),
        (ErrorCode::PatchConflict, "patch_conflict"),
        (ErrorCode::ApprovalRequired, "approval_required"),
        (ErrorCode::OperationUncertain, "operation_uncertain"),
        (ErrorCode::InternalError, "internal_error"),
    ];

    for (code, wire) in cases {
        assert_eq!(code.as_str(), wire);
        assert_eq!(code.to_string(), wire);

        let reply = Reply::error(code);
        let expected_json = format!(r#"{{"type":"error","code":"{wire}"}}"#);
        assert_eq!(serde_json::to_string(&reply).unwrap(), expected_json);

        let decoded: Reply = serde_json::from_str(&expected_json).unwrap();
        match decoded {
            Reply::Error { code: decoded_code } => assert_eq!(decoded_code, code),
            _ => panic!("expected Reply::Error"),
        }
    }
}

#[test]
#[ignore = "Host real y sockets Unix"]
fn connection_limit_is_typed_and_capacity_returns() {
    use legion_protocol::ErrorCode;
    let h = host();
    let mut clients: Vec<_> = (0..32).map(|_| h.connect()).collect();
    let busy = h.raw().call(json!({"op":"hello"}));
    assert_eq!(busy["code"], "connection_limit");
    let err = legion_client::unix::diagnose(h.dir.path(), None, false).unwrap_err();
    assert_eq!(
        err.downcast_ref::<ErrorCode>(),
        Some(&ErrorCode::ConnectionLimit)
    );
    let mut silent = h.raw();
    let frame = line(&mut silent.stream).unwrap().unwrap();
    let resp: Response = serde_json::from_slice(&frame).unwrap();
    assert!(resp.request.is_none());
    assert_eq!(serde_json::to_value(resp.result).unwrap(), busy);
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
    drop(clients.pop());
    let start = std::time::Instant::now();
    loop {
        let reply = h.raw().call(json!({"op":"hello"}));
        if reply["pid"] == h.child.id() {
            break;
        }
        assert_eq!(reply["code"], "connection_limit");
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(20));
    }
}
