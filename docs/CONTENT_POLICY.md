# Raven Content Policy — Arquitetura, Segurança e Limitações Técnicas

> **Versão-alvo:** 0.3.0  
> **Revisão conjunta:** Antigravity + GPT 6.3 Astra (via MCP + Forge Library: `security-and-hardening`, `accessibility-engineering`, `frontend-ui-engineering`, `deprecation-and-migration`)

---

## 1. Filosofia e Escopo
- **Liberdade de conteúdo por padrão:** sem censura moral arbitrária; conteúdo adulto legal e consensual, violência fictícia (jogos, filmes, animes), plataformas convencionais (YouTube, TikTok, Instagram, Pinterest, etc.) e material jornalístico/documental/educativo são permitidos por padrão.
- **Restrições específicas contra conteúdo abusivo:** bloqueio de domínios dedicados a gore real explícito (como Portal Zacarias) e indicadores provenientes de fontes autorizadas para CSAM, conteúdo íntimo não consensual e exploração sexual.
- **Sem contorno de DRM ou paywalls** e **sem monitoramento de usuários**.
- **Nunca coletar ou baixar material ilegal** para montar listas ou executar testes (todos os testes automatizados utilizam exclusivamente domínios e fixtures sintéticos).

---

## 2. Esquema da Blocklist Assinada (Ed25519)

```json
{
  "signed": {
    "schema_version": 1,
    "policy_version": "0.3.0",
    "key_id": "raven-policy-2026-01",
    "issued_at": "2026-12-12T00:00:00Z",
    "expires_at": "2027-12-12T00:00:00Z",
    "seq": 1,
    "rules": [
      {
        "id": "gore-001",
        "rule_type": "domain",
        "value": "portalzacarias.com.br",
        "include_subdomains": true,
        "category": "explicit_real_gore",
        "source_ref": "raven-baseline"
      }
    ]
  },
  "signature": {
    "alg": "Ed25519",
    "value": "<base64 de 64 bytes>"
  }
}
```

### Regras de Verificação Criptográfica
1. **Domínio separado + canonicalização:** a assinatura Ed25519 é verificada sobre `UTF8("RavenContentPolicy/v1\n") || UTF8(canonical_json(signed))` (ordenamento determinístico de chaves compatível com RFC 8785 / JCS), com algoritmo fixo (`Ed25519`) e **chave pública pinada no binário** (`key_id` apenas seleciona chaves confiáveis embutidas — nunca aceita chaves vindas do documento remoto).
2. **Anti-rollback e integridade:** o maior `seq` aceito é persistido no cache local/SQLite; atualizações com `seq` menor, assinatura adulterada, JSON inválido ou fora da janela `issued_at..expires_at` são **rejeitadas**, preservando atomicamente a última lista válida (*last-known-good*).
3. **Correspondência segura de domínios:** normalização ASCII/IDNA (UTS #46 via `url::Url`), comparação exata (`host == rule`) ou sufixo precedido de ponto (`host.ends_with(".{rule}")`) — nunca *substring* para evitar falsos positivos.
4. **Aplicação obrigatória:** toda URL é validada antes de `yt-dlp`, `gallery-dl`, `direct_http`, em cada salto de redirecionamento HTTP direto, nas URLs descobertas por fallbacks e em cada item de playlist antes do download. Um erro `ContentBlocked` encerra o fluxo imediatamente: **nenhum fallback pode ignorar o bloqueio**.
5. **Privacidade:** a lista completa é baixada no máximo a cada **24 horas** (quando o app estiver ativo e configurado com endpoint remoto) e avaliada **100% localmente** — nenhuma URL consultada, hash ou histórico do usuário é enviado à API. Tentativas bloqueadas nunca são gravadas no histórico SQLite.

---

## 3. Limitações Técnicas Documentadas (Seção 8)
1. **Plataformas convencionais:** a blocklist bloqueia domínios dedicados e indicadores autorizados específicos, mas **não garante detecção de todo conteúdo ilegal** hospedado dentro de grandes plataformas convencionais; ausência de correspondência na lista não certifica legalidade.
2. **Subprocessos externos (`yt-dlp` / `gallery-dl`):** a política é aplicada sobre a URL inicial, redirecionamentos do adaptador HTTP direto, miniaturas e URLs retornadas por extratores, com `--ignore-config` e `--no-exec`. Entretanto, conexões internas feitas pelo próprio `yt-dlp` durante a extração só podem ser inspecionadas integralmente mediante proxy validante com bloqueio de saída direta no SO (planejado para endurecimento futuro).
3. **DNS filtrado (camada complementar opcional):** DNS filtrado atua em nível de host/domínio (não inspeciona caminhos HTTPS) e pode ser afetado por DoH/VPN do sistema. O Raven respeita o resolvedor configurado e nunca tenta contornar bloqueios de DNS; falhas de DNS são tratadas como erro de rede (`Minhas asas não alcançam esse lugar.`), nunca como acusação de bloqueio de conteúdo.
4. **Privacidade de transporte:** embora zero URLs/histórico sejam enviados à API de política, o servidor que hospeda o JSON remoto observa o IP/horário da requisição de atualização, e o provedor DNS do usuário observa resoluções de domínio normais.
5. **Anti-rollback local:** `seq` e datas protegem contra ataques de rede/MITM/replay na atualização, mas não impedem um administrador local com acesso total ao disco e ao relógio do sistema.
6. **Build Windows x64 a partir do WSL2:** compilar o instalador `.exe`/NSIS nativo com WebView2 e atalho na Área de Trabalho (inclusive pastas redirecionadas pelo OneDrive) deve ser executado no Windows x64 (`scripts/build-windows.ps1`) ou em CI Windows. O ícone multi-resolução `src-tauri/icons/icon.ico` e a configuração NSIS já ficam prontos no repositório.

---

## 4. Reações Exclusivas do Mascote (Somente `ContentBlocked`)
As três reações teatrais do corvo são disparadas **exclusivamente** quando `RavenError::ContentBlocked` ocorre (nunca em erro de rede, URL inválida, formato incompatível, DRM ou política expirada), exibindo sempre abaixo o aviso neutro:

> **Download bloqueado pela política de conteúdo do Raven.**

- **Nojo:** *"Credo isso esta podre!"*
- **Indignação:** *"Você é maluco de me alimentar com isso!? Cretino!"*
- **Recusa:** *"Prefiro morrer de fome"*
