# Changelog

Todas as mudanças relevantes do projeto **Raven** são documentadas neste arquivo.

## [1.2.0] - 2026-12-12
### Adicionado
- **Instalador integrado de motores em 1 clique (sem precisar abrir PowerShell):**
  - Instala e valida automaticamente **`yt-dlp`**, **`FFmpeg` + `FFprobe`** (extraídos em Rust puro do mesmo pacote oficial BtbN Win64 GPL) e **`Deno`** (runtime JS exigido pelo `yt-dlp` atual para suporte completo ao YouTube) direto para `%LOCALAPPDATA%\Raven\binaries`.
  - **Verificação SHA-256 obrigatória** antes da extração/ativação, resolução de release única na API oficial do GitHub (eliminando condição de corrida entre manifesto e binário), proteção contra *Zip Slip*, teste `--version` / `-version` em staging com timeout de 15s, backup `.bak` e bloqueio automático caso haja downloads em andamento na fila.
  - Barra de progresso em tempo real (`raven://engine-install-progress`) no cartão de configuração inicial, na aba **Sites e formatos**, na barra inferior e em **Configurações → Motores locais**.
- **Detecção e integração automática do `Deno`:** quando disponível em `%LOCALAPPDATA%\Raven\binaries`, o Raven passa `--js-runtimes deno:<caminho>` automaticamente ao `yt-dlp`.

### Alterado
- Atualização do `yt-dlp` em `infra/updater.rs` endurecida para resolver uma única release fixa antes de baixar `SHA2-256SUMS` e o executável correspondente.

## [1.1.0] - 2026-12-12
### Adicionado
- **Aba "Sites e formatos" (`SupportedSitesPanel.tsx`):** navegação dedicada no app (`Baixar` / `Sites e formatos`) com busca instantânea, status ao vivo dos motores locais (`HTTP Direto`, `yt-dlp`, `FFmpeg`, `FFprobe`, `gallery-dl`), lista de plataformas principais, categorias dos +1.000 sites suportados via `yt-dlp`, lista das 15 extensões diretas HTTP/HTTPS, matriz completa dos formatos de conversão (`MP4`, `MKV`, `WebM`, `MP3`, `WAV`, `GIF`) e transparência sobre limites/política.
- **Script `scripts/update-windows.ps1`:** atualização incremental rápida do `raven.exe` nativo no Windows a partir do workspace WSL.
- **Supressão de janelas de console no Windows (`CREATE_NO_WINDOW`)** em todos os processos filhos (`yt-dlp`, `ffmpeg`, `ffprobe`, `gallery-dl`) e passagem automática de `--ffmpeg-location`.

### Alterado
- **Line Boil global sem afetar textos:** estendido o contorno artesanal em 10 FPS para absolutamente todos os painéis, bordas, botões, abas, campos de busca, divisórias, linhas de playlist, molduras de miniatura, caminhos de pasta, barras de progresso e gaveta de Configurações, removendo o filtro de Line Boil de todos os textos para legibilidade impecável.

## [1.0.0] - 2026-12-12
### Adicionado
- **Playlists e múltiplos links em lote:** suporte a colar vários links (um por linha) direto na fila e cartão `PlaylistCard` com seleção por checkboxes, bloqueio de itens pela política de conteúdo e envio em lote à fila.
- **Corte de trecho (`Início → Fim`)** com validação e aplicação via FFmpeg (`-ss` / `-t`) para GIF, MP3, WAV e vídeo.
- **Abrir pasta** nos cartões concluídos da Fila e no **Ninho** (revelando no Windows Explorer / Finder / gerenciador de arquivos sem executar a mídia) + filtros por formato no Ninho.
- **Atualizador manual verificado do `yt-dlp` (`infra/updater.rs`)** com verificação **SHA-256** contra `SHA2-256SUMS` oficial, teste `--version` em staging, troca atômica e **rollback** para versão anterior.
- **Checagem de espaço livre em disco (`fs2`)** antes de iniciar downloads e conversões.
- **Internacionalização (`pt-BR` e `en-US`)** selecionável ao vivo em **Configurações**.
- **Documentação e automação de release:** `THIRD_PARTY_LICENSES.md` e `.github/workflows/release-windows.yml` para build Windows x64 + checksums `SHA256SUMS.txt`.

### Alterado
- Removido o padrão de pontinhos cinza do fundo, adotando superfície lisa em papel envelhecido (claro) e nanquim noturno (escuro).
- Adicionada animação breve de celebração no mascote quando um download conclui no Ninho.
- Corrigida acentuação em *"Credo isso está podre!"* e alinhamento do cartão de assinatura Ed25519 em Configurações.

