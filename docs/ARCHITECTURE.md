# Raven — Arquitetura e Decisões Técnicas

> **Versão atual:** 0.3.0  
> **Prioridade de plataforma:** Windows 10/11 x64 (arquitetura portátil para Linux, macOS e futura adaptação Android)  
> **Identidade visual:** Monocromia em nanquim e papel envelhecido com *line boil* em 3 camadas, abertura animada do corvo e reações exclusivas de política de conteúdo ([docs/CONTENT_POLICY.md](CONTENT_POLICY.md)).

---

## 1. Inspeção de Ambiente e Forge Library

### 1.1 Ambiente observado e validado (WSL2 Linux x86_64)
- **Disponível e verificado:** `node` v24.15.0, `npm` 11.12.1, `python3`, `git`, `rustc` 1.100.1 / `cargo` (`rustfmt`, `clippy`), `yt-dlp` 2026.12.06, `ffmpeg` e `ffprobe` em espaço de usuário (`~/.cargo/bin` e `~/.local/bin`).
- **Pendência apenas para build nativo Linux da janela WebKitGTK:** cabeçalhos de sistema `libwebkit2gtk-4.1-dev` / `pkg-config` requerem `sudo apt-get` no WSL2; no alvo prioritário **Windows 10/11 x64** o WebView2 já é nativo.
- **Solução arquitetural adotada:** Todo o núcleo Rust (`domain` + `infra`) vive na crate pura `src-tauri/crates/raven-core` sem dependência de GTK/WebKit, permitindo executar `cargo fmt --check`, `cargo clippy -- -D warnings` e `cargo test` (unitários + integração ao vivo com `yt-dlp` e `ffprobe`) de forma 100% independente.

### 1.2 Skills selecionadas da Forge Library
Foram inspecionadas as 2.670 entradas de `SKILLS_INDEX.json` na biblioteca local FORGE. Não há skills específicas de Tauri ou `yt-dlp` no catálogo; foram selecionadas e aplicadas as seguintes referências compatíveis:
- `addyosmani/agent-skills/security-and-hardening`: modelagem de ameaças (STRIDE), validação estrita na fronteira de entrada, prevenção de XSS/injeção e princípio do menor privilégio.
- `addyosmani/agent-skills/accessibility-engineering` e `affaan-m/ECC/frontend-a11y`: WCAG 2.2 AA, HTML semântico, foco visível e navegação por teclado.
- `affaan-m/ECC/motion-foundations`: tokens de movimento, animações no compositor (`transform`/`opacity`) e respeito obrigatório a `prefers-reduced-motion`.
- `affaan-m/ECC/react-testing`: testes de interface com Vitest e React Testing Library.
- **Modern Web Guidance** (skill instalada): padrões atualizados para `color-scheme` / `light-dark()` e controle de animações com `prefers-reduced-motion`.

---

## 2. Estrutura de Diretórios

```text
Raven/
├── docs/
│   └── ARCHITECTURE.md          # Este documento (ADRs, modelo de ameaças, contrato IPC)
├── fixtures/
│   └── sample-manifest.json     # Fixtures reproduzíveis de mídia HTTP e casos de teste
├── src/                         # Interface React + TypeScript + Vite
│   ├── styles/                  # Tokens claro/escuro, boiling lines e layout responsivo
│   ├── components/              # RavenIntro, RavenMascot, UrlBar, MediaPreviewCard, etc.
│   ├── services/                # Ponte tipada Tauri (invoke/listen) + modo preview seguro
│   ├── i18n/                    # Strings em pt-BR preparadas para internacionalização
│   ├── types/                   # Tipos TypeScript espelhando structs Rust
│   └── test/                    # Testes Vitest + Testing Library
└── src-tauri/                   # Backend Rust + Tauri 2
    ├── capabilities/            # Permissões mínimas (core:default, dialog:allow-open)
    └── src/
        ├── domain/              # Modelos, validação de URL/SSRF, sanitização de arquivo, plataformas
        ├── infra/               # Detecção de motores, adaptador yt-dlp, adaptador HTTP direto, processos
        └── commands/            # Comandos Tauri tipados
```

