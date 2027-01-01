#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pho_docs_core::{
    ALLOWLIST_ENV, BridgeInfo, CoreConfig, CoreError, DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_RSS_BYTES, DEFAULT_SESSION_QUOTA_BYTES, MAX_FILE_ENV,
    PINNED_DIR_ENV, ResourceViolation, SAL_FONT_ENV, SANDBOX_ENV, Supervisor, profile_dir, session_dir,
};
use pho_docs_protocol::PROTOCOL_VERSION;

static COUNTER: AtomicU64 = AtomicU64::new(0);

const _: () = assert!(DEFAULT_MAX_FILE_BYTES > 512 * 1024 * 1024, "file cap needs margin over the 512 MiB document ceiling");
const _: () = assert!(DEFAULT_SESSION_QUOTA_BYTES > DEFAULT_MAX_FILE_BYTES);

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!("pho-docs-core-test-{name}-{}-{nanos}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap_or_else(|error| panic!("{}: {error}", "create test dir"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("{}: {error}", "chmod test dir"));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn bridge(&self, fixture: &str) -> PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture);
        let target = self.0.join("bridge.py");
        // Keep writable fixture descriptors out of the parallel Rust test process:
        // a sibling child forked during fs::copy can inherit the writer until exec,
        // briefly causing ETXTBSY when this test launches the completed bridge.
        #[cfg(target_os = "linux")]
        {
            let copied =
                std::process::Command::new("/bin/cp").arg(&source).arg(&target).status().unwrap_or_else(|error| panic!("copy fake bridge: {error}"));
            assert!(copied.success(), "copy fake bridge: {copied}");
        }
        #[cfg(not(target_os = "linux"))]
        fs::copy(source, &target).unwrap_or_else(|error| panic!("{}: {error}", "copy fake bridge"));
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("{}: {error}", "chmod fake bridge"));
        target
    }

    fn config(&self, fixture: &str) -> CoreConfig {
        let lo_program = self.0.join("lo/program");
        fs::create_dir_all(&lo_program).unwrap_or_else(|error| panic!("{}: {error}", "lo program dir"));
        let fonts = self.0.join("lo/share/fonts");
        fs::create_dir_all(&fonts).unwrap_or_else(|error| panic!("{}: {error}", "lo fonts dir"));
        fs::write(fonts.join("pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{}: {error}", "fontconfig"));
        let mut config = CoreConfig::new(self.bridge(fixture), lo_program, self.0.join("state"), "session-1");
        config.timeout = Duration::from_secs(2);
        config
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "linux")]
fn process_alive(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    let state = stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().next());
    !matches!(state, Some("Z") | Some("X"))
}

#[cfg(not(target_os = "linux"))]
fn process_alive(pid: u32) -> bool {
    std::process::Command::new("/bin/kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn wait_dead(pid: u32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if !process_alive(pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(25));
    }
    !process_alive(pid)
}

