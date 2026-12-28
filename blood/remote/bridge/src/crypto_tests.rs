use super::*;

const TEST_DEVICE_KEY_BASE64: [&str; 25] = [
    "MIIEowIBAAKCAQEAwg+dGtQztpswmalwFzQv5lAZP0xgWfLj1ROeYM+WFiQOEanv",
    "CRl9yrrPHxv5tIx+d1Nw/fPj85lgSDqgJcG/W0lvF7WoqgWhTF2RK+R5OoIshP3t",
    "SE0ErV5LJVgEcNRLJ1axleoRI9hQStyCwErmwmO8Lpnz/OKY4yW3vCTwxVYgLEPP",
    "KLwuTx1+i5GxVqiQaN+iiZNT9yxp4dQmeX7qIZ+VA97/1FbqqcGlWUj9exmu5/sd",
    "iSbeqcNzZdh2uTXWJcjnw5xELH+Y7qpkJfoSYNsRjI0wgtV9j5tEL+dWqsALMsvU",
    "PTWk8xgxWcxEC8aY+k47avTBllzhmAYdyNvh0wIDAQABAoIBAA/fFwpKsLAOoTrw",
    "EKrVKdW8V1RF+ttgciHLKPjiAXRuHnhzXYlw/EjIXog80X9ivjUkLemXON2Dfcxq",
    "fw6Xef8NUnit8s11CGwmeukMFp4iZ2G5It727ZsAS0USncpckoj1HjEUo7I6ztZQ",
    "kqEHfzgG0C0/iiT0o2xweUZ5/vckn5dJexfU9ddWec1cwhuWXQxEFmb6MlSDDsU8",
    "PNght98f5hi4/sLSmtJjc2qn5GkEwoL1+jx7+KaoTpAzZElPVhhnYL8m2QC79wNE",
    "qJZoZNoXORT+nREXM3WZpx2082Qw82AeP5ELiqKtqankdWRpDm8lEvAA+nOmfFkr",
    "6ZTEdgECgYEA0iEgabG9bvm34/Zc0D/5PqykELimRpRmGDd4MECiEC+RD9xWFYIB",
    "F+VfMcGO9xA3aEsmy88Tr7KE7Wilrfhg3SBQx+553CiVH4HuC+hnNbYYUIfRxkgu",
    "j7wy7wuRYvDeloiqLw0MXyMO7Wh9Xai6+9vqcPk/Mv8u70vEBMrq3OMCgYEA7GyF",
    "GPv1sDoP9hncQoFD6/lQEzK2Wd2M2UsTQ/WvAB0+af8To3Pk1ll7ZGZHcVvtMBUq",
    "CopmO9TPd9PW3k7L1Lw6jY/+3VY1wg7yzKGiXzkV5eE2WW5pk84yO5KQvcwDe327",
    "QqSM0oGxjzxJlbl4wWhY/ip0GjbZH2acI6hyalECgYEAhc3aWfN4cSZK1rqWN3XF",
    "PQeqIYuzNdZhfKI1wmQlzrC7aqIfnup9z72bdI+QffqxjZPtTHK8UnEW/CZa+gDj",
    "jWt6hRVyO6ML8lhGQQboUed2bDFQfzaPj6+Dr3xqQ9qloq270OI6Moqcgsi6q905",
    "1A8hpnbQq6SbOn3AgFzGWYkCgYBsNOLZ43+4T2q8vWtE+PrIRswybTRufusXDLhd",
    "k1WsHLZTNw6a8dEblcrW0cUDCgrNxfH+7wcJfUYTVt5x0uiRjjDSV8RTM0DZd5QC",
    "ujuhj3QJSYFhfxpNLsNo5pTeeUBixdHuF3foZLmKkBIxt7if9I0+jtmiodXP/Fuc",
    "Kl1rcQKBgGsqG1YDBZLbyt8FaB0qUd4rE4aIGVyL42QmP0NcydKxAaYIxSb3vCEe",
    "skfGJCvRp4YOipdeu6ZqgmBhynyb5xRFOrm4IBVAAo0Wa+oqXmQ9ma5dqzhUB4nN",
    "g2weyVuhQdCf8UlNP78M3fy1Iuq97VOgGjyk/iqR1/gr8PIxkNiV",
];