---

## 3. Fluxo de Dados e Camadas

```text
React UI (WebView com CSP restrita)
  -> comandos Tauri tipados (invoke)
    -> domain::validation (HTTP/HTTPS, bloqueio SSRF/loopback/privado, sanitização de nome)
    -> domain::platform (detecção Pinterest, YouTube, Instagram, TikTok, Reddit, X, HTTP direto)
    -> infra::engines (descoberta segura de yt-dlp, ffmpeg, ffprobe sem shell)
    -> infra::ytdlp (metadados --dump-single-json e progresso estruturado --progress-template)
    -> infra::direct_http (download streaming com verificação de redirecionamento e arquivo .part)
    -> infra::process (registro de tarefas ativas e encerramento limpo ao cancelar)
  <- eventos Tauri tipados ("raven://download-progress")
```

### Separação de responsabilidades
1. **Domínio (`src-tauri/src/domain`)**: código puro e testável sem I/O de rede ou subprocessos. Contém validação de URL, bloqueio de endereços IP privados/loopback/link-local, detecção de plataforma, sanitização contra *path traversal* e nomes reservados do Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`), além da geração de nome único para evitar sobrescrita silenciosa.
2. **Infraestrutura (`src-tauri/src/infra`)**: executa `std::process::Command` / `tokio::process::Command` com argumentos estruturados (nunca via `sh -c` ou `cmd /C`). Grava sempre em arquivo temporário `.<nome>.raven.part` no diretório de destino e promove atomicamente após conclusão; em cancelamento ou erro, encerra o processo filho e remove o temporário.
3. **Apresentação (`src/`)**: interface em React + TypeScript com tema claro (papel/nanquim) e tema escuro (obsidiana/giz), navegação por teclado e animações de *boiling lines* com botão de pausa e respeito integral a `prefers-reduced-motion`.

---

## 4. Contrato IPC (Tauri 2)

| Comando | Entrada | Saída |
|---|---|---|
| `detect_engines` | — | `EngineStatus` (disponibilidade, caminho e versão de `yt-dlp`, `ffmpeg`, `ffprobe`) |
| `default_download_dir` | — | `string` (diretório padrão de downloads do usuário) |
| `analyze_url` | `{ url: string }` | `MediaMetadata` (plataforma, título, miniatura, duração, formatos, tamanho, avisos) |
| `start_download` | `DownloadRequest` (`taskId`, `url`, `destinationDir`, `preferredFilename`, `mode`) | `DownloadResult` (caminho final, bytes, sha256 opcional/estado) |
| `cancel_download` | `{ taskId: string }` | `bool` (indica se uma tarefa ativa foi encerrada) |

**Evento de progresso:** `raven://download-progress` com payload `DownloadProgressEvent` (`taskId`, `state`, `percent`, `downloadedBytes`, `totalBytes`, `speedBytesPerSec`, `etaSeconds`, `message`).

---

## 5. Modelo de Ameaças e Segurança (STRIDE)

1. **SSRF / Esquemas locais (Bloqueio de Rede):**
   - Aceitar exclusivamente `http://` e `https://`. Rejeitar `file://`, `javascript:`, `data:`, `ftp://`, `smb://` e credenciais embutidas na URL (`user:pass@host`).
   - Resolver DNS antes da conexão e rejeitar IPs de loopback (`127.0.0.0/8`, `::1`), privados RFC 1918 (`10/8`, `172.16/12`, `192.168/16`), CGNAT (`100.64/10`), link-local/metadata (`169.254/16`, `fe80::/10`), multicast e não especificados (`0.0.0.0`, `::`).
   - No adaptador HTTP direto, validar cada salto de redirecionamento com política customizada do `reqwest::redirect::Policy`.
   - **Limite documentado do extrator externo:** o `yt-dlp` realiza suas próprias conexões HTTP após a URL inicial ser validada pelo Raven; passamos `--no-playlist`, `--no-exec`, `--restrict-filenames` (quando aplicável), e nunca habilitamos `--cookies-from-browser`.
