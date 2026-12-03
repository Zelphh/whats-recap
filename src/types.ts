// Espelho dos tipos serializados pelo backend Rust (serde, camelCase).

export type MessageKind =
  | "text" | "sticker" | "audio" | "image" | "video" | "doc" | "deleted" | "system" | "media_hidden";

export interface ImportSummary {
  sourceName: string;
  hasMedia: boolean;
  platform: "android" | "ios";
  dateOrder: "dmy" | "mdy" | "ymd";
  authors: string[];
  messageCount: number;
  firstTs: number;
  lastTs: number;
  sessionCount: number;
  sessionGapSecs: number;
  importedAt: number;
  orphanLines: number;
  invalidDates: number;
}

export interface ConversationInfo {
  id: string;
  summary: ImportSummary;
}

export interface MessageRow {
  id: number;
  ts: number;
  author: string | null;
  kind: MessageKind;
  text: string | null;
  mediaFile: string | null;
  sessionId: number;
}

export interface Count {
  item: string;
  count: number;
}

export interface Totals {
  messages: number;
  words: number;
  textMessages: number;
  avgWordsPerMessage: number;
  stickers: number;
  audios: number;
  images: number;
  videos: number;
  docs: number;
  mediaHidden: number;
  deleted: number;
}

export interface LongestMessage {
  id: number;
  author: number;
  ts: number;
  words: number;
  chars: number;
  preview: string;
}

export interface Series {
  start: string;
  values: number[][];
}

export interface ExclusiveWord {
  word: string;
  count: number;
  otherCount: number;
  ratio: number | null;
  zScore: number;
}

export interface ResponseStats {
  count: number;
  meanSecs: number;
  medianSecs: number;
  buckets: [number, number, number, number];
}

export interface Stats {
  version: number;
  authors: string[];
  hasMedia: boolean;
  totals: Totals;
  perAuthor: Totals[];
  longestMessage: LongestMessage | null;
  days: {
    firstDate: string | null;
    lastDate: string | null;
    activeDays: number;
    spanDays: number;
    activePct: number;
  };
  daily: Series;
  monthly: Series;
  weekday: {
    totals: number[][];
    occurrences: number[];
    avgPerOccurrence: number[];
    mostActive: number;
    leastActive: number;
  };
  weekdayChartText: string;
  hourly: number[][];
  topWords: Count[];
  topWordsByAuthor: Count[][];
  topEmojis: Count[];
  topEmojisByAuthor: Count[][];
  exclusiveWords: { onlyYou: ExclusiveWord[]; muchMore: ExclusiveWord[] }[];
  responseTimes: ResponseStats[];
  fastestResponder: number | null;
  /** Figurinhas e áudios; `null` no modo sem mídia. */
  media: MediaStats | null;
}

export interface StickerCount {
  file: string;
  count: number;
  variants: number;
}

export interface AudioStats {
  count: number;
  withDuration: number;
  totalMs: number;
  avgMs: number;
}

export interface MediaStats {
  topStickers: StickerCount[];
  topStickersByAuthor: StickerCount[][];
  distinctStickers: number;
  missingStickers: number;
  audio: AudioStats[];
}

export interface StatsSettings {
  sessionGapSecs: number;
  minExclusiveFreq: number;
  stopwords: string[];
  stripAccents: boolean;
  groupSkinTones: boolean;
  stickerMaxDistance: number;
}

export interface ImportProgressEvent {
  phase: "detect" | "parse" | "index" | "media" | "stats";
  fraction: number;
  messages: number;
}

// Chat (tipo 1: perguntas quantitativas).

export type ChatRoute = "quantitative" | "retrieval" | "global" | "undecided";

/** Filtro de `list_messages` (chaves em snake_case, como o LLM preenche). Horas: `hour_from`
 * inclusiva, `hour_to` exclusiva; `hour_from > hour_to` passa da meia-noite, iguais = aquela hora. */
export interface ListFilter {
  author?: string;
  from?: string;
  to?: string;
  hour_from?: number;
  hour_to?: number;
  word?: string;
}

export interface ToolCall {
  tool: "count_word" | "messages_by_hour" | "messages_by_period" | "first_occurrence" | "response_time" | "list_messages";
  args: ListFilter & {
    granularity?: "day" | "week" | "month" | "year" | "weekday";
  };
}

export interface ChatAnswer {
  route: ChatRoute;
  text: string;
  tool: ToolCall | null;
  /** Resultado bruto da ferramenta (JSON); a interface só mostra o texto e as citações. */
  result: unknown;
  /** Quem escolheu a ferramenta: as regras fixas ou o modelo de linguagem. */
  interpretedBy: "heuristic" | "llm" | null;
  citations: MessageRow[];
  /** Respondida como continuação da pergunta anterior ("e depois?"). */
  followup: boolean;
}

/** A última pergunta respondida, mandada junto com a próxima para o chat entender continuações. */
export interface PreviousTurn {
  question: string;
  route: ChatRoute;
  answer: string;
  /** Ids das mensagens citadas. */
  citations: number[];
  /** Ferramenta usada (contagens), para "e ela?" repetir com outro autor. */
  tool: ToolCall | null;
}

/** Modelo de linguagem do chat: ausente (só regras fixas), ainda não carregado, carregando ou pronto. */
export type LlmStatus = "off" | "idle" | "loading" | "ready";

export interface LlmDevice {
  id: string;
  name: string;
  totalMib: number;
  freeMib: number;
}

export interface LlmModel {
  id: string;
  name: string;
  file: string;
  size: number;
  minVramMib: number;
  downloaded: boolean;
  /** Baixado pelo app (pode ser apagado pelas configurações). */
  removable: boolean;
  path: string | null;
  /** Bytes de um download interrompido, que será retomado. */
  partialBytes: number | null;
  downloading: boolean;
}

export interface LlmActive {
  modelId: string;
  modelName: string;
  backend: "gpu" | "cpu";
  device: string | null;
}

export interface LlmInfo {
  status: LlmStatus;
  /** O llama-server foi encontrado na instalação. */
  runtime: boolean;
  gpu: LlmDevice | null;
  models: LlmModel[];
  /** Modelo de busca das perguntas sobre o conteúdo (roda na CPU). */
  embedder: LlmModel;
  embedderLoaded: boolean;
  active: LlmActive | null;
  /** O que vai carregar na próxima pergunta livre. */
  next: LlmActive | null;
  lastError: string | null;
}

export interface LlmDownloadEvent {
  modelId: string;
  phase: "resume" | "download";
  done: number;
  total: number;
}

/** Índice de busca de uma conversa (perguntas sobre o conteúdo). */
export interface RagIndexStatus {
  /** Trechos no índice (0: nunca indexada). */
  total: number;
  /** Trechos já com vetor. */
  embedded: number;
  /** Indexada por inteiro: as perguntas sobre o conteúdo podem ser respondidas. */
  ready: boolean;
  /** Índice de uma versão antiga: será refeito. */
  stale: boolean;
}

export interface RagInfo extends RagIndexStatus {
  running: boolean;
  busyElsewhere: boolean;
  embedderDownloaded: boolean;
  llmAvailable: boolean;
  messageCount: number;
}

export interface RagProgressEvent {
  id: string;
  done: number;
  total: number;
}
