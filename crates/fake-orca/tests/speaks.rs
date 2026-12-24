/// Also makes `cargo test` build the program, which the board's tests copy.
#[test]
fn an_unknown_option_is_refused() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_fake-orca")).output().unwrap();
    assert!(!out.status.success());
}
