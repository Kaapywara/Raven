use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use url::Url;

use crate::domain::models::RavenError;

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "auth",
    "sig",
    "signature",
    "key",
    "apikey",
    "api_key",
    "cookie",
    "cookies",
    "expires",
    "password",
    "passwd",
    "secret",
    "session",
    "invite_code",
];

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validates URL syntax, scheme (HTTP/HTTPS only), absence of embedded credentials,
/// and blocks obviously local/private hostnames or literal private IPs.
pub fn validate_url_syntax(raw: &str) -> Result<Url, RavenError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RavenError::InvalidUrl(
            "informe um endereço HTTP ou HTTPS.".into(),
        ));
    }
    if trimmed.starts_with('-') {
        return Err(RavenError::InvalidUrl(
            "o endereço não pode começar com hífen.".into(),
        ));
    }
    if trimmed.len() > 4096 {
        return Err(RavenError::InvalidUrl(
            "endereço excede o limite de 4096 caracteres.".into(),
        ));
    }

    let parsed = Url::parse(trimmed)
        .map_err(|_| RavenError::InvalidUrl("formato de URL não reconhecido.".into()))?;

    match parsed.scheme() {
        "http" | "https" => {}
        scheme => {
            return Err(RavenError::InvalidUrl(format!(
                "esquema '{scheme}' não permitido; use apenas http:// ou https://."
            )));
        }
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(RavenError::BlockedNetworkTarget(
            "credenciais embutidas na URL não são permitidas.".into(),
        ));
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| RavenError::InvalidUrl("host ausente na URL.".into()))?;

    let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
    if host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err(RavenError::BlockedNetworkTarget(format!(
            "host local '{host}' bloqueado."
        )));
    }

    if let Ok(ip) = host_lower.trim_matches(['[', ']']).parse::<IpAddr>() {
        validate_ip_address(ip)?;
    }

    Ok(parsed)
}

pub fn validate_ip_address(ip: IpAddr) -> Result<(), RavenError> {
    match ip {
        IpAddr::V4(v4) => validate_ipv4(v4),
        IpAddr::V6(v6) => validate_ipv6(v6),
    }
}

fn validate_ipv4(ip: Ipv4Addr) -> Result<(), RavenError> {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    let is_benchmark = octets[0] == 198 && (octets[1] == 18 || octets[1] == 19);
    let is_reserved = octets[0] >= 240;

    if ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_cgnat
        || is_benchmark
        || is_reserved
    {
        return Err(RavenError::BlockedNetworkTarget(format!(
            "endereço IP privado/local ({ip}) não permitido."
        )));
    }
    Ok(())
}

fn validate_ipv6(ip: Ipv6Addr) -> Result<(), RavenError> {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return validate_ipv4(v4);
    }

    let seg0 = ip.segments()[0];
    let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
    let is_unicast_link_local = (seg0 & 0xffc0) == 0xfe80;

    if ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_unique_local
        || is_unicast_link_local
    {
        return Err(RavenError::BlockedNetworkTarget(format!(
            "endereço IPv6 privado/local ({ip}) não permitido."
        )));
    }
    Ok(())
}

/// Resolves DNS for a validated URL and rejects any private/loopback/link-local IP.
pub async fn resolve_and_validate_host(url: &Url) -> Result<Vec<SocketAddr>, RavenError> {
    let host = url
        .host_str()
        .ok_or_else(|| RavenError::InvalidUrl("host ausente.".into()))?;
    let port = url.port_or_known_default().unwrap_or(443);

    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| {
            RavenError::Network(format!("não foi possível resolver DNS de '{host}': {e}"))
        })?
        .collect();

    if addrs.is_empty() {
        return Err(RavenError::Network(format!(
            "nenhum endereço IP retornado para '{host}'."
        )));
    }

    for addr in &addrs {
        validate_ip_address(addr.ip())?;
    }

    Ok(addrs)
}

/// Redacts sensitive query parameters before logging or storing URLs.
pub fn redact_sensitive_query_params(url: &Url) -> String {
    if url.query().is_none() {
        return url.to_string();
    }

    let mut clean = url.clone();
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| {
            let lower = k.to_ascii_lowercase();
            let is_sensitive = SENSITIVE_QUERY_KEYS
                .iter()
                .any(|s| lower == *s || lower.contains(s));
            if is_sensitive {
                (k.into_owned(), "REDACTED".to_string())
            } else {
                (k.into_owned(), v.into_owned())
            }
        })
        .collect();

    clean.query_pairs_mut().clear().extend_pairs(pairs);
    clean.to_string()
}

/// Sanitizes an untrusted filename stem, preventing path traversal and Windows reserved names.
pub fn sanitize_filename(raw: &str, default_stem: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(120));

    for ch in raw.chars() {
        let forbidden = matches!(
            ch,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'
        ) || ch.is_control();

        if forbidden {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }

    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }

    let trimmed = cleaned.trim().trim_matches(|c| c == '.' || c == ' ');
    let mut result: String = trimmed.chars().take(120).collect();
    result = result.trim_end_matches(['.', ' ']).to_string();

    if result.is_empty() || result.chars().all(|c| c == '_') {
        result = default_stem.to_string();
    }

    let upper = result.to_ascii_uppercase();
    let base_check = upper.split('.').next().unwrap_or("");
    if WINDOWS_RESERVED_NAMES.contains(&base_check) {
        result = format!("_{result}");
    }

    result
}

