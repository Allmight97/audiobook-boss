use super::license::license_request_payload;
use super::*;

#[test]
fn auth_code_extraction_error_does_not_expose_response_url() {
    let response_url = "not-a-url token=fake-secret license=fake-license";

    let error = extract_audible_auth_code(response_url).expect_err("invalid response URL");
    let message = error.to_string();

    assert!(message.contains("Audible auth response URL was not accepted"));
    assert!(!message.contains("fake-secret"));
    assert!(!message.contains("fake-license"));
    assert!(!message.contains(response_url));
}

#[test]
fn sign_in_starts_a_device_with_a_current_iphone_serial() {
    let (url, pending) = AudibleProvider::start_auth().expect("auth url");
    let (_, other) = AudibleProvider::start_auth().expect("second auth url");

    assert_ne!(pending.device_serial, other.device_serial);
    assert_eq!(pending.device_serial.len(), 40);
    assert!(pending
        .device_serial
        .chars()
        .all(|c| c.is_ascii_alphanumeric()));
    let client_id = super::auth::build_client_id(&pending.device_serial);
    assert!(url.contains(&format!("device%3A{client_id}")), "{url}");
}

#[test]
fn license_request_matches_aaxc_adaptive_license_shape() {
    let payload = license_request_payload();

    assert_eq!(payload["quality"], "High");
    assert_eq!(payload["consumption_type"], "Download");
    assert_eq!(
        payload["response_groups"],
        "last_position_heard,pdf_url,content_reference,chapter_info"
    );
    assert_eq!(payload["supported_media_features"]["drm_types"][0], "Adrm");
    assert_eq!(payload["supported_media_features"]["drm_types"][1], "Mpeg");
    assert_eq!(
        payload["supported_media_features"]["codecs"][0],
        "mp4a.40.2"
    );
}

use super::auth::{Auth, Locale, Registration};
use crate::remote_source::test_support::{keychain_locked, MemoryVault};
use crate::AppError;
use serde_json::json;
use std::collections::HashMap;

pub(in crate::remote_source) fn fixture_auth() -> Auth {
    Auth {
        locale: Locale::united_states(),
        device_registration: Registration {
            device_serial: "device-serial".to_string(),
            client_id: "client-id".to_string(),
            adp_token: "adp-token".to_string(),
            device_private_key: "device-private-key".to_string(),
            access_token: "access-token".to_string(),
            refresh_token: "refresh-token".to_string(),
            expires: 0,
            website_cookies: HashMap::new(),
            store_authentication_cookie: "store-cookie".to_string(),
            device_info: json!({ "device_type": AUDIBLE_IOS_DEVICE_TYPE }),
            customer_info: json!({ "user_id": "account-1", "name": "Fixture Listener" }),
        },
        authorization_code: "authorization-code".to_string(),
        code_verifier: "code-verifier".to_string(),
        sign_in_rejected: false,
    }
}

fn seed_auth(vault: &MemoryVault, key: &str, auth: &Auth) {
    vault.seed(key, &serde_json::to_string(auth).expect("serialize"));
}

pub(in crate::remote_source) fn signed_in_vault() -> MemoryVault {
    let vault = MemoryVault::default();
    seed_auth(&vault, AUTH_SECRET_KEY, &fixture_auth());
    vault
}

#[test]
fn persist_auth_propagates_vault_write_error() {
    let vault = MemoryVault::default().failing_writes(keychain_locked);
    let auth = fixture_auth();

    let error = AudibleProvider::persist_auth(&vault, &auth).expect_err("propagated");

    assert!(matches!(error, AppError::SecureStorage(_)));
    assert_eq!(vault.set_calls(), vec![AUTH_SECRET_KEY.to_string()]);
}