fn read_pids(path: &Path) -> (u32, u32) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(path) {
            let mut parts = text.split_whitespace();
            if let (Some(pid), Some(child)) = (parts.next(), parts.next())
                && let (Ok(pid), Ok(child)) = (pid.parse(), child.parse())
            {
                return (pid, child);
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("pids file not written: {}", path.display());
}

#[test]
fn fixture_copy_preserves_exact_bytes_and_private_mode() {
    let dir = TestDir::new("fixture-copy");
    let target = dir.bridge("fake_bridge_ok.py");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_bridge_ok.py");
    assert_eq!(target.parent(), Some(dir.path()));
    assert_eq!(
        fs::read(target.as_path()).unwrap_or_else(|error| panic!("read copied fixture: {error}")),
        fs::read(source).unwrap_or_else(|error| panic!("read original fixture: {error}"))
    );
    let mode = fs::metadata(target).unwrap_or_else(|error| panic!("copied fixture metadata: {error}")).permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

#[test]
fn handshake_env_allowlist_and_profile_contract() {
    let dir = TestDir::new("env");
    let mut config = dir.config("fake_bridge_ok.py");
    config.timeout = Duration::from_secs(2);
    assert_eq!(config.max_rss_bytes, DEFAULT_MAX_RSS_BYTES);
    assert_eq!(config.max_file_bytes, DEFAULT_MAX_FILE_BYTES);
    assert_eq!(config.session_quota_bytes, DEFAULT_SESSION_QUOTA_BYTES);
    let expected_session = session_dir(&config.state_root, &config.session_id).unwrap_or_else(|error| panic!("session dir: {error}"));
    let expected_profile = profile_dir(&config.state_root, &config.session_id).unwrap_or_else(|error| panic!("profile dir: {error}"));
    let expected_font = config.lo_program.parent().map(|p| p.join("share/fonts/pho-fonts.conf")).unwrap_or_else(|| panic!("lo prefix"));

    let mut supervisor = Supervisor::new(config.clone());
    let info: BridgeInfo = supervisor.ensure_running().unwrap_or_else(|error| panic!("{}: {error}", "handshake")).clone();
    assert_eq!(info.protocol, PROTOCOL_VERSION);
    assert_eq!(info.product, "PHO Docs Core");
    assert_eq!(info.build_id, "fake-build");

    let env_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("env.json")).unwrap_or_else(|error| panic!("{}: {error}", "env dump")))
            .unwrap_or_else(|error| panic!("{}: {error}", "env json"));
    let env = env_json["env"].as_object().unwrap_or_else(|| panic!("{}", "env object"));
    let allowed: Vec<String> = ALLOWLIST_ENV
        .iter()
        .map(|s| (*s).to_owned())
        .chain(PINNED_DIR_ENV.iter().map(|s| (*s).to_owned()))
        .chain([SAL_FONT_ENV.to_owned(), "FONTCONFIG_FILE".to_owned(), MAX_FILE_ENV.to_owned()])
        .chain(if cfg!(target_os = "linux") { Some(SANDBOX_ENV.to_owned()) } else { None })
        .collect();
    for key in env.keys() {
        assert!(allowed.contains(key), "unexpected env key leaked: {key}");
    }
    assert_eq!(env[SAL_FONT_ENV], "1");
    assert_eq!(env["FONTCONFIG_FILE"], expected_font.to_string_lossy().as_ref());
    assert_eq!(env[MAX_FILE_ENV], config.max_file_bytes.to_string());
    if cfg!(target_os = "linux") {
        assert_eq!(env[SANDBOX_ENV], "required");
    }
    assert_eq!(env["HOME"], expected_session.to_string_lossy().as_ref());
    assert_eq!(env["TMPDIR"], expected_session.to_string_lossy().as_ref());
    assert_eq!(env["TEMP"], expected_session.to_string_lossy().as_ref());
    assert_eq!(env["TMP"], expected_session.to_string_lossy().as_ref());

    let argv = env_json["argv"].as_array().unwrap_or_else(|| panic!("{}", "argv"));
    assert_eq!(argv[0], "--lo-program");
    assert_eq!(argv[1], config.lo_program.to_string_lossy().as_ref());
    let profile_arg = argv[2].as_str().unwrap_or_else(|| panic!("{}", "profile argument"));
    assert!(profile_arg.starts_with("-env:UserInstallation=file://"), "{profile_arg}");
    assert!(profile_arg.ends_with("/pho-docs/lo-profile/session-1"), "{profile_arg}");
    assert_eq!(argv[3], "--session-dir");
    assert_eq!(argv[4], expected_session.to_string_lossy().as_ref());
    let profile_config =
        fs::read_to_string(expected_profile.join("user/registrymodifications.xcu")).unwrap_or_else(|error| panic!("{}: {error}", "profile config"));
    for needle in
        ["DisableMacrosExecution", "DisableActiveContent", "DisablePythonRuntime", "DisableOLEAutomation", "UseLocking", "UseDocumentOOoLockFile"]
    {
        assert!(profile_config.contains(needle), "profile config missing {needle}");
    }

    let mode = fs::metadata(&expected_session).unwrap_or_else(|error| panic!("{}: {error}", "session meta")).permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let profile_mode = fs::metadata(&expected_profile).unwrap_or_else(|error| panic!("{}: {error}", "profile meta")).permissions().mode() & 0o777;
    assert_eq!(profile_mode, 0o700);

    supervisor.stop().unwrap_or_else(|error| panic!("{}: {error}", "shutdown"));
}