const TOO_SMALL_DEVICE_KEY_BASE64: [&str; 13] = [
    "MIICXgIBAAKBgQDNWkWtqoJ840Y4aPlhGJsL/n7M8bCfc1q2jfKlncSg9D5Wn6zl",
    "9R846XxwB5SOFQnAbUoTOn4m74Rp+1y1nvtAldH0wM9H7mY9D27CuNWQkM8r8IyA",
    "onxhif4uPNMOmZUihD19zX9okU4PZo58ngb6xr8+z1u7KyANIqz8C4cOFwIDAQAB",
    "AoGAOe4VagCH/yM+U/uJHlMKqj+JFde4s8Ke/JDeusnfBmjgjR9ObzDPNgboC9KX",
    "nd1het9Z3kLKA8Hd4OgAJ1xKFFSKFOXaS6D18aLy+Z9mn/XLKGA5B+duJTm2JoTk",
    "o+RW0XrnL2zqCG3ZMdLyu4dPJm0B6iz2Oxhk7CiVH0AFTEECQQD09jOyeF2KpsOB",
    "JazMT4AX83xP11/Dtdnn0QAZrKY7N99X/dDcy7X7v8/7zBKYHV/+v4AfE+sXRZ+j",
    "YsxaGsNDAkEA1psnFI3W2SWvDCwcNIYSvLhDdwltE6RYxyDhjMkDjNoisStCwu6O",
    "QHVT9rci4Ke5oTkjLTqE4XNYJvwXsc2anQJBAIb+Nrcfhc0m4Y6GSJe/KAQK9nK5",
    "adjcml0Z3EhJ0MHJpJdFFJjY2k0GA4PrjkOtzH0C44Q84c1NXRAZHix5mykCQQCT",
    "h5OFGMDzBGni50v4e5bT76RJZ8x5bUiuk5cajnGHWcnxm7jIgvB9tWqkN1+dqw/8",
    "mmfpRspkpkOagUDUtXAtAkEAm43fCBlra6Dtljcs0hRRAl0l/x9QYEx/HJKG6XOQ",
    "TktFmC/GuJyC9orfJCGt4DehFBJg1zcskQ/qlvyScrZJmQ==",
];

fn pem(lines: &[&str]) -> String {
    format!(
        "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY-----\n",
        lines.join("\n")
    )
}

#[test]
fn a_key_opens_only_when_it_is_long_enough_pkcs1_pem() {
    let key = device_key(pem(&TEST_DEVICE_KEY_BASE64).as_bytes());
    assert_eq!(key.map(|key| abb_rsa_bits(&key)), Ok(2048));
    let short = device_key(pem(&TOO_SMALL_DEVICE_KEY_BASE64).as_bytes());
    assert_eq!(short.err(), Some(KEY_TOO_SHORT));
    assert_eq!(device_key(b"device-private-key").err(), Some(UNREADABLE));
}

#[test]
fn whole_blocks_decrypt_in_place_and_anything_else_is_refused() {
    let key = 0x2b7e151628aed2a6abf7158809cf4f3c_u128.to_be_bytes();
    let iv = 0x000102030405060708090a0b0c0d0e0f_u128.to_be_bytes();
    let mut data = 0x7649abac8119b246cee98e9b12e9197d_u128.to_be_bytes();
    // SAFETY: every pointer comes from the slice whose length goes with it.
    let run = |key: &[u8], iv: &[u8], data: &mut [u8]| unsafe {
        abb_aes128_cbc_decrypt(
            key.as_ptr(),
            key.len(),
            iv.as_ptr(),
            iv.len(),
            data.as_mut_ptr(),
            data.len(),
        )
    };
    assert_eq!(run(&key, &iv, &mut data), OK);
    assert_eq!(
        u128::from_be_bytes(data),
        0x6bc1bee22e409f96e93d7e117393172a
    );
    assert_eq!(run(&key, &iv, &mut data[..15]), UNREADABLE);
    assert_eq!(run(&key[..15], &iv, &mut data), UNREADABLE);
}

#[test]
fn random_bytes_fill_the_whole_buffer() {
    let mut one = [0_u8; 64];
    let mut two = [0_u8; 64];
    // SAFETY: as above.
    unsafe {
        assert_eq!(abb_random(one.as_mut_ptr(), one.len()), OK);
        assert_eq!(abb_random(two.as_mut_ptr(), two.len()), OK);
    }
    assert_ne!(one, two);
    assert_ne!(one[48..], [0; 16]);
}
