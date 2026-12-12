//! Names reserved for the host and the environment grant (TECHNICAL 4.2).

const EXACT: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "TMPDIR",
    "SHELL",
    "PATH",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "GIT_SSL_CAINFO",
    "XDG_CONFIG_HOME",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
];
const FAMILIES: &[&str] = &[
    "LC_", "XDG_", "CLAUDE_", "HTTP_", "HTTPS_", "ALL_", "NO_", "SSL_", "CURL_", "GIT_", "GITHUB_",
    "GH_", "CARGO_", "WATANE_",
];

pub fn protected_name(name: &str) -> bool {
    EXACT.contains(&name)
        || FAMILIES
            .iter()
            .any(|prefix| *prefix != "WATANE_" && name.starts_with(prefix))
        || (name.starts_with("WATANE_") && !name.starts_with("WATANE_VAULT_"))
}

pub fn prefix_overlaps_protected(prefix: &str) -> bool {
    if prefix.starts_with("WATANE_") {
        return !prefix.starts_with("WATANE_VAULT_");
    }
    EXACT.iter().any(|name| name.starts_with(prefix))
        || FAMILIES
            .iter()
            .filter(|family| **family != "WATANE_")
            .any(|family| family.starts_with(prefix) || prefix.starts_with(family))
}

pub fn valid_prefix(prefix: &str) -> bool {
    (4..=64).contains(&prefix.len())
        && prefix.as_bytes()[0].is_ascii_uppercase()
        && prefix.ends_with('_')
        && prefix
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && !prefix_overlaps_protected(prefix)
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_uppercase() || b == b'_')
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn env_prefix_grant_registry() {
        assert!(valid_prefix("WATANE_VAULT_"));
        assert!(valid_prefix("WATANE_VAULT_JEV_"));
        assert!(valid_prefix("HOMEBREW_"));
        assert!(valid_prefix("PATH_"));
        assert!(valid_prefix("USER_"));
        assert!(valid_prefix("LANGUAGE_"));
        for prefix in [
            "WATANE_",
            "WATANE_DRIVER_",
            "WATANE_VAULTX_",
            "CLAUDE_CODE_",
            "HTTPS_",
            "LC_FOO_",
            "XDG_",
            "GITHUB_",
            "GH_",
            "CARGO_",
        ] {
            assert!(!valid_prefix(prefix), "{prefix}");
        }
        assert!(protected_name("CLAUDE_CODE_OAUTH_TOKEN"));
        assert!(protected_name("HTTPS_PROXY"));
        assert!(protected_name("LC_FOO"));
        assert!(protected_name("GITHUB_TOKEN"));
        assert!(protected_name("GH_TOKEN"));
        assert!(protected_name("CARGO_REGISTRIES_CRATES_IO_TOKEN"));
        assert!(!protected_name("WATANE_VAULT_JEV_KEY"));
    }
}
