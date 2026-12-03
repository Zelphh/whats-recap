# WhatsRecap

Analisador de conversas do WhatsApp entre duas pessoas. App desktop em **Tauri v2** (Rust + React),
**100% local**: nenhuma conversa sai da máquina, nem para o modelo de linguagem, que roda num
`llama-server` local.

> Princípio central: **código conta, LLM classifica.** Toda contagem e agregação é determinística
> (Rust + SQLite). O LLM só classifica trechos, interpreta perguntas ou responde sobre o conteúdo a
> partir de trechos citados; os números saem sempre do código.

O que o app faz: importa o export (`.txt` ou `.zip` com mídia), calcula as estatísticas
(volume, horários, tempo de resposta, palavras e emojis de cada um, figurinhas, áudios…), mostra um
dashboard e um visualizador da conversa inteira com busca, e tem um chat que responde perguntas de
contagem ("quem manda mais mensagem de madrugada?") e sobre o conteúdo ("qual o nome do restaurante
que o Rafa indicou?"), sempre mostrando as mensagens em que a resposta se baseia.

## Estado atual

| Fase | Entrega | Status |
|---|---|---|
| 0 — Setup | Workspace Rust, app Tauri + React, CI | ✅ |
| 1 — Parser e storage | Android/iOS, detecção dia/mês, SQLite + FTS5, sessões, testes | ✅ |
| 2 — Estatísticas sem mídia | Features 1–16 | ✅ |
| 3 — Dashboard | Gráficos, cards, visualizador virtualizado, gráfico em texto | ✅ |
| 4 — Modo com mídia | Figurinhas (SHA-256 + dHash) e áudios (duração Ogg) | ✅ |
| 5 — Infra de LLM | `llama-server` no instalador, download dos modelos, GPU/CPU pela VRAM livre | ✅ |
| 8 — Chat de contagens | Regras fixas e, quando elas não entendem, o LLM escolhe a ferramenta | ✅ |
| 9 — Chat sobre o conteúdo | Embeddings na CPU, busca por similaridade, citações conferidas, continuações | ✅ |
| 6 — Desculpas | Pré-filtro + classificação pelo LLM | ⏳ |
| 7 — Brigas | Pré-filtro, expansão de contexto, união de intervalos | ⏳ |

Pendências e próximos passos: [`docs/TODO.md`](docs/TODO.md).

## Rodando

Pré-requisitos (Rust, Node, pnpm, dependências do Tauri, modelo de linguagem) e onde o app guarda os
arquivos: [`docs/REQUISITOS.md`](docs/REQUISITOS.md).

```sh
pnpm install
pnpm tauri dev                    # app em desenvolvimento
pnpm tauri build                  # instalador (antes, no Windows: scripts/setup-llama.ps1)

cargo test --workspace            # testes do backend
cargo clippy --workspace --all-targets -- -D warnings
pnpm build                        # typecheck + build do frontend
```

## Estrutura do projeto

```text
whats-recap/
├── crates/                  backend em Rust, um crate por etapa do pipeline
│   ├── core-parser/         export .txt/.zip → mensagens normalizadas
│   ├── core-storage/        SQLite por conversa: schema, migrações, importação, consultas
│   ├── core-stats/          estatísticas (features 1–18) e normalização de texto
│   ├── core-media/          figurinhas e áudios lidos do .zip
│   ├── core-chat/           chat: roteador, regras fixas, ferramentas, respostas, RAG
│   ├── core-llm/            llama-server, cliente HTTP, catálogo e download de modelos, VRAM
│   └── synth/               conversas sintéticas e anonimizador de exports reais
├── src-tauri/               app Tauri: commands, jobs em background, estado do modelo
├── src/                     frontend React + Vite + TypeScript
│   ├── views/               Home, Dashboard, Viewer, Chat, Settings
│   ├── components/          gráficos SVG, painel do modelo, figurinhas, peças de UI
│   ├── api.ts · types.ts    chamadas ao backend e tipos espelhados do Rust
│   └── format.ts            números e datas no formato pt-BR
├── scripts/setup-llama.ps1  prepara o llama-server que vai no instalador
├── docs/                    TODO, requisitos e brief de design
└── .github/workflows/ci.yml fmt, clippy -D warnings, testes e build do frontend
```

### Pipeline do backend

Cada crate depende só dos anteriores:

```text
 .txt / .zip
     │
     ▼
 core-parser ──► core-storage ──► core-stats ──► dashboard
                 (SQLite)    └──► core-media      (estatísticas em cache)
                     │
                     └──► core-chat ──► chat
                            │  ▲
                            ▼  │
                          core-llm  (llama-server local: chat na GPU/CPU, embeddings na CPU)
```

| Crate | Responsabilidade | Arquivos principais |
|---|---|---|
| `core-parser` | Parse em streaming e em duas passadas: `detect_format` descobre plataforma, ordem dia/mês e autores (recusa mais de 2); `MessageReader` lê linha a linha | `format.rs`, `classify.rs` (marcadores de mídia, apagada e sistema por idioma), `source.rs` (.txt ou .zip) |
| `core-storage` | Um SQLite por conversa; importação em `.db.partial` renomeado no fim, inserção em lotes, índices e FTS5 depois da carga; migrações por `PRAGMA user_version` | `schema.rs` (tabelas e `MIGRATIONS`), `import.rs`, `lib.rs` (consultas) |
| `core-stats` | Features 1–18 em paralelo (rayon), com resultado em cache no banco | `response.rs` (tempo de resposta), `exclusive.rs` ("você usa muito mais"), `emoji.rs`, `media.rs`, `text.rs` |
| `core-media` | Figurinhas: SHA-256 + dHash unidos por union-find, miniaturas no banco; áudios: duração lida do Ogg sem decodificar | `lib.rs`, `ogg.rs` |
| `core-chat` | Chat de contagens: `router` → `intent` (regras fixas) → `tools` (SQL) → `answer` (template). Chat sobre o conteúdo: `rag` (trechos, vetores, busca, resposta citada) | `router.rs`, `intent.rs`, `tools.rs`, `answer.rs`, `rag.rs`, `llm.rs` (prompts e schemas) |
| `core-llm` | Sobe o `llama-server` como processo filho, chama `/v1/chat/completions` com saída restrita por JSON schema e `/v1/embeddings`; catálogo de modelos com flags, escolha GPU/CPU pela VRAM livre e download com retomada e SHA-256. Não conhece o chat | `server.rs`, `client.rs`, `models.rs`, `devices.rs`, `vram_windows.rs`, `download.rs` |
| `synth` | Gera conversas sintéticas (com mídia real WebP/Ogg) e anonimiza exports reais para virar fixture | `main.rs`, `bin/anonymize.rs` |

### O banco de cada conversa

Cada conversa importada vira `<app_data>/conversations/<id>.db`:

| Tabela | Conteúdo |
|---|---|
| `messages` + `messages_fts` | mensagens normalizadas, ids sequenciais a partir de 1; busca full-text |
| `sessions` | blocos de conversa separados por pausas longas (tempo de resposta) |
| `media`, `media_thumbs` | hashes e duração das mídias; miniaturas PNG das figurinhas |
| `stats_cache` | estatísticas calculadas, invalidadas por `STATS_VERSION` e pelas configurações |
| `chunks` | trechos da conversa com o vetor do embedder (chat sobre o conteúdo) |
| `llm_jobs`, `llm_events` | análises pelo LLM em background (desculpas e brigas, ainda por fazer) |
| `meta` | versão, configurações, "quem é você nesta conversa", estado do índice de busca |

### App e frontend

- **`src-tauri/src/lib.rs`** tem todos os `#[tauri::command]`. O trabalho pesado roda fora da thread
  da interface; importação e indexação da conversa são jobs com eventos de progresso e cancelamento.
  **`llm.rs`** guarda o estado do modelo: caminhos, servidor no ar, aquecimento dos prompts, download
  e o servidor do embedder.
- **`src/`** não tem roteador: `App.tsx` alterna as views por estado. Toda chamada ao backend passa
  por `api.ts`, com os tipos de `types.ts` (structs Rust em `camelCase`). O frontend nunca recebe a
  conversa inteira: mensagens em páginas sob demanda (react-virtuoso), busca pelo FTS5 e
  estatísticas pré-calculadas. Os gráficos são SVG próprios (`components/charts.tsx`).

### Como o chat responde

1. **Roteador** (`router.rs`): palavras-chave decidem se é contagem, conteúdo ou pergunta sobre a
   conversa inteira (fora do escopo); o que elas não decidem vai para o LLM.
2. **Contagens**: as regras fixas (`intent.rs`) entendem os formatos comuns e escolhem uma das
   ferramentas (`count_word`, `messages_by_hour`, `messages_by_period`, `first_occurrence`,
   `response_time`, `list_messages`); senão, o LLM escolhe e preenche os parâmetros. A ferramenta é
   uma consulta SQL, e a resposta é um template com os números ("como calculei" mostra a ferramenta).
3. **Conteúdo** (`rag.rs`): a conversa é indexada uma vez (trechos de até 12 mensagens, vetores do
   multilingual-e5-small na CPU). A pergunta busca os 5 trechos mais parecidos (filtrando pelo
   período, se ela citar um), e o LLM responde citando ids de mensagens; citações fora dos trechos
   são descartadas, e sem nenhuma válida a resposta vira recusa.
4. **Continuações**: "e ela?" depois de uma contagem repete a ferramenta com outro autor; "e depois?"
   depois de uma pergunta sobre o conteúdo busca de novo com as duas perguntas.

### Projeto irmão: `whatsrecap-evals`

Os modelos, prompts e parâmetros foram escolhidos num benchmark separado, `../whatsrecap-evals`
(fora deste repositório), que mede cada tarefa do LLM com datasets próprios na máquina alvo. Em
desenvolvimento, o app usa o `llama-server` e os modelos baixados por ele.

## Modelos de linguagem

Medidos numa Radeon RX 7600 8 GB (Vulkan, llama.cpp `b11938`, Windows 11):

| Modelo | Roteador | RAG com citações | Prompt / geração (tok/s) | Pico de VRAM¹ | Uso no app |
|---|---|---|---|---|---|
| **Qwen3.5 9B `IQ4_XS`** | **95–98%** | **94%** | 874 / 37,6 | 7,2 GB | padrão (precisa de ~6 GB livres) |
| Qwen3.5 4B `Q4_K_M` | 86–91% | **94%** | 1.382 / 53,0 | 5,5 GB | alternativa com pouca VRAM ou na CPU |
| Gemma 4 E4B `Q4_0` | 73–77% | 59% | 526 / 32,7 | 4,4 GB | descartado (melhor só em brigas) |

¹ Com ~1,5 GB do desktop. Os Qwen rodam sem flash attention, que no Vulkan/Windows os deixa 2–2,5×
mais lentos. Depois dos ajustes de prompt e schema, a seleção de ferramenta do 9B chegou a 92%.
Perguntas livres levam ~1 s no 9B na GPU; o embedder (multilingual-e5-small) indexa ~100 mil
mensagens a cada 1,4 min na CPU (Ryzen 7 5700X).

## Ferramentas de linha de comando

```sh
cargo run --release -p synth -- --days 1825 --per-day 120 [--media] -o conversa.{txt,zip}     # conversa sintética
cargo run --release -p core-stats --example analyze -- conversa.zip [--json stats.json]         # importa + estatísticas com tempos
cargo run --release -p core-chat --example ask -- conversa.db "Quem responde mais rápido?"      # chat só com as regras fixas
cargo run --release -p core-llm --example conteudo -- conversa.db "o que ela disse sobre…"      # indexa e responde com os modelos
cargo run --release -p core-llm --example busca -- conversa.db ../whatsrecap-evals/datasets/rag.json  # mede a busca do RAG
cargo run --release -p core-llm --example dispositivos                                          # GPUs e VRAM livre que o app vê
cargo run -p synth --bin anonymize -- export.txt -o crates/core-parser/tests/fixtures/x.txt    # export real → fixture
```

Referência na máquina alvo: 5 anos / ~190 mil mensagens → importação em ~0,6 s, estatísticas em
~0,1 s; com mídia, ~5,7 mil figurinhas e áudios indexados em ~0,5 s.

## Decisões técnicas

- **Parse em streaming, em duas passadas.** A primeira descobre plataforma, ordem dia/mês (um campo
  > 12 é o dia; se tudo for ambíguo, vence a interpretação que mantém as datas em ordem) e autores.
  A segunda lê linha a linha e insere em lotes de 10 mil. O arquivo nunca fica inteiro em memória.
- **Banco montado em `.db.partial` e renomeado no fim**: uma importação interrompida nunca deixa um
  banco pela metade.
- **Ids sequenciais a partir de 1**: o índice na lista virtualizada é `id - 1`, então saltar para
  uma mensagem (busca, citação do chat) é O(1). Como os ids seguem a ordem do tempo, filtros de
  data também viram intervalos de id.
- **Timestamps sem fuso**: o horário local do export é gravado como está.
- **Emojis por grapheme cluster** com `Extended_Pictographic` (tabela gerada de `emoji-data.txt`):
  👨‍👩‍👧, bandeiras e tons de pele contam como um emoji.
- **Figurinhas**: SHA-256 (a mesma figurinha chega com nomes diferentes) e dHash de 64 bits do
  primeiro frame, com a transparência sobre branco. Hashes a até 4 bits de distância são unidos por
  union-find, o que agrupa reencodes. As miniaturas ficam no banco: o `.zip` pode sumir depois.
- **Áudios**: duração pelo granule position da última página Ogg, menos o *pre-skip* do `OpusHead`.
- **"Você usa muito mais"**: log-odds com prior de Dirichlet informativo (z ≥ 1,96 e razão ≥ 1,5×).
- **LLM com saída restrita por JSON schema**, temperatura 0. A ordem das chaves no schema importa (o
  modelo preenche os campos na ordem das `properties`). Regras fixas sempre antes do LLM: são
  instantâneas e exatas nos formatos que conhecem.
- **Modelo escolhido pela VRAM livre real**: no Windows, o app desconta a memória que outros
  processos usam (contador "GPU Adapter Memory"), tenta o maior modelo que cabe e cai para o menor
  e, por último, para a CPU.
- **Busca só vetorial, por força bruta** sobre os vetores no SQLite: exata e em ~50 ms com ~19 mil
  trechos. A busca híbrida com FTS5 piorou o resultado nas medições e fica desligada.
- **Citações conferidas**: a resposta sobre o conteúdo só sai se citar mensagens que estavam nos
  trechos lidos pelo modelo.

## Formatos suportados

- Android: `dd/mm/aaaa hh:mm - Autor: msg` (também `,` após a data, AM/PM e separadores `.`/`-`)
- iOS: `[dd/mm/aaaa, hh:mm:ss] Autor: msg`, com remoção de `U+200E` e espaços especiais
- Tipos: texto, figurinha, áudio, imagem, vídeo, documento, apagada, sistema e mídia oculta;
  marcadores de edição são removidos. Conversas com mais de 2 autores são recusadas.

Os marcadores foram escritos a partir de formatos conhecidos (pt-BR, en, parte do es) e **ainda
precisam ser validados com exports reais**, de Android e iOS, com e sem mídia.

## Documentação

- [`docs/REQUISITOS.md`](docs/REQUISITOS.md): pré-requisitos, modelo de linguagem e caminhos dos arquivos
- [`docs/TODO.md`](docs/TODO.md): pendências em ordem de dependência
- [`docs/design-brief.md`](docs/design-brief.md): contrato de dados para a interface
- [`CLAUDE.md`](CLAUDE.md): guia rápido de arquitetura e comandos para quem mexe no código