#[test]
fn account_state_says_sign_in_will_not_be_remembered_when_the_store_does_not_survive_restart() {
    let vault = MemoryVault::default().ephemeral();

    let needs_auth = AudibleProvider::account_state(&vault).expect("state");
    assert_eq!(needs_auth.status, RemoteAccountStatus::NeedsAuth);
    assert_eq!(
        needs_auth.message.as_deref(),
        Some(concat!(
            "Connect Audible to load your library. ",
            "Sign-in won't be remembered after a restart."
        ))
    );

    seed_auth(&vault, AUTH_SECRET_KEY, &fixture_auth());
    let connected = AudibleProvider::account_state(&vault).expect("state");
    assert_eq!(connected.status, RemoteAccountStatus::Connected);
    assert_eq!(
        connected.message.as_deref(),
        Some("Sign-in won't be remembered after a restart.")
    );
}

#[test]
fn account_state_propagates_vault_read_error_instead_of_needs_auth() {
    let vault = MemoryVault::default().failing_reads(keychain_locked);

    let error = AudibleProvider::account_state(&vault).expect_err("propagated");

    assert!(matches!(error, AppError::SecureStorage(_)));
}

#[test]
fn corrupt_stored_auth_error_does_not_leak_secret_bytes() {
    let vault = MemoryVault::default();
    let secret_payload = "not-valid-json{sensitive-token-value}";
    vault.seed(AUTH_SECRET_KEY, secret_payload);

    let account_error = AudibleProvider::account_state(&vault).expect_err("corrupt auth");
    assert!(!account_error.to_string().contains("sensitive-token-value"));
    assert!(!account_error.to_string().contains(secret_payload));

    let auth_error = auth_from_vault(&vault).expect_err("corrupt auth");
    assert!(!auth_error.to_string().contains("sensitive-token-value"));
    assert!(!auth_error.to_string().contains(secret_payload));
}

#[test]
fn sign_in_rejection_persists_across_account_state_reads_until_sign_in_or_logout() {
    let vault = MemoryVault::default();
    let auth = fixture_auth();
    AudibleProvider::persist_auth(&vault, &auth).expect("persist auth");

    AudibleProvider::mark_sign_in_rejected(&vault, &auth).expect("mark rejected");
    let rejected = AudibleProvider::account_state(&vault).expect("state after reject");
    assert_eq!(rejected.status, RemoteAccountStatus::NeedsAuth);
    assert_eq!(rejected.message.as_deref(), Some(SIGN_IN_REJECTED_MESSAGE));

    AudibleProvider::persist_auth(&vault, &auth).expect("re-sign-in clears rejection");
    let reconnected = AudibleProvider::account_state(&vault).expect("state after sign-in");
    assert_eq!(reconnected.status, RemoteAccountStatus::Connected);
    assert_eq!(reconnected.message, None);

    AudibleProvider::mark_sign_in_rejected(&vault, &auth).expect("mark rejected again");
    AudibleProvider::logout(&vault).expect("logout clears rejection");
    let logged_out = AudibleProvider::account_state(&vault).expect("state after logout");
    assert_eq!(logged_out.status, RemoteAccountStatus::NeedsAuth);
    assert!(logged_out
        .message
        .as_deref()
        .is_some_and(|message| message.contains("Connect Audible")));
}

#[test]
fn a_late_rejection_of_an_old_sign_in_leaves_a_newer_one_connected() {
    let vault = MemoryVault::default();
    let refused = fixture_auth();
    let mut newer = fixture_auth();
    newer.device_registration.adp_token = "newer-adp-token".to_string();
    AudibleProvider::persist_auth(&vault, &newer).expect("persist newer sign-in");

    AudibleProvider::mark_sign_in_rejected(&vault, &refused).expect("late rejection");

    let state = AudibleProvider::account_state(&vault).expect("state");
    assert_eq!(state.status, RemoteAccountStatus::Connected);
}

#[test]
fn a_late_rejection_does_not_restore_a_removed_sign_in() {
    let vault = MemoryVault::default();
    let refused = fixture_auth();
    AudibleProvider::persist_auth(&vault, &refused).expect("persist auth");
    AudibleProvider::logout(&vault).expect("logout");

    AudibleProvider::mark_sign_in_rejected(&vault, &refused).expect("late rejection");

    assert_eq!(vault.secret_count(), 0);
}
