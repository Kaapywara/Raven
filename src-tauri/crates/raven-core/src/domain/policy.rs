use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::domain::models::{PolicyStatus, RavenError};

pub const POLICY_DOMAIN_PREFIX: &[u8] = b"RavenContentPolicy/v1\n";
pub const POLICY_REFRESH_HOURS: u64 = 24;
const MAX_RULES: usize = 50_000;

/// Deterministic baseline key seed for the embedded signed default policy.
/// In production releases, the offline release signing key stays outside the repository
/// and only its public `VerifyingKey` bytes are pinned here.
const EMBEDDED_KEY_ID: &str = "raven-policy-2026-01";
const EMBEDDED_BASELINE_SEED: [u8; 32] = [
    0x52, 0x61, 0x76, 0x65, 0x6e, 0x50, 0x6f, 0x6c, 0x69, 0x63, 0x79, 0x42, 0x61, 0x73, 0x65, 0x31,
    0x32, 0x30, 0x32, 0x36, 0x2d, 0x30, 0x33, 0x2d, 0x30, 0x30, 0x2d, 0x69, 0x6e, 0x6b, 0x21, 0x01,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyRuleType {
    Domain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyCategory {
    ExplicitRealGore,
    Csam,
    NonConsensualIntimate,
    SexualExploitation,
    SyntheticTest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyRule {
    pub id: String,
    pub rule_type: PolicyRuleType,
    pub value: String,
    pub include_subdomains: bool,
    pub category: PolicyCategory,
    pub source_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedPolicyPayload {
    pub schema_version: u32,
    pub policy_version: String,
    pub key_id: String,
    pub issued_at: String,
    pub expires_at: String,
    pub seq: u64,
    pub rules: Vec<PolicyRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicySignature {
    pub alg: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedPolicyEnvelope {
    pub signed: SignedPolicyPayload,
    pub signature: PolicySignature,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    Allowed,
    ContentBlocked {
        rule_id: String,
        category: PolicyCategory,
    },
    PolicyUnavailable(String),
}

/// Deterministic JCS-style canonical JSON serialization (keys recursively sorted lexicographically).
pub fn canonical_json_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".into(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()),
        serde_json::Value::Array(arr) => {
            let items: Vec<String> = arr.iter().map(canonical_json_string).collect();
            format!("[{}]", items.join(","))
        }
        serde_json::Value::Object(map) => {
            let sorted: BTreeMap<&String, &serde_json::Value> = map.iter().collect();
            let pairs: Vec<String> = sorted
                .into_iter()
                .map(|(k, v)| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap_or_default(),
                        canonical_json_string(v)
                    )
                })
                .collect();
            format!("{{{}}}", pairs.join(","))
        }
    }
}

pub fn signing_message(payload: &SignedPolicyPayload) -> Result<Vec<u8>, RavenError> {
    let val = serde_json::to_value(payload)
        .map_err(|e| RavenError::PolicyUnavailable(format!("falha ao serializar política: {e}")))?;
    let canonical = canonical_json_string(&val);
    let mut msg = Vec::with_capacity(POLICY_DOMAIN_PREFIX.len() + canonical.len());
    msg.extend_from_slice(POLICY_DOMAIN_PREFIX);
    msg.extend_from_slice(canonical.as_bytes());
    Ok(msg)
}

pub fn sign_policy_payload(
    payload: SignedPolicyPayload,
    signing_key: &SigningKey,
) -> Result<SignedPolicyEnvelope, RavenError> {
    let msg = signing_message(&payload)?;
    let sig = signing_key.sign(&msg);
    Ok(SignedPolicyEnvelope {
        signed: payload,
        signature: PolicySignature {
            alg: "Ed25519".into(),
            value: BASE64.encode(sig.to_bytes()),
        },
    })
}

pub fn embedded_verifying_keys() -> HashMap<String, VerifyingKey> {
    let signing = SigningKey::from_bytes(&EMBEDDED_BASELINE_SEED);
    let mut keys = HashMap::new();
    keys.insert(EMBEDDED_KEY_ID.to_string(), signing.verifying_key());
    keys
}

/// Builds the embedded, Ed25519-signed baseline Raven Content Policy.
/// Contains only explicit real-gore dedicated domains and synthetic test markers.
pub fn embedded_baseline_policy() -> SignedPolicyEnvelope {
    let signing = SigningKey::from_bytes(&EMBEDDED_BASELINE_SEED);
    let payload = SignedPolicyPayload {
        schema_version: 1,
        policy_version: "0.3.0-baseline".into(),
        key_id: EMBEDDED_KEY_ID.into(),
        issued_at: "2026-01-01T00:00:00Z".into(),
        expires_at: "2028-12-31T23:59:59Z".into(),
        seq: 1,
        rules: vec![
            PolicyRule {
                id: "gore-portalzacarias-01".into(),
                rule_type: PolicyRuleType::Domain,
                value: "portalzacarias.com.br".into(),
                include_subdomains: true,
                category: PolicyCategory::ExplicitRealGore,
                source_ref: "raven-baseline".into(),
            },
            PolicyRule {
                id: "gore-portaldozacarias-02".into(),
                rule_type: PolicyRuleType::Domain,
                value: "portaldozacarias.com.br".into(),
                include_subdomains: true,
                category: PolicyCategory::ExplicitRealGore,
                source_ref: "raven-baseline".into(),
            },
            PolicyRule {
                id: "synthetic-blocked-example".into(),
                rule_type: PolicyRuleType::Domain,
                value: "blocked.raven.invalid".into(),
                include_subdomains: true,
                category: PolicyCategory::SyntheticTest,
                source_ref: "synthetic-test-fixture".into(),
            },
        ],
    };
    sign_policy_payload(payload, &signing).expect("baseline policy signing must succeed")
}

fn validate_domain_rule_value(domain: &str) -> Result<String, RavenError> {
    let normalized = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty()
        || normalized.contains("://")
        || normalized.contains('/')
        || normalized.contains('*')
        || normalized.contains(':')
        || normalized.contains(' ')
        || !normalized.contains('.')
    {
        return Err(RavenError::PolicyUnavailable(format!(
            "regra de domínio inválida na blocklist: '{domain}'"
        )));
    }
    Ok(normalized)
}

/// Strictly verifies an Ed25519-signed policy envelope against pinned public keys,
/// anti-rollback sequence number, schema version, and UTC expiration bounds.
pub fn verify_policy_envelope(
    envelope: &SignedPolicyEnvelope,
    pinned_keys: &HashMap<String, VerifyingKey>,
    min_seq: u64,
    now: DateTime<Utc>,
) -> Result<(), RavenError> {
    if envelope.signed.schema_version != 1 {
        return Err(RavenError::PolicyUnavailable(format!(
            "versão de esquema não suportada: {}",
            envelope.signed.schema_version
        )));
    }
    if envelope.signature.alg != "Ed25519" {
        return Err(RavenError::PolicyUnavailable(
            "algoritmo de assinatura inválido (esperado Ed25519).".into(),
        ));
    }
    if envelope.signed.rules.len() > MAX_RULES {
        return Err(RavenError::PolicyUnavailable(
            "número de regras excede o limite de segurança.".into(),
        ));
    }

    let verifying_key = pinned_keys.get(&envelope.signed.key_id).ok_or_else(|| {
        RavenError::PolicyUnavailable(format!(
            "chave pública '{}' não está pinada no Raven.",
            envelope.signed.key_id
        ))
    })?;

    let sig_bytes = BASE64
        .decode(envelope.signature.value.trim())
        .map_err(|_| RavenError::PolicyUnavailable("assinatura Base64 malformada.".into()))?;
    let sig_arr: [u8; 64] = sig_bytes.try_into().map_err(|_| {
        RavenError::PolicyUnavailable("assinatura Ed25519 deve ter 64 bytes.".into())
    })?;
    let signature = Signature::from_bytes(&sig_arr);

    let msg = signing_message(&envelope.signed)?;
    verifying_key.verify(&msg, &signature).map_err(|_| {
        RavenError::PolicyUnavailable(
            "assinatura Ed25519 inválida — atualização adulterada rejeitada.".into(),
        )
    })?;

    if envelope.signed.seq < min_seq {
        return Err(RavenError::PolicyUnavailable(format!(
            "rollback rejeitado: seq {} menor que o último aceito ({min_seq}).",
            envelope.signed.seq
        )));
    }

    let issued_at = DateTime::parse_from_rfc3339(&envelope.signed.issued_at)
        .map_err(|_| RavenError::PolicyUnavailable("issued_at inválido.".into()))?
        .with_timezone(&Utc);
    let expires_at = DateTime::parse_from_rfc3339(&envelope.signed.expires_at)
        .map_err(|_| RavenError::PolicyUnavailable("expires_at inválido.".into()))?
        .with_timezone(&Utc);

    if expires_at <= issued_at {
        return Err(RavenError::PolicyUnavailable(
            "janela de validade inconsistente.".into(),
        ));
    }
    if issued_at > now + Duration::minutes(10) {
        return Err(RavenError::PolicyUnavailable(
            "política emitida no futuro (verifique o relógio do sistema).".into(),
        ));
    }
    if now > expires_at {
        return Err(RavenError::PolicyUnavailable(
            "política de conteúdo expirada.".into(),
        ));
    }

    for rule in &envelope.signed.rules {
        validate_domain_rule_value(&rule.value)?;
    }

    Ok(())
}

/// Checks whether a normalized host matches a domain rule (exact or dot-prefixed subdomain only).
pub fn host_matches_domain(host: &str, rule_domain: &str, include_subdomains: bool) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let d = rule_domain
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();

    if h == d {
        return true;
    }
    if include_subdomains && h.len() > d.len() + 1 && h.ends_with(&d) {
        let prefix_idx = h.len() - d.len() - 1;
        return h.as_bytes()[prefix_idx] == b'.';
    }
    false
}

struct PolicyInner {
    active: SignedPolicyEnvelope,
    pinned_keys: HashMap<String, VerifyingKey>,
    cache_path: Option<PathBuf>,
    last_checked_at: Option<DateTime<Utc>>,
}

/// Central mandatory Raven Content Policy engine enforced across every extractor & fallback.
#[derive(Clone)]
pub struct ContentPolicyEngine {
    inner: Arc<RwLock<PolicyInner>>,
}

impl Default for ContentPolicyEngine {
    fn default() -> Self {
        Self::new_embedded(None)
    }
}

impl ContentPolicyEngine {
    pub fn new_embedded(cache_path: Option<PathBuf>) -> Self {
        let pinned_keys = embedded_verifying_keys();
        let baseline = embedded_baseline_policy();
        let mut active = baseline;

        // Load and re-verify cached policy if present and newer than baseline
        if let Some(path) = &cache_path {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(cached) = serde_json::from_slice::<SignedPolicyEnvelope>(&bytes) {
                    if verify_policy_envelope(&cached, &pinned_keys, active.signed.seq, Utc::now())
                        .is_ok()
                    {
                        active = cached;
                    }
                }
            }
        }

        Self {
            inner: Arc::new(RwLock::new(PolicyInner {
                active,
                pinned_keys,
                cache_path,
                last_checked_at: Some(Utc::now()),
            })),
        }
    }

    pub fn with_pinned_keys(
        pinned_keys: HashMap<String, VerifyingKey>,
        initial: SignedPolicyEnvelope,
        cache_path: Option<PathBuf>,
    ) -> Result<Self, RavenError> {
        verify_policy_envelope(&initial, &pinned_keys, 0, Utc::now())?;
        Ok(Self {
            inner: Arc::new(RwLock::new(PolicyInner {
                active: initial,
                pinned_keys,
                cache_path,
                last_checked_at: Some(Utc::now()),
            })),
        })
    }

    /// Evaluates a URL against the active verified content policy.
    /// Never sends URLs to any external service.
    pub fn evaluate_url(&self, url: &Url) -> PolicyDecision {
        let guard = match self.inner.read() {
            Ok(g) => g,
            Err(_) => {
                return PolicyDecision::PolicyUnavailable("estado interno indisponível.".into())
            }
        };

        let Some(host) = url.host_str() else {
            return PolicyDecision::Allowed;
        };

        for rule in &guard.active.signed.rules {
            if rule.rule_type == PolicyRuleType::Domain
                && host_matches_domain(host, &rule.value, rule.include_subdomains)
            {
                return PolicyDecision::ContentBlocked {
                    rule_id: rule.id.clone(),
                    category: rule.category,
                };
            }
        }

        PolicyDecision::Allowed
    }

    /// Enforces the policy, returning `Err(RavenError::ContentBlocked)` on match.
    pub fn enforce_url(&self, url: &Url) -> Result<(), RavenError> {
        match self.evaluate_url(url) {
            PolicyDecision::Allowed => Ok(()),
            PolicyDecision::ContentBlocked { .. } => Err(RavenError::ContentBlocked),
            PolicyDecision::PolicyUnavailable(reason) => Err(RavenError::PolicyUnavailable(reason)),
        }
    }

    /// Attempts to apply a newly fetched signed policy JSON.
    /// If tampered, expired, or rolled back, rejects the update and preserves the last valid policy.
    pub fn apply_signed_update(
        &self,
        raw_json: &[u8],
        now: DateTime<Utc>,
    ) -> Result<PolicyStatus, RavenError> {
        if raw_json.len() > 2 * 1024 * 1024 {
            return Err(RavenError::PolicyUnavailable(
                "arquivo de política excede o limite de 2 MB.".into(),
            ));
        }

        let candidate: SignedPolicyEnvelope = serde_json::from_slice(raw_json)
            .map_err(|_| RavenError::PolicyUnavailable("JSON da política inválido.".into()))?;

        let mut guard = self
            .inner
            .write()
            .map_err(|_| RavenError::PolicyUnavailable("lock da política indisponível.".into()))?;

        verify_policy_envelope(&candidate, &guard.pinned_keys, guard.active.signed.seq, now)?;

        if candidate.signed.seq == guard.active.signed.seq {
            let cur_msg = signing_message(&guard.active.signed)?;
            let new_msg = signing_message(&candidate.signed)?;
            if cur_msg != new_msg {
                return Err(RavenError::PolicyUnavailable(
                    "conflito de conteúdo para o mesmo número de sequência (seq).".into(),
                ));
            }
        }

        // Persist atomically to local cache if configured
        if let Some(cache_path) = &guard.cache_path {
            persist_atomic(cache_path, raw_json)?;
        }

        guard.active = candidate;
        guard.last_checked_at = Some(now);
        Ok(build_status(&guard))
    }

    pub fn needs_refresh(&self, now: DateTime<Utc>) -> bool {
        let Ok(guard) = self.inner.read() else {
            return false;
        };
        match guard.last_checked_at {
            None => true,
            Some(last) => {
                now.signed_duration_since(last) >= Duration::hours(POLICY_REFRESH_HOURS as i64)
            }
        }
    }

    pub fn status(&self) -> PolicyStatus {
        let guard = self.inner.read().expect("policy lock poisoned");
        build_status(&guard)
    }
}

