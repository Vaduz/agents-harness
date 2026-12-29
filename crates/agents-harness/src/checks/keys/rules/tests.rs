//! For each rule, a line that stops a commit and a similar line that does not. The values are built when the test
//! runs: no line of this file looks like a key.

use super::*;

/// Letters and digits in turn, `length` of them.
fn random(length: usize) -> String {
    "q7Rm2Xk9Wb4Tn8Yc3Hd6Jf1Lg5Ps0Vz".chars().cycle().take(length).collect()
}

fn upper(length: usize) -> String {
    random(length).to_ascii_uppercase()
}

fn rules_of(line: &str) -> Vec<&'static str> {
    find(line).into_iter().map(|(rule, _)| rule).collect()
}

#[test]
fn each_shape_rule_has_a_line_it_stops_and_a_similar_line_it_does_not() {
    let dashes = "-----";
    let header = format!("{dashes}BEGIN RSA PRIVATE KEY{dashes}");
    let rows: Vec<(&str, String, String)> = vec![
        (
            "private-key",
            header.clone(),
            format!("const HEADER: &str = \"{header}\";"),
        ),
        (
            "private-key",
            format!("\"key\": \"{header}\\n{}\"", random(32)),
            format!("{dashes}BEGIN PUBLIC KEY{dashes}"),
        ),
        (
            "aws-access-key",
            format!("id {}{}", "AKIA", upper(16)),
            format!("id {}{}", "AKIA", upper(15)),
        ),
        (
            "github-token",
            format!("{}{}", "ghp_", random(36)),
            format!("{}{}", "ghp_", random(20)),
        ),
        (
            "github-token",
            format!("{}{}", "github_pat_", random(50)),
            format!("{}{}", "github_path_", random(50)),
        ),
        (
            "anthropic-key",
            format!("{}{}", "sk-ant-", random(60)),
            format!("{}{}", "sk-ant-", "x".repeat(60)),
        ),
        (
            "openai-key",
            format!("{}{}", "sk-proj-", random(48)),
            format!("{}{}", "task-proj-", random(48)),
        ),
        (
            "slack-token",
            format!("{}{}-{}", "xoxb-", "1234567890", random(20)),
            format!("{}{}", "xoxb-", "your-token-here"),
        ),
        (
            "google-api-key",
            format!("{}{}", "AIza", random(35)),
            format!("{}{}", "AIza", random(20)),
        ),
        (
            "stripe-key",
            format!("{}{}", "sk_live_", random(24)),
            format!("{}{}", "sk_test_", random(24)),
        ),
    ];
    for (rule, stops, passes) in rows {
        assert!(rules_of(&stops).contains(&rule), "{rule} stops {stops}");
        assert!(!rules_of(&passes).contains(&rule), "{rule} passes {passes}");
    }
}

#[test]
fn a_literal_value_given_to_a_secret_name_stops() {
    let value = random(32);
    for line in [
        format!("    \"ACME_API_KEY\": \"{value}\","),
        format!("\\\"SERVICE_TOKEN\\\":\\\"{value}\\\""),
        format!("DB_PASSWORD={value}"),
        format!("export client_secret='{value}'"),
        format!("  apiKey: {value}"),
        format!("password: {value} # the database"),
        format!("secret_access_key = \"{value}\""),
        format!("const AUTH_TOKEN: &str = \"{value}\";"),
        format!("API_KEY_PROD={value} run --fast"),
        format!("2026-01-01 request token={value} status=200"),
        format!("env[\"SECRET_KEY_BASE\"] = \"{value}\""),
        format!("\"env\": [\"API_KEY={value}\"]"),
        "password: MyPassword123456".to_string(),
    ] {
        assert_eq!(rules_of(&line), [NAMED_VALUE], "{line}");
    }
}

#[test]
fn a_reference_a_name_a_path_a_hash_and_a_placeholder_pass() {
    let value = random(32);
    for line in [
        "token: ${{ secrets.DEPLOY_TOKEN_V2_PRODUCTION }}".to_string(),
        "API_TOKEN=$UPSTREAM_API_TOKEN_2".to_string(),
        "API_TOKEN=\"${UPSTREAM_API_TOKEN_2}\"".to_string(),
        "const apiKey = process.env.ACME_API_KEY_V2;".to_string(),
        "apiKey: process.env.ACME_API_KEY_V2,".to_string(),
        "token = os.environ[\"ACME_TOKEN_V2\"]".to_string(),
        "password = derive_password2(salt, rounds)".to_string(),
        "token = self.session.current_token2".to_string(),
        "next_token = previous_token_of_page_2".to_string(),
        "secret = previousSecret2 + suffix".to_string(),
        "token_url: \"https://id.invalid/oauth2/token\"".to_string(),
        "private_key: ./certificates/server2048.pem".to_string(),
        "private_key = \"certs/dev2/server-private.pem\"".to_string(),
        "secretName: web-tls-certificate-2026".to_string(),
        "secret: web-tls-certificate-2026".to_string(),
        "api_key: \"ACME_PRODUCTION_API_KEY_V2\"".to_string(),
        format!("api_key_env = \"{value}\""),
        format!("password_hash = \"{value}\""),
        format!("\"csrf-token\": \"sha512-{value}\""),
        format!("checksum = \"{value}\""),
        "API_KEY=your_api_key_goes_here_1".to_string(),
        "API_KEY=xxxxxxxxxxxxxxxx1234".to_string(),
        "password = \"example-password-123\"".to_string(),
        "password = \"short1pass\"".to_string(),
        "password = \"onlylettersandnothingelse\"".to_string(),
        "secret = \"a sentence of 16 or more\"".to_string(),
        "max_tokens = 1000000000000000".to_string(),
        "generate_private_key: x25519_generate_private_key,".to_string(),
        "private_key: PKCS8PrivateKeyTypes,".to_string(),
        "consumer_secret=\"consumer_secret:42\"".to_string(),
    ] {
        assert!(rules_of(&line).is_empty(), "{line}");
    }
}

#[test]
fn the_range_of_a_hit_is_the_value() {
    let value = random(32);
    let line = format!("API_KEY={value}");
    assert_eq!(find(&line), [(NAMED_VALUE, 8..line.len())]);
}

// How `env`, a dotenv file, a YAML block and a log of JSON hold a key of several lines.
#[test]
fn a_private_key_header_stops_where_a_key_begins() {
    let dashes = "-----";
    let header = format!("{dashes}BEGIN RSA PRIVATE KEY{dashes}");
    for line in [
        format!("PRIVATE_KEY={header}"),
        format!("KEY=\"{header}"),
        format!("key: |- {header}"),
        format!("pem = \"\"\"{header}"),
        format!("\"env\": \"{header}\\\\n{}\"", random(32)),
        format!("\"env\": \"{header}\\\\r\\\\n{}\"", random(32)),
    ] {
        assert_eq!(rules_of(&line), [PRIVATE_KEY], "{line}");
    }
    for line in [
        format!("const HEADER: &str = \"{header}\";"),
        format!("if line == \"{header}\" {{"),
        format!("the line `{header}` starts a key"),
    ] {
        assert!(rules_of(&line).is_empty(), "{line}");
    }
}
