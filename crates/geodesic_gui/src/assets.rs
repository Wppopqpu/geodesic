use std::path::PathBuf;

/// Resolves the external asset directory for development and packaged builds.
///
/// Android's asset reader uses the APK asset root directly. Desktop builds
/// prefer the directory beside the executable, then the packaged share path,
/// and finally the workspace source tree.
pub(crate) fn directory() -> PathBuf {
    if let Some(path) = std::env::var_os("GEODESIC_ASSET_DIR") {
        return PathBuf::from(path);
    }

    #[cfg(target_os = "android")]
    {
        return PathBuf::from("assets");
    }

    #[cfg(not(target_os = "android"))]
    {
        let mut candidates = Vec::new();
        if let Ok(executable) = std::env::current_exe()
            && let Some(directory) = executable.parent()
        {
            candidates.push(directory.join("assets"));
            if let Some(prefix) = directory.parent() {
                candidates.push(prefix.join("share/geodesic/assets"));
            }
        }
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        candidates.push(PathBuf::from("assets"));
        candidates.push(PathBuf::from("../../assets"));

        candidates
            .into_iter()
            .map(std::fs::canonicalize)
            .find_map(Result::ok)
            .unwrap_or_else(|| PathBuf::from("../../assets"))
    }
}

#[cfg(test)]
mod tests {
    use super::directory;

    #[test]
    fn source_checkout_resolves_workspace_assets() {
        assert!(directory().join("locales/en-US/main.ftl").is_file());
        assert!(directory().join("locales/zh-CN/main.ftl").is_file());
    }
}
