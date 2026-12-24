use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Output, Stdio};

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_llmlb")
}

fn isolated_command(temp_dir: &tempfile::TempDir) -> Command {
    let mut command = Command::new(bin_path());
    // Lock files live under the child's OS temporary directory. Keep these CLI
    // probes away from locks belonging to real servers or parallel test suites.
    command
        .env("TMPDIR", temp_dir.path())
        .env("TMP", temp_dir.path())
        .env("TEMP", temp_dir.path());
    command
}

fn unique_test_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("failed to reserve test port");
    let port = listener
        .local_addr()
        .expect("failed to read test port")
        .port();
    drop(listener);
    port
}

#[test]
fn status_subcommand_succeeds_for_unused_port() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let port = unique_test_port();
    let output = isolated_command(&temp_dir)
        .args(["status", "--port", &port.to_string()])
        .output()
        .expect("failed to run llmlb status");

    assert!(
        output.status.success(),
        "status should exit successfully for unused port"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("No server running on port") || stdout.contains("No active server on port"),
        "unexpected status stdout: {stdout}"
    );
}

#[test]
fn stop_subcommand_succeeds_for_unused_port() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let port = unique_test_port();
    let output = isolated_command(&temp_dir)
        .args(["stop", "--port", &port.to_string(), "--timeout", "1"])
        .output()
        .expect("failed to run llmlb stop");

    assert!(
        output.status.success(),
        "stop should exit successfully when no server is running"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("No server running on port"),
        "unexpected stop stdout: {stdout}"
    );
}

#[test]
fn internal_rollback_subcommand_fails_without_backup() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let nonexistent_pid = (u32::MAX - 1).to_string();
    let target = temp_dir.path().join("llmlb-target");
    let backup = temp_dir.path().join("missing.bak");
    let args_file = temp_dir.path().join("args.json");
    std::fs::write(&args_file, r#"{"args":[],"cwd":""}"#).expect("failed to write args file");

    let output = isolated_command(&temp_dir)
        .args([
            "__internal",
            "rollback",
            "--old-pid",
            nonexistent_pid.as_str(),
            "--target",
            target.to_string_lossy().as_ref(),
            "--backup",
            backup.to_string_lossy().as_ref(),
            "--args-file",
            args_file.to_string_lossy().as_ref(),
        ])
        .output()
        .expect("failed to run llmlb __internal rollback");

    assert!(
        !output.status.success(),
        "rollback should fail when backup does not exist"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Backup file does not exist"),
        "unexpected rollback stderr: {stderr}"
    );
}

// --- Issue #1072: 実際のプロセスでの二重起動の防止、残留ロック、停止 ---

/// 起動中のサーバー。試験が途中で失敗しても残らないよう、破棄時に止める
struct RunningServer(Child);

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve_command(temp_dir: &tempfile::TempDir, port: u16) -> Command {
    let mut command = isolated_command(temp_dir);
    command
        .args(["serve", "--no-tray", "--host", "127.0.0.1", "--port"])
        .arg(port.to_string())
        .env("HOME", temp_dir.path())
        .env("USERPROFILE", temp_dir.path())
        .env("LLMLB_DATA_DIR", temp_dir.path())
        .env("LLMLB_LOG_DIR", temp_dir.path().join("logs"))
        .env(
            "LLMLB_DATABASE_URL",
            format!(
                "sqlite:{}/llmlb.db",
                temp_dir.path().display().to_string().replace('\\', "/")
            ),
        )
        .env("LLMLB_LOG_LEVEL", "info");
    command
}

/// サーバーを起動し、`ready` を含むログが出るまで待つ
fn start_server(temp_dir: &tempfile::TempDir, port: u16, ready: &str) -> RunningServer {
    let mut child = serve_command(temp_dir, port)
        .stdout(Stdio::piped())
        .spawn()
        .expect("failed to start llmlb serve");
    let stdout = child.stdout.take().expect("stdout is piped");
    let server = RunningServer(child);

    let mut lines = BufReader::new(stdout).lines();
    let mut seen = Vec::new();
    loop {
        match lines.next() {
            Some(Ok(line)) if line.contains(ready) => break,
            Some(Ok(line)) => seen.push(line),
            _ => panic!("server exited before {ready:?}: {seen:#?}"),
        }
    }
    // 出力の受け口を開けておき、サーバーがログの書き込みで止まらないようにする
    std::thread::spawn(move || lines.for_each(drop));
    server
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn second_server_on_same_port_is_refused_until_first_one_dies() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let port = unique_test_port();
    let lock_file = temp_dir
        .path()
        .join("llmlb")
        .join(format!("serve_{port}.lock"));

    let mut first = start_server(&temp_dir, port, "Lock acquired");
    let second = serve_command(&temp_dir, port)
        .output()
        .expect("failed to run second llmlb serve");
    assert_eq!(second.status.code(), Some(1), "{}", stderr_of(&second));
    assert!(
        stderr_of(&second).contains(&format!("Server already running on port {port}")),
        "{}",
        stderr_of(&second)
    );

    // 強制終了ではロックファイルが残る。次の起動は残留と判定して引き継ぐ
    first.0.kill().unwrap();
    first.0.wait().unwrap();
    assert!(lock_file.exists(), "強制終了ではロックファイルが残る");
    let _third = start_server(&temp_dir, port, "Lock acquired");
}

#[cfg(unix)]
#[test]
fn stop_subcommand_stops_running_server_and_releases_lock() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let port = unique_test_port();
    let lock_file = temp_dir
        .path()
        .join("llmlb")
        .join(format!("serve_{port}.lock"));
    let mut server = start_server(&temp_dir, port, "listening on");
    assert!(lock_file.exists());

    // 終了したサーバーを回収しないと、停止の確認で動作中と判定される
    let waiter = std::thread::spawn(move || server.0.wait().unwrap());
    let output = isolated_command(&temp_dir)
        .args(["stop", "--port", &port.to_string(), "--timeout", "30"])
        .output()
        .expect("failed to run llmlb stop");
    waiter.join().unwrap();

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout.contains("Server stopped successfully"), "{stdout}");
    assert!(!lock_file.exists(), "停止後はロックファイルが消える");
}
