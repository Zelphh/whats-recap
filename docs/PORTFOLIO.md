# WhatsRecap

> Analisador de conversas do WhatsApp **100% local**: estatísticas, visualizações e um chat que
> responde perguntas sobre a conversa, com um modelo de linguagem rodando na própria GPU.

**Repositórios:** [Zelphh/whats-recap](https://github.com/Zelphh/whats-recap) (app) ·
[Zelphh/whatsrecap-evals](https://github.com/Zelphh/whatsrecap-evals) (benchmark de modelos)
**Período:** set–nov 2026 · **Status:** em desenvolvimento (estatísticas, dashboard, mídia e chat quantitativo prontos; análises semânticas e RAG em andamento)
**Papel:** projeto pessoal, do planejamento à interface (solo)

---

## Resumo

O WhatsRecap é um app desktop que importa o export de uma conversa do WhatsApp entre duas pessoas e
mostra quem manda mais mensagens, quem responde mais rápido, horários, palavras e emojis favoritos,
figurinhas mais usadas, duração dos áudios e muito mais. Também tem um chat em português: o usuário
pergunta "quem responde mais rápido à noite?" ou "quantas vezes ela falou 'saudade' no ano passado?"
e recebe a resposta com os números e um "como calculei".

Nenhuma mensagem sai do computador. Até o modelo de linguagem roda localmente, num `llama-server`
(llama.cpp) com backend Vulkan, sem APIs na nuvem.

### Princípio central: código conta, LLM classifica

Toda contagem e agregação é determinística (Rust + SQLite). O LLM só classifica a pergunta, escolhe
uma ferramenta e preenche os parâmetros, com saída restrita por JSON schema. Ele **nunca produz os
números finais**, o que elimina a alucinação numérica por construção.

---

## Destaques técnicos

- **Desempenho:** uma conversa de 5 anos (~190 mil mensagens) é importada em ~0,6 s e as
  estatísticas saem em ~0,1 s; ~5,7 mil figurinhas e áudios são indexados em ~0,5 s.
- **Parser em streaming, em duas passadas:** a primeira descobre plataforma (Android/iOS), ordem
  dia/mês e autores; a segunda insere em lotes de 10 mil dentro de transações. O arquivo nunca é
  carregado inteiro em memória.
- **Importação atômica:** o banco é montado em `.db.partial` e renomeado ao final; uma importação
  cancelada ou interrompida nunca deixa um banco pela metade.
- **Figurinhas agrupadas por similaridade visual:** SHA-256 para duplicatas exatas e dHash de 64 bits
  do primeiro frame (com a transparência composta sobre branco) unidos por union-find, o que agrupa
  a mesma figurinha reencodada.
- **Duração de áudio sem decodificar:** lida direto do container Ogg (granule position da última
  página menos o *pre-skip* do `OpusHead`, ÷ 48.000).
- **Emojis por grapheme cluster** (`Extended_Pictographic`): 👨‍👩‍👧, bandeiras e tons de pele contam como um.
- **"Você usa muito mais"** com log-odds e prior de Dirichlet informativo, em vez de contagem bruta.
- **Frontend que nunca recebe a conversa inteira:** páginas sob demanda numa lista virtualizada,
  busca full-text com FTS5 e estatísticas pré-calculadas em cache. Saltar para qualquer mensagem é
  O(1) (ids sequenciais = índice na lista).
- **Chat híbrido:** regras fixas resolvem as perguntas comuns sem LLM; o que elas não entendem vai
  para o modelo local, que escolhe a ferramenta SQL e os argumentos. O servidor do modelo sobe sob
  demanda e é encerrado com o app.

---

## Benchmark de modelos (whatsrecap-evals)

Para escolher o modelo, construí um harness de avaliação em Rust que roda na máquina alvo
(Ryzen 7 5700X + Radeon RX 7600 8 GB) e mede o que importa para o app.

- Usa os **mesmos prompts, schemas e heurísticas do app** (depende do crate `core-chat` por `path`,
  sem cópias), então o que é medido é exatamente o que vai para produção.
- **Seis tarefas** com datasets rotulados à mão em pt-BR: roteador, seleção de ferramenta, redação,
  desculpas, brigas e RAG, além de embeddings (vetorial × FTS5 × híbrida) e throughput/VRAM.
- **Métricas 100% determinísticas** (nenhum LLM avalia outro): acurácia, F1, IoU, MRR, recall@k,
  números inventados, consistência entre repetições.
- Cada execução grava modelo, quantização, versão do llama.cpp, flags, hardware e o log do servidor,
  para que os resultados sejam reproduzíveis.

### Resultados (RX 7600, Vulkan, Windows 11)

| modelo | roteador | redação | RAG | geração | pico VRAM |
|---|---|---|---|---|---|
| **Qwen3.5 9B `IQ4_XS`** (escolhido) | **98%** | **86%** | **94%** | 37,6 tok/s | 7,2 GB |
| Qwen3.5 4B `Q4_K_M` (alternativa) | 91% | 71% | 94% | 53,0 tok/s | 5,5 GB |
| Gemma 4 E4B `Q4_0` | 73% | 57% | 59% | 32,7 tok/s | 4,4 GB |

Latência de 1–2 s por resposta no chat e 100% de consistência entre repetições no modelo escolhido.

### Achados que mudaram o app

- **Ordem das chaves no JSON schema.** O `serde_json` serializava as chaves em ordem alfabética, e o
  schema chegava ao llama.cpp com `"args"` antes de `"tool"`: a gramática obrigava o modelo a
  preencher os argumentos *antes* de escolher a ferramenta. Corrigir a ordem levou o Qwen 9B de
  **14 para 39 de 40** ferramentas certas.
- **Prompt de seleção de ferramenta:** com datas relativas calculadas no código e passadas prontas,
  regras de autor e exemplos, o acerto exato foi de **72,7% para 93,2%** e a latência p50 caiu de
  1,08 s para 0,62 s.
- **Flash attention no Vulkan/Windows** deixava os Qwen 2–2,5× mais lentos no `llama-server`
  (análise completa de 5,7 h → 2,35 h no 4B ao desligar), enquanto o Gemma é o contrário. As flags
  do servidor precisam ser por modelo.
- **Latência do chat de 3–5 s para 1,2–1,9 s** com dois slots no `llama-server` e sem cache de slot
  em RAM (o servidor trocava o cache do roteador pelo da ferramenta a cada pergunta).
- **Embeddings:** a busca só vetorial (`multilingual-e5-small`, MRR 0,84) venceu a híbrida com RRF
  (0,70), contrariando a expectativa inicial.

---

## Stack

| Camada | Tecnologias |
|---|---|
| Desktop | Tauri v2 |
| Backend | Rust (edition 2024), workspace com 7 crates, rayon, rusqlite |
| Dados | SQLite por conversa, FTS5, migrações por `PRAGMA user_version` |
| Frontend | React 19, TypeScript, Vite, react-virtuoso, gráficos em SVG próprios |
| IA local | llama.cpp (`llama-server`, Vulkan), Qwen3.5 9B GGUF, saída por JSON schema |
| Qualidade | CI com `cargo fmt`, `clippy -D warnings` e testes; fixtures com snapshots; harness de benchmark |

---

## Arquitetura

```
.txt / .zip
   │
   ▼
core-parser ──► core-storage ──► core-stats ──► dashboard (React)
 (streaming,     (SQLite, FTS5,   (features 1–18,
  2 passadas)     sessões, cache)  rayon)
                     │
                     ├──► core-media   figurinhas (SHA-256 + dHash) e áudios (Ogg)
                     │
                     └──► core-chat ──► regras fixas ──► ferramenta SQL ──► resposta com números
                              │
                              └──► core-llm  (llama-server local, JSON schema)
                                     ▲
                                     └── modelo escolhido pelo whatsrecap-evals
```

- **core-parser** — `.txt`/`.zip` → mensagens normalizadas (Android e iOS, vários idiomas)
- **core-storage** — um SQLite por conversa, importação atômica, busca FTS5
- **core-stats** — estatísticas determinísticas, paralelizadas e em cache
- **core-media** — agrupamento de figurinhas e duração de áudios
- **core-chat** — roteador, interpretação da pergunta, ferramentas SQL e respostas
- **core-llm** — cliente e gerência de processo do `llama-server`
- **synth** — gerador de conversas sintéticas (com mídia WebP/Ogg real) e anonimizador de fixtures

---

## Privacidade e dados de teste

- Nenhum dado de conversa sai da máquina, nem para o modelo de linguagem.
- Testes, demos e benchmarks usam **conversas sintéticas** geradas pelo crate `synth` e datasets
  fictícios escritos à mão; exports reais só entram como fixtures depois de anonimizados.

---

## Números do projeto

- ~9,3 mil linhas de Rust no app, ~2,9 mil de TypeScript/React e ~4,2 mil de Rust no harness de avaliação
- 67 testes no backend, com fixtures do parser validadas por snapshot
- 9 modelos de linguagem e 2 embedders catalogados no benchmark; 3 avaliados a fundo na GPU alvo

---

## Próximos passos

- Empacotar o `llama-server` como sidecar do Tauri e baixar o modelo pelo app na primeira execução
- Detecção de **desculpas** e **brigas** ao longo da conversa, com eventos clicáveis até a mensagem original
- **Chat tipo 2 (RAG)** com `sqlite-vec`, embeddings na CPU e citações que abrem o trecho no visualizador
- Validar o parser com mais exports reais anonimizados e gerar o instalador para Windows

---

## Sugestões para a página do portfólio

- **Screenshots:** tela inicial, dashboard com gráficos, visualizador com busca, chat com o
  "como calculei" e o grupo de figurinhas mais usadas (usar uma conversa sintética do `synth`).
- **Tagline curta:** "Estatísticas e chat sobre suas conversas do WhatsApp, com IA rodando no seu PC."
- **Tags:** Rust · Tauri · React · TypeScript · SQLite · LLM local · llama.cpp · Avaliação de modelos
