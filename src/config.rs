use std::path::PathBuf;

/// Debug builds are the development edition: own port and data dir, so a dev
/// build can run beside the installed release without touching its data.
const DEV: bool = cfg!(debug_assertions);

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub port: u16,
    pub data_dir: PathBuf,
}

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        let base = dirs::data_dir()
            .ok_or_else(|| anyhow::anyhow!("no per-user data directory on this system"))?;
        Self::resolve(|key| std::env::var(key).ok(), DEV, base)
    }

    fn resolve(
        env: impl Fn(&str) -> Option<String>,
        dev: bool,
        base: PathBuf,
    ) -> anyhow::Result<Self> {
        let port = match env("HELM_CORE_PORT") {
            Some(raw) => raw.parse().map_err(|_| {
                anyhow::anyhow!("HELM_CORE_PORT must be a port number, got {raw:?}")
            })?,
            None if dev => 7778,
            None => 7777,
        };
        let data_dir = env("HELM_CORE_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join(if dev { "helm-core-dev" } else { "helm-core" }));
        Ok(Self { port, data_dir })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn release_and_dev_editions_never_share_port_or_data() {
        let base = PathBuf::from("/data");
        let release = Config::resolve(no_env, false, base.clone()).unwrap();
        let dev = Config::resolve(no_env, true, base).unwrap();
        assert_ne!(release.port, dev.port);
        assert_ne!(release.data_dir, dev.data_dir);
    }

    #[test]
    fn environment_overrides_defaults() {
        let env = |key: &str| match key {
            "HELM_CORE_PORT" => Some("9000".into()),
            "HELM_CORE_DATA_DIR" => Some("/tmp/x".into()),
            _ => None,
        };
        let config = Config::resolve(env, false, PathBuf::from("/data")).unwrap();
        assert_eq!(
            config,
            Config {
                port: 9000,
                data_dir: PathBuf::from("/tmp/x")
            }
        );
    }

    #[test]
    fn invalid_port_is_rejected() {
        let env = |key: &str| (key == "HELM_CORE_PORT").then(|| "nope".to_string());
        assert!(Config::resolve(env, false, PathBuf::from("/data")).is_err());
    }
}
