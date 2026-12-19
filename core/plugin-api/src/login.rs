use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
pub struct DeviceLogin {
    pub field: &'static str,
    pub verification_url: &'static str,
}

pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub interval: u64,
    pub expires_in: u64,
}

pub enum LoginResult {
    Pending,
    SlowDown,
    Denied,
    Expired,
    Authorized { token: String, account: String },
}