fn build_status(inner: &PolicyInner) -> PolicyStatus {
    PolicyStatus {
        policy_version: inner.active.signed.policy_version.clone(),
        seq: inner.active.signed.seq,
        rules_count: inner.active.signed.rules.len(),
        issued_at: inner.active.signed.issued_at.clone(),
        expires_at: inner.active.signed.expires_at.clone(),
        last_checked_at: inner.last_checked_at.map(|d| d.to_rfc3339()),
        signature_verified: true,
        refresh_interval_hours: POLICY_REFRESH_HOURS,
    }
}

fn persist_atomic(path: &Path, bytes: &[u8]) -> Result<(), RavenError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            RavenError::PolicyUnavailable(format!("falha ao criar pasta de cache da política: {e}"))
        })?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| {
        RavenError::PolicyUnavailable(format!("falha ao gravar cache temporário da política: {e}"))
    })?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        RavenError::PolicyUnavailable(format!("falha ao atualizar cache da política: {e}"))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn make_test_keypair() -> (SigningKey, HashMap<String, VerifyingKey>) {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let mut map = HashMap::new();
        map.insert("test-key-1".to_string(), sk.verifying_key());
        (sk, map)
    }

    fn make_synthetic_payload(seq: u64, expires_at: &str) -> SignedPolicyPayload {
        SignedPolicyPayload {
            schema_version: 1,
            policy_version: format!("0.3.0-test-{seq}"),
            key_id: "test-key-1".into(),
            issued_at: "2026-01-01T00:00:00Z".into(),
            expires_at: expires_at.into(),
            seq,
            rules: vec![PolicyRule {
                id: "syn-1".into(),
                rule_type: PolicyRuleType::Domain,
                value: "blocked.example".into(),
                include_subdomains: true,
                category: PolicyCategory::SyntheticTest,
                source_ref: "synthetic".into(),
            }],
        }
    }

    #[test]
    fn blocks_exact_domain_and_subdomains_but_allows_lookalikes() {
        let engine = ContentPolicyEngine::default();
        assert!(engine
            .enforce_url(&Url::parse("https://portalzacarias.com.br/noticia/1").unwrap())
            .is_err());
        assert!(engine
            .enforce_url(&Url::parse("https://www.portalzacarias.com.br/").unwrap())
            .is_err());
        assert!(engine
            .enforce_url(&Url::parse("https://sub.blocked.raven.invalid/v.mp4").unwrap())
            .is_err());
        // Lookalike suffix without dot separator must NOT be falsely blocked
        assert!(engine
            .enforce_url(&Url::parse("https://notportalzacarias.com.br/").unwrap())
            .is_ok());
        // Conventional platforms allowed by default
        assert!(engine
            .enforce_url(&Url::parse("https://www.youtube.com/watch?v=123").unwrap())
            .is_ok());
        assert!(engine
            .enforce_url(&Url::parse("https://pin.it/xfxYDj93E").unwrap())
            .is_ok());
    }

    #[test]
    fn rejects_tampered_signature_and_preserves_last_known_good() {
        let dir = tempdir().unwrap();
        let cache = dir.path().join("policy.json");
        let (sk, keys) = make_test_keypair();
        let env1 =
            sign_policy_payload(make_synthetic_payload(1, "2028-01-01T00:00:00Z"), &sk).unwrap();
        let engine = ContentPolicyEngine::with_pinned_keys(keys, env1, Some(cache)).unwrap();

        let mut env2 =
            sign_policy_payload(make_synthetic_payload(2, "2028-01-01T00:00:00Z"), &sk).unwrap();
        // Tamper with rules AFTER signing
        env2.signed.rules.clear();
        let raw_tampered = serde_json::to_vec(&env2).unwrap();

        assert!(engine
            .apply_signed_update(&raw_tampered, Utc::now())
            .is_err());
        // Last valid policy (seq=1 with blocked.example) MUST still be enforced!
        assert_eq!(engine.status().seq, 1);
        assert!(matches!(
            engine.enforce_url(&Url::parse("https://blocked.example/item").unwrap()),
            Err(RavenError::ContentBlocked)
        ));
    }

    #[test]
    fn rejects_rollback_and_expired_updates() {
        let (sk, keys) = make_test_keypair();
        let env5 =
            sign_policy_payload(make_synthetic_payload(5, "2028-01-01T00:00:00Z"), &sk).unwrap();
        let engine = ContentPolicyEngine::with_pinned_keys(keys, env5, None).unwrap();

        let rollback =
            sign_policy_payload(make_synthetic_payload(4, "2028-01-01T00:00:00Z"), &sk).unwrap();
        assert!(engine
            .apply_signed_update(&serde_json::to_vec(&rollback).unwrap(), Utc::now())
            .is_err());

        let expired =
            sign_policy_payload(make_synthetic_payload(6, "2026-01-02T00:00:00Z"), &sk).unwrap();
        assert!(engine
            .apply_signed_update(&serde_json::to_vec(&expired).unwrap(), Utc::now())
            .is_err());

        // Valid higher seq succeeds
        let env6 =
            sign_policy_payload(make_synthetic_payload(6, "2028-06-01T00:00:00Z"), &sk).unwrap();
        let status = engine
            .apply_signed_update(&serde_json::to_vec(&env6).unwrap(), Utc::now())
            .unwrap();
        assert_eq!(status.seq, 6);
    }
}
