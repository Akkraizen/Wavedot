use super::*;

const CLIENT_ID: &str = match option_env!("WAVEDOT_YANDEX_CLIENT_ID") {
    Some(id) => id,
    None => "23cabbbdc6cd418abb4b39c32c41195d",
};
const VERIFY: &str = "https://oauth.yandex.ru/device";

fn client_secret() -> &'static str {
    #[cfg(local_device_secret)]
    let default = include_str!("../device-secret.local");
    #[cfg(not(local_device_secret))]
    let default = "";
    option_env!("WAVEDOT_YANDEX_CLIENT_SECRET")
        .unwrap_or(default)
        .trim()
}

pub(super) fn capability() -> Option<DeviceLogin> {
    (!client_secret().is_empty()).then_some(DeviceLogin {
        field: "token",
        verification_url: VERIFY,
    })
}

fn parse_code(v: &Value) -> Result<DeviceCode> {
    let code = text(v, "device_code");
    let display = text(v, "user_code");
    ensure!(
        !code.is_empty() && !display.is_empty() && display != code,
        "Invalid device code"
    );
    Ok(DeviceCode {
        device_code: code.into(),
        user_code: display.into(),
        interval: v["interval"].as_u64().unwrap_or(5).max(3),
        expires_in: v["expires_in"].as_u64().unwrap_or(600),
    })
}

pub(super) async fn start(ctx: &Context, device_id: &str) -> Result<DeviceCode> {
    let response = request(ctx.http.post("https://oauth.yandex.ru/device/code").form(&[
        ("client_id", CLIENT_ID),
        ("device_id", device_id),
        ("device_name", "Wavedot"),
    ]))
    .await?;
    parse_code(&response)
}

fn pending(v: &Value) -> Result<Option<LoginResult>> {
    Ok(match text(v, "error") {
        "authorization_pending" => Some(LoginResult::Pending),
        "slow_down" => Some(LoginResult::SlowDown),
        "expired_token" | "invalid_grant" | "bad_verification_code" => Some(LoginResult::Expired),
        "access_denied" | "authorization_declined" => Some(LoginResult::Denied),
        "" if !text(v, "access_token").is_empty() => None,
        _ => bail!("Authorization failed"),
    })
}

pub(super) async fn poll(ctx: &Context, code: &str) -> Result<LoginResult> {
    let response = ctx
        .http
        .post("https://oauth.yandex.ru/token")
        .form(&[
            ("grant_type", "device_code"),
            ("code", code),
            ("client_id", CLIENT_ID),
            ("client_secret", client_secret()),
        ])
        .send()
        .await?;
    let status = response.status();
    let value: Value = response.json().await?;
    if let Some(result) = pending(&value)? {
        return Ok(result);
    }
    ensure!(status.is_success(), "Token request failed");
    let token = text(&value, "access_token").to_owned();
    let mut signed = ctx.clone();
    signed.settings.insert("token".into(), token.clone());
    let info = data(api(&signed, "account/status", false)?).await?;
    let a = &info["account"];
    let uid = id(&a["uid"]);
    ensure!(uid.parse::<u64>().is_ok(), "Missing account");
    let account = [text(a, "login"), text(a, "displayName"), uid.as_str()]
        .into_iter()
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default()
        .to_owned();
    Ok(LoginResult::Authorized { token, account })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_codes_and_handle_poll_responses() {
        let v =
            json!({"device_code":"private","user_code":"0012345","interval":6,"expires_in":300});
        let c = parse_code(&v).unwrap();
        assert_eq!(c.user_code, "0012345");
        assert_eq!(c.interval, 6);
        assert!(parse_code(&json!({"device_code":"private"})).is_err());
        assert!(matches!(
            pending(&json!({"error":"authorization_pending"})),
            Ok(Some(LoginResult::Pending))
        ));
        assert!(matches!(
            pending(&json!({"error":"slow_down"})),
            Ok(Some(LoginResult::SlowDown))
        ));
        assert!(matches!(
            pending(&json!({"error":"access_denied"})),
            Ok(Some(LoginResult::Denied))
        ));
        assert!(matches!(
            pending(&json!({"error":"expired_token"})),
            Ok(Some(LoginResult::Expired))
        ));
        assert!(pending(&json!({"error":"invalid_client"})).is_err());
        assert!(pending(&json!({"access_token":"example"}))
            .unwrap()
            .is_none());
    }
}
