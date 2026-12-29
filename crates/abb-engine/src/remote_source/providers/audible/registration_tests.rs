use super::*;

#[test]
fn registration_request_carries_the_device_serial_and_its_client_id() {
    let body = registration_request_body("code", "verifier", "com", "S".repeat(40).as_str());
    let device = &body["registration_data"];

    assert_eq!(device["device_serial"], "S".repeat(40));
    assert_eq!(
        body["auth_data"]["client_id"],
        build_client_id(&"S".repeat(40))
    );
    assert_eq!(body["cookies"]["domain"], ".amazon.com");
}

fn full_reply() -> Value {
    json!({"response": {"success": {
        "tokens": {
            "mac_dms": {"adp_token": "adp", "device_private_key": "key"},
            "bearer": {"access_token": "access", "refresh_token": "refresh", "expires_in": "3600"},
            "store_authentication_cookie": {"cookie": "store"},
            "website_cookies": [{"Name": "session-id", "Value": "\"abc\""}]
        },
        "extensions": {"device_info": {"device_type": "A2CZJZGLK2JJVM"}, "customer_info": {"user_id": "u"}}
    }}})
}

#[test]
fn registration_reply_becomes_the_saved_device() {
    let registration = registration_from_reply(&full_reply(), "serial").expect("registration");

    assert_eq!(registration.adp_token, "adp");
    assert_eq!(registration.device_private_key, "key");
    assert_eq!(registration.refresh_token, "refresh");
    assert_eq!(registration.website_cookies["session-id"], "abc");
    assert_eq!(registration.customer_info["user_id"], "u");
    assert!(registration.expires > unix_now());
}

#[test]
fn registration_reply_without_signing_key_is_refused() {
    let mut reply = full_reply();
    reply["response"]["success"]["tokens"]["mac_dms"] = json!({"adp_token": "adp"});

    assert!(registration_from_reply(&reply, "serial").is_err());
}

#[tokio::test]
async fn a_registration_redirected_to_another_site_sends_nothing_there() {
    use crate::remote_source::test_support::{Reply, StubServer};
    let elsewhere = StubServer::start_routed(|_, _| Reply::json("200 OK", "{}")).await;
    let server = StubServer::start(vec![Reply::bytes(format!(
        "HTTP/1.1 307 Moved\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        elsewhere.url()
    ))])
    .await;

    let reply = registration_client()
        .expect("client")
        .post(server.url())
        .json(&registration_request_body("code", "verifier", "com", "S"))
        .send()
        .await
        .expect("the redirect itself is the reply");
    server.finished().await;

    assert_eq!(reply.status().as_u16(), 307);
    assert_eq!(elsewhere.connections(), 0);
}