2. **Injeção de comandos e argumentos:**
   - Todos os processos usam lista explícita de argumentos (`Command::arg`) com `--` separando flags da URL para impedir *argument injection* (ex.: URLs começando com `-`).
   - `stderr` é capturado apenas como diagnóstico higienizado, nunca executado.
3. **Path traversal e sobrescrita:**
   - Títulos externos são sanitizados removendo separadores de caminho, caracteres de controle, `..` e nomes reservados do Windows.
   - O arquivo final é sempre gravado dentro do diretório escolhido pelo usuário; se já existir, recebe sufixo incremental ` (1)`, ` (2)`.
4. **WebView e CSP:**
   - CSP estrita em `tauri.conf.json` (`default-src 'self'`; `img-src 'self' https: data: blob:`; sem `unsafe-eval`; nenhuma página remota carregada na WebView).
   - Capabilities mínimas: apenas `core:default` e `dialog:allow-open`.
   - Área de transferência não é monitorada em segundo plano; leitura ocorre somente mediante clique explícito no botão **Colar**.
5. **Privacidade e conformidade:**
   - Sem telemetria, anúncios ou contas.
   - Não contorna DRM, paywalls ou conteúdo privado; erros de autenticação/DRM são informados claramente ao usuário.
   - Tokens sensíveis em query strings (`token`, `sig`, `auth`, `key`, `cookie`, `expires`) são redigidos antes de qualquer log diagnóstico.

---

## 6. Direção Visual: Raven, Nanquim e Boiling Lines

- **Paleta:** Dois temas de alto contraste usando `color-scheme: light dark` e `light-dark()` com fallback `@media (prefers-color-scheme: dark)`:
  - *Papel Nanquim (Claro):* fundo papel creme `#f5f1e8`, tinta nanquim `#111111`, acento carmesim-tinta `#9e2a2b`.
  - *Obsidiana (Escuro):* fundo carvão `#111113`, giz/papel `#f2ede2`, acento âmbar-brasa `#d97742`.
- **Boiling Lines:** Filtro SVG (`feTurbulence` + `feDisplacementMap`) com 3 sementes distintas alternadas em passos discretos (~6 fps via CSS/stepped keyframe ou toggle leve), conferindo o tremor orgânico de desenho feito à mão em nanquim sem exceder limites de cintilação (WCAG 2.3.1).
- **Animação de abertura (`RavenIntro`):** Ao iniciar o app, o corvo ilustrado em estilo hachurado entra voando em arco da direita superior, pousa no topo da palavra **Raven**, dá duas bicadas expressivas (fazendo um pequeno respingo de tinta e leve balanço nas letras) e se acomoda como emblema no cabeçalho.
- **Acessibilidade de movimento:**
  - Respeita `@media (prefers-reduced-motion: reduce)`: pula o voo e renderiza o corvo já pousado com traço estático.
  - Inclui controle visível **Pausar traço vivo / Ativar traço vivo** no cabeçalho (WCAG 2.2.2) e opção para **Rever entrada** do corvo.

---

## 7. Roadmap Resumido
- **0.1.0 (atual):** Estrutura Tauri 2/Rust/React, detecção de motores, validação segura de URL, análise de metadados, download individual MP4/HTTP direto, progresso, cancelamento, escolha de pasta e identidade visual Raven.
- **0.2.0:** FFmpeg/FFprobe completos, seleção de qualidade (480p/720p/1080p/4K), exportação MKV/WebM/MP3/WAV/GIF, fila concorrente (padrão 2) e retentativas.
- **0.3.0:** SQLite com migrações, histórico desativável, playlists com seleção, configurações persistentes e atualização manual verificada dos motores.
- **1.0.0:** Auditoria final, instalador Windows x64, licenças, checksums e medições reais de desempenho.
