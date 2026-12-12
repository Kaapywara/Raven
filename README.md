# Raven

Aplicativo desktop local, leve, seguro e sem anúncios para baixar e converter mídias autorizadas.

- **Versão atual:** `1.2.0`
- **Stack:** Tauri 2 + Rust (`raven-core`) + React + TypeScript + Vite + SQLite + `yt-dlp` + `FFmpeg`/`FFprobe`
- **Identidade visual:** Estética monocromática inspirada em nanquim e papel envelhecido, com **Line Boil global em 10 FPS** (aplicado aos contornos, painéis, abas, botões, divisórias e ilustrações — mantendo todos os textos nítidos), mascote expressivo com abertura animada e suporte completo a temas claro/escuro e `prefers-reduced-motion`.

---

## Download (Windows 10/11 x64)

Baixe o instalador ou executável diretamente na página de **[Releases](https://github.com/Kaapywara/Raven/releases)**:

- **`Raven_1.2.0_x64-setup.exe`** — Instalador oficial do Windows (NSIS, cria atalho no Menu Iniciar e Área de Trabalho e garante WebView2 Runtime)
- **`Raven_1.2.0_x64_en-US.msi`** — Instalador MSI alternativo
- **`Raven-v1.2.0-windows-x64-portable.exe`** — Executável nativo sem instalador *(requer WebView2 Runtime já instalado no Windows e grava histórico/configurações em `%LOCALAPPDATA%\Raven`)*
- **`SHA256SUMS.txt`** — Checksums SHA-256 oficiais para verificação de integridade (`Get-FileHash`)

### Motores de mídia (1 clique dentro do Raven ou via `winget`)
A partir da **v1.2.0**, você **não precisa abrir o PowerShell**: ao abrir o Raven num Windows limpo, clique em **Instalar motores faltantes** (na tela inicial, na aba **Sites e formatos** ou em **Configurações → Motores locais**) para baixar e validar com **SHA-256** os motores oficiais (`yt-dlp`, `FFmpeg`/`FFprobe` e `Deno` para YouTube) direto para `%LOCALAPPDATA%\Raven\binaries`.

Se preferir instalar pelo `winget`:

```powershell
winget install yt-dlp.yt-dlp
winget install Gyan.FFmpeg
winget install DenoLand.Deno
# Opcional — fallback para galerias/pins públicos (Pinterest, Instagram, X):
winget install mikf.gallery-dl
```

Links diretos HTTP/HTTPS (`.mp4`, `.webm`, `.mp3`, `.gif`, etc.) funcionam nativamente em Rust mesmo sem `yt-dlp`.

---

## Recursos principais

- **Aba "Sites e formatos":** busca instantânea de plataformas suportadas, status ao vivo dos motores locais, lista de extensões diretas e guia de formatos de conversão.
- **Playlists e downloads em lote:** cole vários links (um por linha) ou analise playlists com seleção individual por checkboxes.
- **Conversão e corte com FFmpeg:** exportação para **MP4, MKV, WebM, MP3, WAV e GIF** (paleta otimizada, até 30s), escolha de qualidade máxima sem ampliação artificial (`Melhor`, `480p`, `720p`, `1080p`, `4K`) e recorte opcional de início/fim em segundos.
- **Fila concorrente e Ninho (SQLite):** até 4 tarefas simultâneas, cancelamento limpo com remoção de `.part`, histórico pesquisável com filtro por formato e botão **Abrir pasta** (sem nunca executar a mídia baixada).
- **Atualizador verificado do `yt-dlp`:** baixa da release oficial, verifica `SHA2-256SUMS`, testa `--version` em staging e mantém backup para rollback em 1 clique.
- **Internacionalização:** Português (`pt-BR`) e Inglês (`en-US`) alternáveis ao vivo em Configurações.

---

## Segurança, Privacidade e Raven Content Policy

- **100% local:** sem anúncios, sem contas, sem telemetria, sem coleta de cookies do navegador e sem monitoramento da área de transferência em segundo plano.
- **Proteção de rede e arquivos:** aceita somente `http://` e `https://`, bloqueia endereços privados/loopback/link-local (anti-SSRF com verificação em cada redirecionamento), sanitiza nomes de arquivo contra *path traversal* e nomes reservados do Windows, e verifica espaço livre em disco antes de iniciar.
- **Raven Content Policy:** blocklist assinada digitalmente com **Ed25519**, verificação 100% local (zero envio de URLs), bloqueando domínios dedicados a gore real explícito, CSAM e conteúdo íntimo não consensual — sem censura moral arbitrária e sem contorno de DRM ou paywalls. Consulte [docs/CONTENT_POLICY.md](docs/CONTENT_POLICY.md).

---

## Compilar a partir do código-fonte

### Pré-requisitos (Windows 10/11 x64)
- Node.js 20+ e npm 10+
- Rust (`x86_64-pc-windows-msvc`, 1.77.2+)
- Microsoft C++ Build Tools (Desktop development with C++)
- WebView2 Runtime (já incluso no Windows 10/11 atualizado)

```powershell
# 1. Instalar dependências do frontend
npm ci

# 2. Prévia web rápida
npm run dev

# 3. Aplicativo desktop nativo em desenvolvimento
npm run tauri dev

# 4. Compilar executável nativo e instaladores Windows x64 (NSIS / MSI)
npm run tauri build
```

---

## Testes e Verificação

```bash
# Frontend
npm run typecheck
npm run lint
npm test
npm run build

# Core Rust (raven-core)
cd src-tauri
cargo fmt --all -- --check
cargo clippy -p raven-core --all-targets -- -D warnings
cargo test -p raven-core
```

---

## Documentação e Licenças

- Arquitetura, decisões técnicas e modelo de ameaças: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- Política de conteúdo e assinatura Ed25519: [docs/CONTENT_POLICY.md](docs/CONTENT_POLICY.md)
- Histórico de versões: [CHANGELOG.md](CHANGELOG.md)
- Licenças de terceiros (`yt-dlp`, `FFmpeg`, `gallery-dl`, crates Rust): [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)
- Licença do projeto: [MIT](LICENSE)