## [0.3.0] - 2026-12-12
### Adicionado
- **Raven Content Policy (`raven-core::domain::policy`):**
  - Blocklist própria em JSON assinada digitalmente com **Ed25519**, chave pública pinada no binário, canonicalização determinística, anti-rollback (`seq`), cache local atômico, política de preservação da última lista válida e atualização a cada 24h sem envio de URLs/histórico.
  - Aplicação obrigatória antes de `yt-dlp`, `gallery-dl`, `direct_http`, em todos os saltos de redirecionamento, em itens de playlist e na fila concorrente — nenhum fallback pode ignorar `ContentBlocked`.
  - Documentação de arquitetura e limitações técnicas em `docs/CONTENT_POLICY.md`.
- **3 reações exclusivas do mascote para bloqueios de política** (`ContentBlockedCard.tsx` + 3 novas poses em nanquim `disgust`, `angry`, `refuse`):
  - Nojo (*"Credo isso esta podre!"*), Indignação (*"Você é maluco de me alimentar com isso!? Cretino!"*) e Recusa (*"Prefiro morrer de fome"*), sempre com o subtítulo neutro *"Download bloqueado pela política de conteúdo do Raven."* e jamais disparadas em erros técnicos.
- **Sistema global de Line Boil em 10 FPS (4 quadros):** aplicado aos contornos de painéis, botões, campos, ícones, divisórias, logotipo e corvo sem alterar áreas clicáveis, com 4 níveis de intensidade (**Desligado / Sutil / Padrão / Forte**), pausa automática em aba oculta e respeito a `prefers-reduced-motion`.
- **SQLite com migrações versionadas (`raven-core::infra::storage`):** histórico persistente, pesquisável e desativável separadamente da limpeza, nunca gravando tokens ou tentativas bloqueadas.
- **Suporte a playlists (`analyze_playlist`)** com seleção prévia e verificação de política por item.
- **Ícone Windows multi-resolução (`src-tauri/icons/icon.ico`)**, configuração NSIS em português brasileiro e script `scripts/build-windows.ps1` para gerar o instalador e atalho na Área de Trabalho.

## [0.2.0] - 2026-12-12
### Adicionado
- Conversão local com **FFmpeg** e inspeção/validação real com **FFprobe** em `raven-core::infra::ffmpeg`:
  - Formatos de exportação **MP4, MKV, WebM, MP3, WAV e GIF** (com `palettegen`/`paletteuse` e limite de 30s no GIF).
  - Seleção de qualidade (**Melhor, 480p, 720p, 1080p, 4K**) estritamente limitada ao que a origem oferece (sem *upscaling* artificial).
  - Avisos prévios de transcodificação, compressão com perdas, remoção de áudio e bloqueio de MP3/WAV quando a origem não possui áudio.
- **Fila concorrente (`QueueManager`)** com concorrência configurável (`1`–`4`, padrão `2`), cartões de progresso/velocidade/ETA, cancelamento idempotente encerrando subprocessos e limpando temporários, retentativa e remoção.
- **Cadeia de fallback e segurança de rede:**
  - Hardening do adaptador HTTP direto (`reqwest`) com redirecionamentos manuais validados antes de cada salto, *DNS pinning* (`resolve_to_addrs`) e `.no_proxy()`.
  - Detecção e adaptador opcional de fallback **`gallery-dl`** (isolado com `--ignore-config --no-input --range 1`, sem cookies e sem contornar DRM/auth) para casos públicos de Pinterest/galerias.
- **Reformulação visual monocromática (Astra + Antigravity):** paleta nanquim/papel envelhecido, bordas `1px`, pontilhado suave, *line boil* em 3 camadas, painel `<dialog>` de **Configurações**, gestos ociosos orgânicos do corvo (piscadas, inclinações, bicadas) e alvos de toque `>= 44px` preparados para Android.

## [0.1.0] - 2026-12-12
### Adicionado
- Estrutura inicial do projeto desktop **Raven** com Tauri 2, Rust, React, TypeScript e Vite.
- Documentação de arquitetura, modelo de ameaças STRIDE e decisões técnicas em `docs/ARCHITECTURE.md`.
- Identidade visual em nanquim com efeito *boiling lines* (com controle de pausa e respeito a `prefers-reduced-motion`), tema claro/escuro e animação de abertura do corvo voando, pousando sobre o nome **Raven** e bicando o título.
- Backend Rust modular (`domain`, `infra`, `commands`) com:
  - Validação estrita de URLs HTTP(S) e bloqueio de endereços locais/privados/SSRF.
  - Sanitização de nomes de arquivo contra *path traversal* e nomes reservados do Windows.
  - Detecção de motores externos (`yt-dlp`, `ffmpeg`, `ffprobe`).
  - Análise de metadados via `yt-dlp --dump-single-json` e fallback `HEAD` para mídia HTTP direta.
  - Download individual MP4 (via `yt-dlp`) e download streaming HTTP direto com arquivo temporário `.part`, progresso em tempo real e cancelamento com encerramento de processo filho.
- Interface inicial em português brasileiro com campo de URL, botão **Colar** explícito, análise com prévia, seleção de pasta de destino, progresso/cancelamento e status dos motores.
- Fixtures reproduzíveis em `fixtures/sample-manifest.json` e suíte de testes unitários no frontend (Vitest) e backend (`cargo test`).