#[test]
fn handshake_timeout_kills_hanging_bridge() {
    let dir = TestDir::new("hang");
    let mut config = dir.config("fake_bridge_hang.py");
    config.timeout = Duration::from_millis(250);
    let error = pho_docs_core::CoreSession::start(&config).err().unwrap_or_else(|| panic!("{}", "should time out"));
    assert!(matches!(error, CoreError::HandshakeTimeout), "{error}");
    let deadline = Instant::now() + Duration::from_secs(2);
    let pid_file = dir.path().join("pid.txt");
    while !pid_file.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    let pid: u32 = fs::read_to_string(&pid_file)
        .unwrap_or_else(|error| panic!("{}: {error}", "pid file"))
        .trim()
        .parse()
        .unwrap_or_else(|error| panic!("{}: {error}", "pid"));
    assert!(wait_dead(pid), "hung bridge pid {pid} still alive");
    let (_, child) = read_pids(&dir.path().join("pids.txt"));
    assert!(wait_dead(child), "hung bridge child {child} still alive");
}

fn wait_violation(session: &pho_docs_core::CoreSession, expected: ResourceViolation) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if session.resource_violation() == Some(expected) {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("expected resource violation {expected:?}, got {:?}", session.resource_violation());
}

#[cfg(target_os = "linux")]
#[test]
fn memory_limit_kills_bridge_group_without_orphans() {
    let dir = TestDir::new("memory");
    let mut config = dir.config("fake_bridge_memory_hog.py");
    config.max_rss_bytes = 32 * 1024 * 1024;
    let mut session = pho_docs_core::CoreSession::start(&config).unwrap_or_else(|error| panic!("start memory hog: {error}"));
    let (pid, child) = read_pids(&dir.path().join("pids.txt"));
    wait_violation(&session, ResourceViolation::Memory);
    assert!(matches!(session.recv_timeout(Duration::from_millis(50)), Err(CoreError::ResourceLimitExceeded(ResourceViolation::Memory))));
    assert!(wait_dead(pid), "memory hog pid {pid} still alive");
    assert!(wait_dead(child), "memory hog child {child} still alive");
    assert!(session.is_running().is_ok_and(|running| !running));
    assert!(session.is_running().is_ok_and(|running| !running), "repeated is_running must stay idempotent");
    drop(session);
}