pub fn validate_destination_dir(raw: &str) -> Result<PathBuf, RavenError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RavenError::InvalidDestination(
            "selecione uma pasta de destino.".into(),
        ));
    }
    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(RavenError::InvalidDestination(format!(
            "a pasta '{trimmed}' não existe."
        )));
    }
    if !path.is_dir() {
        return Err(RavenError::InvalidDestination(format!(
            "'{trimmed}' não é um diretório."
        )));
    }
    Ok(path)
}

/// Returns a non-colliding file path inside `dir` to prevent silent overwrites.
pub fn resolve_unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let safe_stem = sanitize_filename(stem, "raven-media");
    let safe_ext = sanitize_filename(ext, "mp4")
        .trim_start_matches('.')
        .to_string();

    let candidate = dir.join(format!("{safe_stem}.{safe_ext}"));
    if !candidate.exists() {
        return candidate;
    }

    for index in 1..=9999 {
        let numbered = dir.join(format!("{safe_stem} ({index}).{safe_ext}"));
        if !numbered.exists() {
            return numbered;
        }
    }

    dir.join(format!(
        "{safe_stem}-{}.{safe_ext}",
        uuid::Uuid::new_v4().simple()
    ))
}

/// Verifies that the destination filesystem has at least `min_bytes` available.
pub fn check_free_disk_space(dir: &Path, min_bytes: u64) -> Result<u64, RavenError> {
    let available = fs2::available_space(dir).map_err(|e| {
        RavenError::InvalidDestination(format!(
            "não foi possível verificar espaço livre em disco: {e}"
        ))
    })?;
    if available < min_bytes {
        return Err(RavenError::InsufficientDiskSpace(format!(
            "disponível {:.1} MB, necessário ao menos {:.1} MB.",
            available as f64 / (1024.0 * 1024.0),
            min_bytes as f64 / (1024.0 * 1024.0)
        )));
    }
    Ok(available)
}

/// Validates optional trim bounds (`start >= 0`, `end > start`).
pub fn validate_trim_bounds(
    start: Option<f64>,
    end: Option<f64>,
) -> Result<(Option<f64>, Option<f64>), RavenError> {
    let s = start.filter(|v| v.is_finite() && *v > 0.0);
    let e = end.filter(|v| v.is_finite() && *v > 0.0);

    if let Some(sv) = start {
        if !sv.is_finite() || sv < 0.0 {
            return Err(RavenError::IncompatibleFormat(
                "tempo inicial de corte deve ser maior ou igual a zero.".into(),
            ));
        }
    }
    if let Some(ev) = end {
        if !ev.is_finite() || ev <= 0.0 {
            return Err(RavenError::IncompatibleFormat(
                "tempo final de corte deve ser maior que zero.".into(),
            ));
        }
    }
    if let (Some(sv), Some(ev)) = (s, e) {
        if ev <= sv {
            return Err(RavenError::IncompatibleFormat(
                "o tempo final do corte deve ser maior que o tempo inicial.".into(),
            ));
        }
    }
    Ok((s, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn accepts_public_https_urls() {
        let u = validate_url_syntax("https://pin.it/xfxYDj93E").unwrap();
        assert_eq!(u.scheme(), "https");
        assert_eq!(u.host_str(), Some("pin.it"));
    }

    #[test]
    fn blocks_non_http_schemes_and_flags() {
        assert!(validate_url_syntax("file:///etc/passwd").is_err());
        assert!(validate_url_syntax("javascript:alert(1)").is_err());
        assert!(validate_url_syntax("ftp://example.com/a.mp4").is_err());
        assert!(validate_url_syntax("--exec=calc.exe").is_err());
    }

    #[test]
    fn blocks_localhost_private_and_link_local_ips() {
        assert!(validate_url_syntax("http://localhost:8080/a.mp4").is_err());
        assert!(validate_url_syntax("http://127.0.0.1/video.mp4").is_err());
        assert!(validate_url_syntax("http://10.0.0.5/video.mp4").is_err());
        assert!(validate_url_syntax("http://192.168.1.1/video.mp4").is_err());
        assert!(validate_url_syntax("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_url_syntax("http://[::1]/video.mp4").is_err());
    }

    #[test]
    fn blocks_embedded_credentials() {
        assert!(validate_url_syntax("https://user:pass@example.com/video.mp4").is_err());
    }

    #[test]
    fn redacts_sensitive_query_tokens() {
        let u =
            Url::parse("https://cdn.example.com/v.mp4?token=abc123&quality=1080p&sig=xyz").unwrap();
        let redacted = redact_sensitive_query_params(&u);
        assert!(redacted.contains("token=REDACTED"));
        assert!(redacted.contains("sig=REDACTED"));
        assert!(redacted.contains("quality=1080p"));
        assert!(!redacted.contains("abc123"));
    }

    #[test]
    fn sanitizes_traversal_and_windows_reserved_names() {
        assert_eq!(
            sanitize_filename("../../evil:name?.mp4", "fallback"),
            "____evil_name_.mp4"
        );
        assert_eq!(sanitize_filename("CON", "fallback"), "_CON");
        assert_eq!(sanitize_filename("   ...  ", "fallback"), "fallback");
    }

    #[test]
    fn avoids_silent_overwrite() {
        let dir = tempdir().unwrap();
        let first = resolve_unique_path(dir.path(), "raven-clip", "mp4");
        fs::write(&first, b"test").unwrap();
        let second = resolve_unique_path(dir.path(), "raven-clip", "mp4");
        assert_ne!(first, second);
        assert!(second
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("(1)"));
    }
}
