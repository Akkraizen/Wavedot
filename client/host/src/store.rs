use super::*;
use std::path::Path;
use tokio::{fs, io::AsyncWriteExt};

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Preference {
    pub enabled: bool,
    pub values: BTreeMap<String, String>,
}

pub(crate) type Preferences = BTreeMap<String, Preference>;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub library: Library,
    pub preferences: Preferences,
    #[serde(default)]
    pub modules: BTreeMap<String, String>,
    #[serde(default)]
    pub waves: BTreeMap<String, WaveHistory>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct WaveHistory {
    pub recent: Vec<Track>,
    pub round: u64,
    pub cursors: BTreeMap<String, String>,
}

impl Snapshot {
    pub async fn read(dir: &Path) -> Result<Self> {
        match fs::read(dir.join("library.json")).await {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub async fn save(&self, dir: &Path) -> Result<(), (axum::http::StatusCode, &'static str)> {
        self.write(dir)
            .await
            .map_err(|_| bad("Could not save your library"))
    }
    async fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join("library.tmp");
        let mut options = fs::OpenOptions::new();
        options.write(true).truncate(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&path).await?;
        file.write_all(&serde_json::to_vec(self)?).await?;
        file.sync_all().await?;
        drop(file);
        fs::rename(path, dir.join("library.json")).await?;
        Ok(())
    }
}