#[cfg(target_os = "linux")]
#[test]
fn session_quota_covers_profile_and_cleans_for_restart() {
    let dir = TestDir::new("quota");
    let mut config = dir.config("fake_bridge_quota_hog.py");
    config.session_quota_bytes = 3 * 1024 * 1024;
    let source_path = dir.path().join("state/pho-docs/session/session-1/source.odt");
    let mut session = pho_docs_core::CoreSession::start(&config).unwrap_or_else(|error| panic!("start quota hog: {error}"));
    fs::write(&source_path, b"keep-source").unwrap_or_else(|error| panic!("write source: {error}"));
    let (pid, child) = read_pids(&dir.path().join("pids.txt"));
    wait_violation(&session, ResourceViolation::SessionQuota);
    assert!(matches!(session.recv_timeout(Duration::from_millis(50)), Err(CoreError::ResourceLimitExceeded(ResourceViolation::SessionQuota))));
    assert!(wait_dead(pid), "quota hog pid {pid} still alive");
    assert!(wait_dead(child), "quota hog child {child} still alive");
    assert!(session.is_running().is_ok_and(|running| !running));
    assert!(session.is_running().is_ok_and(|running| !running), "repeated is_running must stay idempotent");
    drop(session);

    assert_eq!(fs::read(&source_path).unwrap_or_default(), b"keep-source", "source copy must survive quota cleanup");
    let session_files: Vec<_> = fs::read_dir(dir.path().join("state/pho-docs/session/session-1"))
        .unwrap_or_else(|error| panic!("read session after cleanup: {error}"))
        .map(|entry| entry.unwrap_or_else(|error| panic!("entry: {error}")).file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(session_files, vec!["source.odt"], "quota files must be cleaned, only source copy kept");
    let profile_files: Vec<_> = fs::read_dir(dir.path().join("state/pho-docs/lo-profile/session-1"))
        .unwrap_or_else(|error| panic!("read profile after cleanup: {error}"))
        .map(|entry| entry.unwrap_or_else(|error| panic!("entry: {error}")).file_name().to_string_lossy().into_owned())
        .collect();
    assert!(profile_files.is_empty(), "profile files must be cleaned after quota violation: {profile_files:?}");

    let mut restarted = pho_docs_core::CoreSession::start(&config).unwrap_or_else(|error| panic!("restart after cleanup: {error}"));
    assert_eq!(restarted.info().build_id, "quota-hog");
    assert!(restarted.is_running().unwrap_or_else(|error| panic!("running: {error}")));
    restarted.kill_group().unwrap_or_else(|error| panic!("kill restarted: {error}"));
}

#[cfg(target_os = "linux")]
#[test]
fn unreadable_private_directory_fails_quota_closed() {
    let dir = TestDir::new("quota-denied");
    let mut config = dir.config("fake_bridge_quota_denied.py");
    config.session_quota_bytes = 1024 * 1024;
    let mut session = pho_docs_core::CoreSession::start(&config).unwrap_or_else(|error| panic!("start denied hog: {error}"));
    let (pid, child) = read_pids(&dir.path().join("pids.txt"));
    wait_violation(&session, ResourceViolation::SessionQuota);
    assert!(wait_dead(pid), "denied hog pid {pid} still alive");
    assert!(wait_dead(child), "denied hog child {child} still alive");
    assert!(session.is_running().is_ok_and(|running| !running));
    drop(session);
    let locked = dir.path().join("state/pho-docs/session/session-1/locked");
    assert!(!locked.exists(), "quota cleanup must remove the unreadable private subdir");
}

#[test]
fn zero_resource_limits_fail_closed() {
    let dir = TestDir::new("zero-limits");
    for limits in [(0, 100, 100), (100, 0, 100), (100, 100, 0)] {
        let mut config = dir.config("fake_bridge_ok.py");
        config.max_rss_bytes = limits.0;
        config.max_file_bytes = limits.1;
        config.session_quota_bytes = limits.2;
        assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::Config(_))));
    }
}

#[test]
fn wrong_protocol_and_malformed_frames_are_rejected() {
    let dir = TestDir::new("badproto");
    let config = dir.config("fake_bridge_bad_protocol.py");
    let error = pho_docs_core::CoreSession::start(&config).err().unwrap_or_else(|| panic!("{}", "wrong protocol must fail"));
    assert!(matches!(error, CoreError::HandshakeRejected(_)), "{error}");
    let pid: u32 = fs::read_to_string(dir.path().join("pid.txt"))
        .unwrap_or_else(|error| panic!("{}: {error}", "pid file"))
        .trim()
        .parse()
        .unwrap_or_else(|error| panic!("{}: {error}", "pid"));
    assert!(wait_dead(pid), "bad protocol bridge pid {pid} still alive");

    let dir = TestDir::new("malformed");
    let config = dir.config("fake_bridge_malformed.py");
    let error = pho_docs_core::CoreSession::start(&config).err().unwrap_or_else(|| panic!("{}", "malformed frame must fail"));
    assert!(matches!(error, CoreError::Protocol(_)), "{error}");
}

