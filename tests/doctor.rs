use std::process::Command;

#[test]
fn checks_only_the_native_round_trip() {
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["native_probe"]["argv"], true);
    assert_eq!(result["native_probe"]["stdin"], true);
    assert_eq!(result["native_probe"]["stdout"], true);
    assert_eq!(result["native_probe"]["exit_code"], 23);
    assert!(result["parent_shell"].is_null());
}
