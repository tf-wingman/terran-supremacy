use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// The launcher supplies the installed resource directory. Direct Cargo runs
/// still resolve web files and local credentials beside the workspace manifest.
pub(crate) fn root() -> PathBuf {
    env::var_os("TERRAN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
}

/// Never include parse errors in logs. TOML errors can contain the original line.
fn read_key(path: &Path) -> Option<String> {
    let toml: toml::Value = toml::from_str(&fs::read_to_string(path).ok()?).ok()?;
    Some(
        toml.get("ai")?
            .get("openai")?
            .get("api_key")?
            .as_str()?
            .trim()
            .to_owned(),
    )
}

pub fn openai_key() -> Option<String> {
    env::var("OPENAI_API_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            let root = root();
            [".env.toml", ".env.toml.example"]
                .iter()
                .filter_map(|name| read_key(&root.join(name)))
                .find(|key| !key.is_empty())
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn credentials_stay_optional() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), "[ai.openai]\napi_key = ' test-token '").unwrap();
        assert_eq!(super::read_key(temp.path()).as_deref(), Some("test-token"));
        std::fs::write(temp.path(), "[invalid").unwrap();
        assert!(super::read_key(temp.path()).is_none());
    }
}