#[test]
fn kill_group_reaps_children_and_restart_uses_new_process() {
    let dir = TestDir::new("group");
    let config = dir.config("fake_bridge_group.py");
    let mut supervisor = Supervisor::new(config);
    supervisor.ensure_running().unwrap_or_else(|error| panic!("{}: {error}", "start"));
    let (pid, child) = read_pids(&dir.path().join("pids.txt"));
    assert!(process_alive(pid));
    assert!(process_alive(child));

    supervisor.restart().unwrap_or_else(|error| panic!("{}: {error}", "restart"));
    assert!(wait_dead(pid), "old bridge pid {pid} still alive after restart");
    assert!(wait_dead(child), "old bridge child {child} still alive after restart");
    let (new_pid, new_child) = read_pids(&dir.path().join("pids.txt"));
    assert_ne!(new_pid, pid);
    assert_ne!(new_child, child);
    assert!(process_alive(new_child));

    supervisor.kill().unwrap_or_else(|error| panic!("{}: {error}", "kill group"));
    assert!(wait_dead(new_pid));
    assert!(wait_dead(new_child));
}

#[test]
fn rejects_bad_config_bridge_and_symlink() {
    let dir = TestDir::new("config");
    let mut config = CoreConfig::new("/nonexistent/bridge", dir.path().join("lo/program"), dir.path().join("state"), "bad/id");
    assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::Config(_))));
    config.session_id = "ok".into();
    assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::InvalidBridge(_))));

    let real = dir.bridge("fake_bridge_ok.py");
    let link = dir.path().join("bridge-link.py");
    std::os::unix::fs::symlink(&real, &link).unwrap_or_else(|error| panic!("{}: {error}", "symlink"));
    config.bridge = link;
    assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::InvalidBridge(_))));

    let plain = dir.path().join("not-executable");
    fs::write(&plain, b"#!/bin/sh\n").unwrap_or_else(|error| panic!("write plain: {error}"));
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o600)).unwrap_or_else(|error| panic!("chmod plain: {error}"));
    config.bridge = plain;
    assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::InvalidBridge(_))));

    let fifo = dir.path().join("fifo-bridge");
    let status = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap_or_else(|error| panic!("mkfifo: {error}"));
    assert!(status.success());
    config.bridge = fifo;
    assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::InvalidBridge(_))));
}

