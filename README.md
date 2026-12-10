# FurrRec

Overlay moderno, leve e otimizado para Windows (estilo NVIDIA Overlay / Xbox Game Bar), feito em **Rust + Tauri v2 + WebView2 + React/TypeScript**.

## Recursos principais

- **Gravação MP4 de alta qualidade e baixo impacto**: captura direta via Windows Desktop Duplication (`ddagrab` com fallback `gdigrab`) e codificação acelerada por hardware.
- **Seleção de Codecs (.MP4) com explicação**:
  - **H.264 GPU (`NVENC` / `AMF` / `QSV`)** — equilibrado e compatibilidade máxima
  - **H.265 / HEVC GPU** — alta eficiência com arquivos ~35% menores
  - **AV1 GPU** — melhor qualidade por MB em GPUs modernas
  - **x264 / x265 (CPU)** — opções via processador
- **Seleção de monitor**: detecta apenas os monitores reais conectados (resolução e Hz) para gravação e print.
- **Áudio completo**: captura simultânea do microfone selecionado + áudio do sistema/jogo (WASAPI loopback) com volumes independentes.
- **Webcam flutuante sobre o game**: janela *always-on-top* já gravada diretamente sobre o jogo, com formatos (`Arredondada`, `Circular`, `Retangular`), tamanhos, espelhamento, cor de borda personalizável e **Modo Jogo (ignorar cliques)**.
- **Filtros visuais**: presets em tempo real na câmera e opção de aplicar na gravação/print.
- **Monitor de desempenho (HUD)**: CPU (%), GPU (%, temperatura, VRAM, clock, consumo W, ventoinha), RAM e Rede — com filtro individual por métrica sincronizado com os cards do painel e o HUD flutuante.
- **Aviso flutuante no canto superior direito**: notificação animada ao iniciar e encerrar a gravação.
- **Verificador de atualizações**: botão integrado consultando as releases oficiais no GitHub.

## Atalhos globais

| Atalho | Ação |
| --- | --- |
| `Alt + G` | Abrir / ocultar overlay principal |
| `Alt + F9` | Iniciar / parar gravação (`.mp4`) |
| `Alt + F10` | Tirar print (`.png`) |
| `Alt + F11` | Alternar janela da webcam |
| `Alt + F8` | Alternar HUD de desempenho |

## Requisitos

- Windows 10/11 (WebView2 Runtime)
- [FFmpeg](https://ffmpeg.org/) disponível no `PATH` do sistema (ex.: `winget install Gyan.FFmpeg`)

## Download

Baixe a **versão portátil (`.zip`)** ou o **instalador Windows (`Setup.exe`)** na aba [Releases](https://github.com/Gartuja/FurrRec/releases).

## Desenvolvimento / Compilação

```bash
npm install
npm run build
cargo build --release --features custom-protocol --manifest-path src-tauri/Cargo.toml
```
