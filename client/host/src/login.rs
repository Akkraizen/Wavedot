use super::*;
use std::time::Instant;
use tokio::{fs, io::AsyncWriteExt};
use wavedot_plugin_api::LoginResult;

#[derive(Serialize, Deserialize)]
pub(crate) struct Session {
    token: String,
    account: String,
}

pub(crate) async fn restore(root: &std::path::Path, entry: &mut Entry) {
    let Some(login) = entry.manifest.device_login else {
        return;
    };
    let path = root.join(format!("{}.session", entry.manifest.id));
    if let Ok(bytes) = fs::read(path).await {
        if let Ok(session) = serde_json::from_slice::<Session>(&bytes) {
            entry.ctx.settings.insert(login.field.into(), session.token);
            entry.account = Some(session.account);
        }
    }
}

pub(crate) async fn save(
    root: &std::path::Path,
    id: &str,
    session: Option<&Session>,
) -> Result<()> {
    let path = root.join(format!("{id}.session"));
    if let Some(session) = session {
        let temp = root.join(format!(".{}.tmp", nonce()));
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut out = options.open(&temp).await?;
        let result = async {
            out.write_all(&serde_json::to_vec(session)?).await?;
            out.sync_all().await?;
            drop(out);
            fs::rename(&temp, path).await?;
            Ok(())
        }
        .await;
        if result.is_err() {
            let _ = fs::remove_file(temp).await;
        }
        result
    } else {
        match fs::remove_file(path).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

pub(crate) struct Pending {
    id: String,
    code: String,
    expires: Instant,
    next: Instant,
    interval: Duration,
    polling: Arc<Mutex<()>>,
}

#[derive(Deserialize)]
pub(crate) struct Request {
    source: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    remember: bool,
}

fn wait(delay: Duration) -> Json<Value> {
    Json(json!({"retry_ms":delay.as_millis().max(1)}))
}

pub(crate) async fn start(State(host): State<Host>, Json(p): Json<Request>) -> Api {
    let entry = host
        .registry
        .lock()
        .await
        .get(&p.source)
        .filter(|e| {
            e.enabled
                && e.status != "Invalid connection settings"
                && e.manifest.api == wavedot_plugin_api::API_VERSION
                && e.manifest.device_login.is_some()
        })
        .cloned()
        .ok_or(bad("Enable the plugin before signing in"))?;
    let code = tokio::time::timeout(
        Duration::from_secs(15),
        entry.plugin.start_login(&entry.ctx, &nonce()),
    )
    .await
    .map_err(|_| bad("Sign-in timed out"))?
    .map_err(|_| bad("Could not request a sign-in code"))?;
    if code.device_code.is_empty()
        || code.user_code.is_empty()
        || code.user_code == code.device_code
        || !(1..=86400).contains(&code.expires_in)
        || code.interval > code.expires_in
    {
        return Err(bad("Invalid sign-in code"));
    }
    let _guard = host.configuring.lock().await;
    if host
        .registry
        .lock()
        .await
        .get(&p.source)
        .map(|e| e.revision)
        != Some(entry.revision)
    {
        return Err(bad("Settings changed. Start again."));
    }
    let id = nonce();
    let interval = Duration::from_secs(code.interval.max(1));
    let now = Instant::now();
    host.logins.lock().await.insert(
        p.source,
        Pending {
            id: id.clone(),
            code: code.device_code,
            expires: now + Duration::from_secs(code.expires_in),
            next: now + interval,
            interval,
            polling: Default::default(),
        },
    );
    Ok(Json(
        json!({"id":id,"user_code":code.user_code,"expires_in":code.expires_in,"retry_ms":interval.as_millis()}),
    ))
}

pub(crate) async fn cancel(State(host): State<Host>, Json(p): Json<Request>) -> Api {
    let mut logins = host.logins.lock().await;
    if logins.get(&p.source).is_some_and(|s| s.id == p.id) {
        logins.remove(&p.source);
    }
    Ok(Json(json!({})))
}

pub(crate) async fn poll(State(host): State<Host>, Json(p): Json<Request>) -> Api {
    let cancelled = || bad("Sign-in cancelled");
    let (code, _polling) = {
        let mut logins = host.logins.lock().await;
        let s = logins
            .get_mut(&p.source)
            .filter(|s| s.id == p.id)
            .ok_or_else(cancelled)?;
        let now = Instant::now();
        if now >= s.expires {
            logins.remove(&p.source);
            return Err(bad("Code expired. Request a new one."));
        }
        if now < s.next {
            return Ok(wait(s.next - now));
        }
        let Ok(lock) = s.polling.clone().try_lock_owned() else {
            return Ok(wait(s.interval));
        };
        s.next = now + s.interval;
        (s.code.clone(), lock)
    };
    let mut entry = host
        .registry
        .lock()
        .await
        .get(&p.source)
        .cloned()
        .ok_or_else(cancelled)?;
    let login = entry.manifest.device_login.ok_or_else(cancelled)?;
    let result = tokio::time::timeout(
        Duration::from_secs(25),
        entry.plugin.poll_login(&entry.ctx, &code),
    )
    .await;
    if let Ok(Ok(LoginResult::Authorized { token, account })) = &result {
        if !token.is_empty() {
            entry.ctx.settings.insert(login.field.into(), token.clone());
            entry.account = Some(account.clone());
            entry.revision += 1;
            entry.reload().await;
        }
    }
    let _guard = host.configuring.lock().await;
    let mut logins = host.logins.lock().await;
    let s = logins
        .get_mut(&p.source)
        .filter(|s| s.id == p.id)
        .ok_or_else(cancelled)?;
    let result = match result {
        Ok(Ok(result)) => result,
        _ => {
            logins.remove(&p.source);
            return Err(bad("Could not confirm sign-in. Please try again."));
        }
    };
    if matches!(result, LoginResult::SlowDown | LoginResult::Pending) {
        if matches!(result, LoginResult::SlowDown) {
            s.interval += Duration::from_secs(5);
        }
        s.next = Instant::now() + s.interval;
        return Ok(wait(s.interval));
    }
    let expired = Instant::now() >= s.expires;
    logins.remove(&p.source);
    drop(logins);
    if expired {
        return Err(bad("Code expired. Request a new one."));
    }
    let session = match result {
        LoginResult::Authorized { token, account } if !token.is_empty() => {
            Session { token, account }
        }
        LoginResult::Denied => return Err(bad("Sign-in declined")),
        _ => return Err(bad("Code expired. Request a new one.")),
    };
    if !entry.ready() {
        return Err(bad("Could not verify the account"));
    }
    save(&host.root, &p.source, p.remember.then_some(&session))
        .await
        .map_err(|_| bad("Could not save this session"))?;
    let view = entry.view();
    host.replace(entry).await;
    Ok(Json(json!({"plugin":view})))
}