#[test]
fn ensure_running_restarts_after_bridge_crash() {
    let dir = TestDir::new("crash");
    let config = dir.config("fake_bridge_crash.py");
    let mut supervisor = Supervisor::new(config);
    supervisor.ensure_running().unwrap_or_else(|error| panic!("first start: {error}"));
    let first_pid: u32 = fs::read_to_string(dir.path().join("pid.txt"))
        .unwrap_or_else(|error| panic!("pid: {error}"))
        .trim()
        .parse()
        .unwrap_or_else(|error| panic!("pid parse: {error}"));
    let (_, first_child) = read_pids(&dir.path().join("pids.txt"));
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let running = supervisor.session_mut().map(|session| session.is_running().unwrap_or(false)).unwrap_or(false);
        if !running {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    supervisor.ensure_running().unwrap_or_else(|error| panic!("restart after crash: {error}"));
    let second_pid: u32 = fs::read_to_string(dir.path().join("pid.txt"))
        .unwrap_or_else(|error| panic!("pid2: {error}"))
        .trim()
        .parse()
        .unwrap_or_else(|error| panic!("pid2 parse: {error}"));
    assert_ne!(first_pid, second_pid);
    assert!(wait_dead(first_pid), "crashed bridge pid {first_pid} still alive");
    assert!(wait_dead(first_child), "crashed bridge child {first_child} still alive");
}

#[test]
fn fsize_signal_exit_reaps_group_without_orphans() {
    let dir = TestDir::new("fsize");
    let mut config = dir.config("fake_bridge_fsize_kill.py");
    config.max_file_bytes = 4096;
    let mut session = pho_docs_core::CoreSession::start(&config).unwrap_or_else(|error| panic!("start fsize bridge: {error}"));
    let (pid, child) = read_pids(&dir.path().join("pids.txt"));
    assert!(wait_dead(pid), "fsize bridge {pid} still alive");
    assert!(!session.is_running().unwrap_or_else(|error| panic!("is_running: {error}")));
    assert!(!session.is_running().unwrap_or_else(|error| panic!("is_running repeated: {error}")));
    assert!(wait_dead(child), "fsize bridge child {child} still alive");
    let oversize = dir.path().join("state/pho-docs/session/session-1/oversize.bin");
    let metadata = fs::symlink_metadata(&oversize).unwrap_or_else(|error| panic!("oversize file: {error}"));
    assert!(metadata.len() <= 4096, "fsize file grew past cap: {}", metadata.len());
    assert_eq!(session.resource_violation(), None);
    drop(session);
}

#[test]
fn explicit_fontconfig_is_validated_and_forwarded() {
    let dir = TestDir::new("explicit-font");
    let mut config = dir.config("fake_bridge_ok.py");
    let explicit = dir.path().join("bundle-fonts.conf");
    fs::write(&explicit, b"<fontconfig></fontconfig>\n").unwrap_or_else(|error| panic!("{error}"));
    config.fontconfig = Some(explicit.clone());
    let mut supervisor = Supervisor::new(config.clone());
    supervisor.ensure_running().unwrap_or_else(|error| panic!("explicit fontconfig start: {error}"));
    let env_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("env.json")).unwrap_or_else(|error| panic!("{error}")))
            .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(env_json["env"]["FONTCONFIG_FILE"].as_str(), Some(explicit.to_string_lossy().as_ref()));
    assert_eq!(env_json["env"][SAL_FONT_ENV].as_str(), Some("1"));
    supervisor.stop().unwrap_or_else(|error| panic!("{error}"));

    config.fontconfig = Some(dir.path().join("missing-explicit.conf"));
    assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::Config(_))));
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = dir.path().join("linked.conf");
        symlink(&explicit, &link).unwrap_or_else(|error| panic!("{error}"));
        config.fontconfig = Some(link);
        assert!(matches!(pho_docs_core::CoreSession::start(&config), Err(CoreError::Config(_))));

        let outside = dir.path().join("outside-fonts");
        fs::create_dir_all(&outside).unwrap_or_else(|error| panic!("{error}"));
        fs::write(outside.join("pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{error}"));
        let external = dir.path().join("external-lo/program");
        fs::create_dir_all(&external).unwrap_or_else(|error| panic!("{error}"));
        fs::create_dir_all(dir.path().join("external-lo/share")).unwrap_or_else(|error| panic!("{error}"));
        symlink(&outside, dir.path().join("external-lo/share/fonts")).unwrap_or_else(|error| panic!("{error}"));
        let mut linked_parent = dir.config("fake_bridge_ok.py");
        linked_parent.lo_program = external;
        linked_parent.fontconfig = None;
        assert!(
            matches!(pho_docs_core::CoreSession::start(&linked_parent), Err(CoreError::Config(_))),
            "symlinked share/fonts parent must fail closed"
        );

        let linked_config_parent = dir.path().join("config-parent-link");
        symlink(&outside, &linked_config_parent).unwrap_or_else(|error| panic!("{error}"));
        let mut explicit_parent = dir.config("fake_bridge_ok.py");
        explicit_parent.fontconfig = Some(linked_config_parent.join("pho-fonts.conf"));
        assert!(
            matches!(pho_docs_core::CoreSession::start(&explicit_parent), Err(CoreError::Config(_))),
            "symlinked explicit fontconfig parent must fail closed"
        );
    }
}

#[test]
fn missing_fontconfig_is_rejected() {
    let dir = TestDir::new("nofont");
    let mut config = dir.config("fake_bridge_ok.py");
    let fontconfig = dir.path().join("lo/share/fonts/pho-fonts.conf");
    fs::remove_file(&fontconfig).unwrap_or_else(|error| panic!("remove fontconfig: {error}"));
    let error = pho_docs_core::CoreSession::start(&config).err().unwrap_or_else(|| panic!("missing fontconfig must fail"));
    assert!(matches!(error, CoreError::Config(_)), "{error}");
    config.timeout = Duration::from_secs(1);
}
