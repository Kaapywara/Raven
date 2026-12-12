# Licenças de Terceiros — Raven

Este documento registra as licenças das principais bibliotecas e binários externos utilizados ou integrados pelo **Raven**.

---

## 1. Framework e Bibliotecas Empacotadas

| Componente | Ecossistema | Licença | Observação |
|---|---|---|---|
| Tauri (`tauri`, `tauri-build`, `tauri-plugin-dialog`) | Rust / npm | MIT ou Apache-2.0 | Runtime desktop WebView2/WRY |
| React / ReactDOM | npm | MIT | Interface de usuário |
| Vite / Vitest / TypeScript | npm (dev/build) | MIT / Apache-2.0 | Empacotamento e testes |
| `tokio`, `reqwest`, `serde`, `serde_json`, `url`, `thiserror`, `uuid`, `dirs`, `fs2` | Rust (`raven-core`) | MIT ou Apache-2.0 | Rede assíncrona, serialização e disco |
| `ed25519-dalek`, `sha2`, `base64`, `chrono`, `zip` | Rust (`raven-core`) | BSD-3-Clause / MIT / Apache-2.0 | Verificação Ed25519/SHA-256 e extração ZIP |
| `rusqlite` (com SQLite `bundled`) | Rust (`raven-core`) | MIT (wrapper) / Domínio Público (SQLite) | Persistência local |

---

## 2. Binários Externos (Executados como Processos Separados)

> **Importante para redistribuição:** manter executáveis separados facilita a arquitetura modular, mas qualquer pacote que distribua binários pré-compilados deve cumprir integralmente os avisos e obrigações de código-fonte correspondente da licença de cada artefato distribuído.

| Motor | Papel no Raven | Licença do Projeto / Artefato | Política de Distribuição |
|---|---|---|---|
| **`yt-dlp`** | Extração de metadados e mídia de plataformas suportadas | Código-fonte: **Unlicense**; executáveis standalone com PyInstaller incluem componentes **GPL-3.0+** | Baixado/atualizado manualmente de releases oficiais do GitHub com verificação **SHA-256** (`SHA2-256SUMS`). |
| **`FFmpeg` / `FFprobe`** | Inspeção de streams, remux, corte e conversão (MP4/MKV/WebM/MP3/WAV/GIF) | Base **LGPL-2.1-or-later**; builds com `libx264`/GPL são **GPL-2.0/3.0-or-later** | Baixado sob demanda da release oficial **BtbN/FFmpeg-Builds** (build estático `win64-gpl`, nunca `nonfree`) com verificação **SHA-256** (`checksums.sha256`). |
| **`Deno`** | Runtime JavaScript usado pelo `yt-dlp` para extração completa do YouTube | **MIT** | Baixado sob demanda da release oficial **denoland/deno** com verificação **SHA-256** (`.sha256sum`). |
| **`gallery-dl`** *(opcional)* | Fallback opcional para posts públicos de Pinterest/galerias | **GPL-2.0** | **Não incluído no instalador padrão**; detectado apenas se instalado separadamente pelo usuário. |
