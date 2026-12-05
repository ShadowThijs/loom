use std::process::Command;

fn run(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_loom"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("binary should be runnable")
}

fn check_command(command: &std::process::Output) {
    assert!(
        &command.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&command.stderr)
    );
}

#[test]
fn full_cycle() {
    let dir = tempfile::tempdir().unwrap();

    let init = run(dir.path(), &["init"]);
    check_command(&init);
    assert!(dir.path().join(".loom").is_dir());

    check_command(&run(dir.path(), &["set", "user/1", "anna"]));
    check_command(&run(dir.path(), &["set", "user/2", "david"]));
    check_command(&run(dir.path(), &["commit", "add 2 users for testing"]));

    let get = run(dir.path(), &["get", "user/1"]);
    check_command(&get);
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "anna");
}

#[test]
fn cycle_with_del_and_get() {
    let dir = tempfile::tempdir().unwrap();

    check_command(&run(dir.path(), &["init"]));
    check_command(&run(dir.path(), &["set", "user/1", "anna"]));
    check_command(&run(dir.path(), &["commit", "add user anna"]));
    check_command(&run(dir.path(), &["del", "user/1"]));
    check_command(&run(dir.path(), &["commit", "delete user anna"]));

    let get = run(dir.path(), &["get", "user/1"]);
    check_command(&get);
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "(not found)");
}

#[test]
fn log_ordering() {
    let dir = tempfile::tempdir().unwrap();

    check_command(&run(dir.path(), &["init"]));
    check_command(&run(dir.path(), &["set", "user/1", "anna"]));
    check_command(&run(dir.path(), &["commit", "add user anna"]));
    check_command(&run(dir.path(), &["del", "user/1"]));
    check_command(&run(dir.path(), &["commit", "delete user anna"]));

    let log = run(dir.path(), &["log"]);
    check_command(&log);
    let binding = String::from_utf8_lossy(&log.stdout);
    let mut lines = binding.trim().lines();
    assert_eq!(lines.next().unwrap()[40..].trim(), "delete user anna");
    assert_eq!(lines.next().unwrap()[40..].trim(), "add user anna");
}

#[test]
fn no_repo_failure() {
    let dir = tempfile::tempdir().unwrap();

    let get = run(dir.path(), &["get", "foo"]);
    assert!(
        !get.status.success(),
        "stdout: {}",
        String::from_utf8_lossy(&get.stdout)
    );
    assert_eq!(
        String::from_utf8_lossy(&get.stderr),
        "fatal: object not found: not a loom repository\n"
    );
}

#[test]
fn double_init_warning() {
    let dir = tempfile::tempdir().unwrap();
    let binding = dir.path().join(".loom");
    let path_str = binding.display();

    let init1 = run(dir.path(), &["init"]);
    check_command(&init1);
    assert_eq!(
        String::from_utf8_lossy(&init1.stdout),
        format!("Initialised empty Loom repository in {}/\n", path_str)
    );
    let init2 = run(dir.path(), &["init"]);
    check_command(&init2);
    assert_eq!(
        String::from_utf8_lossy(&init2.stdout),
        format!("Reinitialised existing Loom repository in {}/\n", path_str)
    );
}

#[test]
fn reinit_preserves_history() {
    let dir = tempfile::tempdir().unwrap();

    check_command(&run(dir.path(), &["init"]));
    check_command(&run(dir.path(), &["set", "user/1", "anna"]));
    check_command(&run(dir.path(), &["commit", "add anna"]));

    let reinit = run(dir.path(), &["init"]);
    check_command(&reinit);

    let get = run(dir.path(), &["get", "user/1"]);
    check_command(&get);
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "anna");
}

#[test]
fn init_refuses_with_loom_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(".loom");
    std::fs::write(&root, "not a directory").unwrap();

    let init = run(dir.path(), &["init"]);
    assert!(
        !init.status.success(),
        "expected failure, stdout: {}",
        String::from_utf8_lossy(&init.stdout)
    );
    assert!(String::from_utf8_lossy(&init.stderr).starts_with("fatal:"));
    assert!(root.is_file(), "the error path must not clobber the file");
}
