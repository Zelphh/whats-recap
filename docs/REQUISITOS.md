# Requisitos

O que é preciso para **desenvolver** o WhatsRecap e para **usar** o app instalado, e onde ficam os
arquivos dele. O alvo principal é o Windows 11; o CI roda no Linux (Ubuntu 24.04).

## Para desenvolver

| | Versão | Observação |
|---|---|---|
| Rust | estável (edition 2024) | via [rustup](https://rustup.rs); no Windows, toolchain `x86_64-pc-windows-msvc` |
| Node | 22+ | |
| pnpm | 11 (`packageManager` no `package.json`) | `corepack enable` instala a versão certa |
| Dependências do Tauri | v2 | [lista oficial](https://v2.tauri.app/start/prerequisites/) por sistema |

### Windows

- **Microsoft C++ Build Tools** (ou Visual Studio) com a carga de trabalho "Desenvolvimento para
  desktop com C++": o Rust no Windows usa o linker da Microsoft.
- **WebView2**: já vem no Windows 11. No Windows 10, instale o
  [Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
- **PowerShell 5.1+** para `scripts/setup-llama.ps1` (o do Windows serve).

### Linux

- WebKitGTK 4.1 e as bibliotecas da lista do Tauri. No Ubuntu/Debian, as mesmas do CI:
  `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`.
- O `llama-server` não vem no build do Linux (o script de preparo é só do Windows). Em
  desenvolvimento, o app usa o do `../whatsrecap-evals`, ou o apontado por `WHATSRECAP_LLAMA_SERVER`.

### Modelo de linguagem em desenvolvimento

Sem preparar nada, um build de debug procura o `llama-server` e os modelos no projeto irmão
`../whatsrecap-evals` (`vendor/llama.cpp/current/` e `models/`); veja o README de lá para baixá-los.
Para usar outros caminhos:

| Variável | O que aponta |
|---|---|
| `WHATSRECAP_LLAMA_SERVER` | o executável `llama-server` |
| `WHATSRECAP_MODELS_DIR` | a pasta onde o app procura e baixa os modelos |
| `WHATSRECAP_MODEL`, `WHATSRECAP_EMBEDDER` | o `.gguf` de chat e o do e5, nos examples do `core-llm` |

Para o instalador, `scripts/setup-llama.ps1` prepara `src-tauri/llama/` (llama.cpp `b11938`,
Vulkan, ~84 MB, com o runtime do Visual C++) antes do `pnpm tauri build`. A pasta fica fora do git.

## Para usar o app

### Sem o modelo de linguagem

Importação, estatísticas, dashboard, visualizador e as perguntas de contagem pelas regras fixas
funcionam em qualquer máquina que rode o app: não precisam de GPU nem de download.

### Com o modelo de linguagem

O modelo é baixado pelo próprio app (Configurações › Modelo de linguagem) e roda localmente num
`llama-server` (llama.cpp com Vulkan) que o app sobe e encerra.

| | Mínimo | Recomendado (medido) |
|---|---|---|
| GPU | com Vulkan e ~3,5 GB de VRAM livre (Qwen3.5 4B) | ~6 GB de VRAM livre (Qwen3.5 9B); medido numa RX 7600 8 GB |
| Sem GPU que sirva | o 4B roda na CPU, 1,6–3,8 s por pergunta | |
| Disco | ~2,7 GiB (4B + e5) | ~4,9 GiB (9B + e5); mais os bancos das conversas |
| Driver | de vídeo atualizado (o Vulkan vem no driver da AMD, NVIDIA ou Intel) | |

O app escolhe sozinho: o maior modelo baixado que cabe na VRAM livre (descontando o que outros
programas usam), o próximo se a carga falhar e, por último, o menor na CPU. O embedder das
perguntas sobre o conteúdo (multilingual-e5-small, 126 MiB) sempre roda na CPU.

| Modelo | Download | VRAM livre |
|---|---|---|
| Qwen3.5 9B `IQ4_XS` (padrão) | 4,8 GiB | 6.000 MiB |
| Qwen3.5 4B `Q4_K_M` | 2,6 GiB | 3.500 MiB |
| multilingual-e5-small `Q8_0` | 126 MiB | CPU |

O uso de RAM ainda não foi medido; a máquina de testes tem 32 GB. O runtime do Visual C++ vai junto com o `llama-server` no instalador; ainda falta confirmar numa
máquina que não tenha o Visual C++ Redistributable instalado (ver `docs/TODO.md`).

## Onde ficam os arquivos

A pasta de dados do app (`<app_data>`) usa o identificador `dev.whatsrecap.app`:

| Sistema | `<app_data>` |
|---|---|
| Windows | `%APPDATA%\dev.whatsrecap.app` (ex.: `C:\Users\<você>\AppData\Roaming\dev.whatsrecap.app`) |
| Linux | `~/.local/share/dev.whatsrecap.app` |

| Caminho | Conteúdo |
|---|---|
| `<app_data>/conversations/<id>.db` | um SQLite por conversa importada (mensagens, estatísticas, índice de busca) |
| `<app_data>/conversations/<id>.db.partial` | importação em andamento; some se for interrompida |
| `<app_data>/models/` | modelos baixados (`.gguf`; `.partial` durante o download) |
| `<app_data>/llama-server.log`, `llama-embed.log` | logs do servidor de chat e do embedder |

Apagar uma conversa no app apaga o `.db` dela. Nada disso sai da máquina.
