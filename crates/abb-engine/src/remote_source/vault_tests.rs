use super::*;

#[test]
fn each_app_identifier_gets_its_own_vault() {
    for (identifier, service) in [
        ("com.audiobook-boss", "com.audiobook-boss.remote-source"),
        (
            "com.audiobook-boss.dev.first",
            "com.audiobook-boss.dev.first.remote-source",
        ),
    ] {
        assert_eq!(
            KeyringSecretVault::for_app_identifier(identifier).service,
            service
        );
    }
}
