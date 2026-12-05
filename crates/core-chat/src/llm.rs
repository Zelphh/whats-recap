//! Contrato com o LLM: schemas JSON para saída estruturada no `llama-server` (`json_schema`) e
//! os prompts. As versões daqui são as que venceram no `whatsrecap-evals` (Qwen3.5 9B, RX 7600):
//! roteador com exemplos (98% de acerto) e seleção de ferramenta com datas relativas já calculadas,
//! regras de autor em comparações, "nenhuma ferramenta" e exemplos (93% de acerto exato em B com
//! 50 perguntas; era 73% antes dessas regras).

use chrono::{Datelike, Months, NaiveDate};
use regex::Regex;
use serde_json::{Value, json};

/// Schema da classificação da pergunta: `{"type": "quantitative" | "retrieval" | "global"}`.
/// Desserializa em [`crate::Route`] pelo campo `type`.
pub fn router_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "type": { "enum": ["quantitative", "retrieval", "global"] } },
        "required": ["type"],
        "additionalProperties": false
    })
}

/// Prompt de sistema do roteador; a pergunta vai como mensagem do usuário.
pub fn router_prompt() -> String {
    "Você classifica perguntas sobre uma conversa de WhatsApp entre duas pessoas. Responda só com o tipo:\n\
- quantitative: contagem, frequência, comparação ou estatística que dá para calcular (quantas vezes, quem manda \
mais, que horas, qual mês, tempo de resposta, primeira vez que alguém disse algo) ou lista as mensagens de \
alguém num horário ou numa data.\n\
- retrieval: pergunta pontual sobre o conteúdo de algum momento da conversa (o que alguém disse, quando combinaram \
algo, onde foram).\n\
- global: pede uma análise ou resumo da conversa inteira ou da relação (como evoluiu, resumo, melhor fase).\n\n\
Exemplos:\n\
\"quantas vezes ela me chamou de chato?\" → quantitative\n\
\"quem puxa mais assunto de manhã?\" → quantitative\n\
\"quais foram as mensagens dela de madrugada?\" → quantitative\n\
\"o que a gente decidiu sobre o aluguel?\" → retrieval\n\
\"qual era o nome do restaurante que ele indicou?\" → retrieval\n\
\"a gente brigava mais no começo?\" → global\n\
\"me conta como foi nosso 2023\" → global"
        .to_string()
}

/// `{"tool": "none", "args": {}}`: a pergunta não cabe em nenhuma ferramenta. Não é uma
/// [`crate::ToolCall`]; quem chama trata antes de desserializar.
pub const NO_TOOL: &str = "none";

/// Schema de [`crate::ToolCall`] (mais a saída [`NO_TOOL`]). Os nomes das pessoas entram como
/// `enum`, então o modelo não consegue inventar um autor.
///
/// A ordem das chaves importa: o llama.cpp gera os campos na ordem das `properties`, então
/// `"tool"` vem antes de `"args"` para o modelo escolher a ferramenta antes de preencher os
/// parâmetros. Em ordem alfabética (`"args"` primeiro), o acerto da ferramenta caía de 39/40 para
/// 14/40 no Qwen3.5 9B. Depende de `serde_json/preserve_order` (ver o teste
/// `tool_schema_puts_tool_before_args`).
pub fn tool_schema(authors: &[String]) -> Value {
    let date = json!({ "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" });
    let author = json!({ "enum": authors });
    let word = json!({ "type": "string", "minLength": 1, "maxLength": 60 });
    let tool = |name: &str, props: Value, required: &[&str]| {
        json!({
            "type": "object",
            "properties": {
                "tool": { "const": name },
                "args": { "type": "object", "properties": props, "required": required, "additionalProperties": false }
            },
            "required": ["tool", "args"],
            "additionalProperties": false
        })
    };
    json!({
        "oneOf": [
            tool("count_word", json!({ "word": word, "author": author, "from": date, "to": date }), &["word"]),
            tool("messages_by_hour", json!({ "author": author, "from": date, "to": date }), &[]),
            tool(
                "messages_by_period",
                json!({
                    "granularity": { "enum": ["day", "week", "month", "year", "weekday"] },
                    "author": author, "from": date, "to": date
                }),
                &["granularity"],
            ),
            tool("first_occurrence", json!({ "word": word, "author": author }), &["word"]),
            tool("response_time", json!({ "author": author, "from": date, "to": date }), &[]),
            tool(
                "list_messages",
                json!({
                    "author": author, "from": date, "to": date,
                    "hour_from": { "type": "integer", "minimum": 0, "maximum": 23 },
                    "hour_to": { "type": "integer", "minimum": 0, "maximum": 24 },
                    "word": word
                }),
                &[],
            ),
            tool(NO_TOOL, json!({}), &[]),
        ]
    })
}

/// Prompt de sistema para escolher a ferramenta. Datas em `AAAA-MM-DD`; `today` resolve datas
/// relativas ("ano passado"), que já vão calculadas no prompt: o modelo errava a conta (trocava
/// "ano passado" pelos últimos 12 meses).
///
/// `me` é quem pergunta (das configurações da conversa). Sem ele, o prompt é o medido no evals:
/// "eu" nunca vira autor e pronomes ficam com o modelo.
pub fn tool_selection_prompt(
    authors: &[String],
    me: Option<&str>,
    first_date: &str,
    last_date: &str,
    today: &str,
) -> String {
    format!(
        "Você escolhe UMA ferramenta para responder a uma pergunta sobre uma conversa de WhatsApp entre {} (de {first_date} a {last_date}). Você não lê a conversa: só escolhe a ferramenta e preenche os parâmetros.

Ferramentas:
- count_word(word, author?, from?, to?): quantas vezes uma palavra ou expressão curta aparece, por pessoa.
- messages_by_hour(author?, from?, to?): mensagens por hora do dia (0–23), por pessoa. Use para partes do dia (madrugada, manhã, tarde, noite, \"de dia\"), \"que horas\" e \"quem manda mais mensagem\" (\"quem fala mais\", \"quem é mais tagarela\").
- messages_by_period(granularity, author?, from?, to?): mensagens por período. granularity: \"weekday\" para dia da semana, segunda a domingo, \"semana ou fim de semana\"; \"day\" para um dia do calendário; \"week\" para semanas do calendário (\"qual semana\", \"por semana\"); \"month\" para meses, épocas e estações do ano; \"year\" para anos.
- first_occurrence(word, author?): a primeira mensagem com a palavra ou expressão.
- response_time(author?, from?, to?): tempo de resposta (média e mediana) por pessoa.
- list_messages(author?, from?, to?, hour_from?, hour_to?, word?): lista as mensagens de um filtro exato (\"quais foram as mensagens\", \"mostra as mensagens\", \"o que ela mandou das 7h às 8h\", \"o que ele mandou no Natal\"). hour_from e hour_to são horas cheias, hour_to exclusiva: \"das 7h às 8h\" = 7 e 8; \"das 22h às 2h\" = 22 e 2; \"às 7h\" = 7 e 7; madrugada = 0 e 6, manhã = 6 e 12, tarde = 12 e 18, noite = 18 e 24. \"word\" só quando a pergunta pede mensagens com uma palavra.

Pessoas: {}. Preencha \"author\" só quando a pergunta for sobre UMA pessoa. Em comparações (\"quem...?\", \"X ou Y?\", \"eu ou ela?\", \"quem fala mais...\"), omita \"author\": as ferramentas já devolvem os números das duas.

Datas: AAAA-MM-DD, inclusivas; omita \"from\" e \"to\" quando a pergunta não fala de período. Hoje é {today}. {}Outros períodos (meses, estações, datas comemorativas) também viram \"from\" e \"to\"; o verão vai de 21 de dezembro a 20 de março; o Natal, 24 e 25 de dezembro.

Em count_word e first_occurrence, \"word\" é só a palavra ou expressão procurada, sem aspas, como a pessoa escreveria. Se nenhuma ferramenta responde, use {{\"tool\":\"{NO_TOOL}\",\"args\":{{}}}}: brigas, sentimentos, assuntos, opiniões, contagem de mídia (figurinhas, áudios, fotos, vídeos) e categorias de palavras (palavrões, emojis em geral). Nunca troque uma categoria por uma palavra ou emoji de exemplo.

Exemplos (sem as datas):
\"quem fala mais 'bom dia', eu ou ele?\" → {{\"tool\":\"count_word\",\"args\":{{\"word\":\"bom dia\"}}}}
\"quantas vezes eu falei 'oi'?\" → {}
\"quem demora mais pra responder?\" → {{\"tool\":\"response_time\",\"args\":{{}}}}
\"falamos mais no sábado ou na segunda?\" → {{\"tool\":\"messages_by_period\",\"args\":{{\"granularity\":\"weekday\"}}}}
\"quais foram as mensagens entre 22h e 2h?\" → {{\"tool\":\"list_messages\",\"args\":{{\"hour_from\":22,\"hour_to\":2}}}}",
        authors.join(" e "),
        people(authors, me),
        relative_dates(today),
        first_person_example(me)
    )
}

/// Como resolver "eu", "ela" e apelidos, sabendo ou não quem pergunta.
fn people(authors: &[String], me: Option<&str>) -> String {
    let other = me.and_then(|m| authors.iter().find(|a| a.as_str() != m));
    match (me, other) {
        (Some(me), Some(other)) => format!(
            "apelidos (\"a Aninha\") se referem a uma das duas pelo nome. Quem pergunta é {me}: \"eu\" e os verbos na primeira pessoa (\"falei\", \"mandei\") são {me}; \"ela\", \"ele\", \"dela\" e \"dele\" são {other}"
        ),
        _ => "apelidos e pronomes (\"ela\", \"ele\", \"a Aninha\") se referem a uma das duas pelo nome. Quem pergunta é uma das duas, mas você não sabe qual: \"eu\", \"me\" e \"mim\" nunca viram \"author\"".to_string(),
    }
}

fn first_person_example(me: Option<&str>) -> String {
    let args = match me {
        Some(me) => json!({ "word": "oi", "author": me }),
        None => json!({ "word": "oi" }),
    };
    json!({ "tool": "count_word", "args": args }).to_string()
}

/// Períodos relativos a hoje: o nome no prompt, como aparece na pergunta (minúsculas, sem
/// acentos) e o intervalo.
fn relative_periods(t: NaiveDate) -> [(&'static str, Regex, NaiveDate, NaiveDate); 5] {
    let d = |y: i32, m: u32, day: u32| NaiveDate::from_ymd_opt(y, m, day).unwrap_or(t);
    let month_start = d(t.year(), t.month(), 1);
    let last_month_end = month_start.pred_opt().unwrap_or(t);
    let year_ago = t.checked_sub_months(Months::new(12)).unwrap_or(t);
    let re = |s: &str| Regex::new(&format!(r"\b(?:{s})\b")).unwrap();
    [
        ("\"este ano\"", re("n?es[st]e ano"), d(t.year(), 1, 1), t),
        (
            "\"ano passado\"",
            re("ano passado"),
            d(t.year() - 1, 1, 1),
            d(t.year() - 1, 12, 31),
        ),
        ("\"este mês\"", re("n?es[st]e mes"), month_start, t),
        (
            "\"mês passado\"",
            re("mes passado"),
            d(last_month_end.year(), last_month_end.month(), 1),
            last_month_end,
        ),
        (
            "\"último ano\" ou \"últimos 12 meses\"",
            re("ultimo ano|ultimos 12 meses|ultimos doze meses"),
            year_ago,
            t,
        ),
    ]
}

/// "ano passado = 2025-01-01 a 2025-12-31; …" a partir de `today` (vazio se a data for inválida).
fn relative_dates(today: &str) -> String {
    let Ok(t) = NaiveDate::parse_from_str(today, "%Y-%m-%d") else {
        return String::new();
    };
    let iso = |x: NaiveDate| x.format("%Y-%m-%d").to_string();
    let list: Vec<String> = relative_periods(t)
        .iter()
        .map(|(name, _, from, to)| format!("{name} = {} a {}", iso(*from), iso(*to)))
        .collect();
    format!("Use estes intervalos: {}. ", list.join("; "))
}

/// O intervalo de um período relativo da pergunta ("ano passado", "este mês"), se for o único
/// período citado: em "no Natal do ano passado", o ano inteiro estaria errado, e fica `None`.
/// Rede de segurança para quando o modelo esquece as datas (o Qwen3.5 4B ignorava "no ano passado"
/// em `response_time`).
pub fn relative_range(question: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let q = crate::router::fold(question);
    let mut hits = relative_periods(today)
        .into_iter()
        .filter(|(_, re, _, _)| re.is_match(&q));
    let (_, re, from, to) = hits.next()?;
    if hits.next().is_some() || crate::intent::has_relative_period(&re.replace_all(&q, " ")) {
        return None;
    }
    Some((from, to))
}

/// Schema da resposta sobre o conteúdo (chat tipo 2), o do evals: achou ou não, a resposta e os ids
/// das mensagens que a sustentam.
pub fn rag_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "found": { "type": "boolean" },
            "answer": { "type": "string", "maxLength": 400 },
            "citations": { "type": "array", "items": { "type": "integer" }, "maxItems": 6 }
        },
        "required": ["found", "answer", "citations"],
        "additionalProperties": false
    })
}

/// Prompt de sistema da resposta sobre o conteúdo, com os trechos achados pela busca (o do evals:
/// 94% de acerto no Qwen3.5, com citações válidas e recusa quando a resposta não está nos trechos).
pub fn rag_prompt(a: &str, b: &str, context: &str) -> String {
    format!(
        "Você responde perguntas sobre uma conversa de WhatsApp entre {a} e {b} usando SOMENTE os trechos abaixo. Cada linha é \"[id] data Pessoa: mensagem\".
- Se a resposta estiver nos trechos: found = true, answer em português (uma ou duas frases, cite os ids no texto como #123) e citations com os ids das mensagens que sustentam a resposta.
- Se não estiver: found = false, answer explica que não encontrou na conversa, citations = [].
Nunca use conhecimento de fora nem invente detalhes.

Trechos:
{context}"
    )
}

/// Prompt para redigir a resposta final a partir do resultado da ferramenta.
pub fn answer_prompt(question: &str, tool_output: &Value) -> String {
    format!(
        "Pergunta: {question}\n\nResultado calculado (JSON):\n{}\n\n\
Responda em português, em uma ou duas frases, usando SOMENTE os números do resultado. \
Não invente números nem arredonde de forma que mude o sentido.",
        serde_json::to_string_pretty(tool_output).unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ToolCall;

    #[test]
    fn schema_covers_every_tool_and_parses_model_output() {
        let s = tool_schema(&["Julieta".into(), "Romeu".into()]);
        let names: Vec<&str> = s["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["properties"]["tool"]["const"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "count_word",
                "messages_by_hour",
                "messages_by_period",
                "first_occurrence",
                "response_time",
                "list_messages",
                "none"
            ]
        );
        assert_eq!(
            s["oneOf"][0]["properties"]["args"]["properties"]["author"]["enum"][1],
            "Romeu"
        );

        // Saídas no formato do schema desserializam para ToolCall.
        let out = r#"{"tool":"count_word","args":{"word":"amor","author":"Romeu","from":"2024-01-01"}}"#;
        let call: ToolCall = serde_json::from_str(out).unwrap();
        assert_eq!(call.name(), "count_word");
        assert_eq!(call.author(), Some("Romeu"));
        let out = r#"{"tool":"messages_by_period","args":{"granularity":"weekday"}}"#;
        assert!(serde_json::from_str::<ToolCall>(out).is_ok());
        let out = r#"{"tool":"list_messages","args":{"author":"Julieta","hour_from":7,"hour_to":8}}"#;
        let call: ToolCall = serde_json::from_str(out).unwrap();
        assert_eq!((call.name(), call.author()), ("list_messages", Some("Julieta")));
        assert!(serde_json::from_str::<ToolCall>(r#"{"tool":"drop_table","args":{}}"#).is_err());
    }

    #[test]
    fn tool_schema_puts_tool_before_args() {
        // O texto enviado ao llama-server, não o Value: é a ordem serializada que vira gramática.
        let s = serde_json::to_string(&tool_schema(&["Julieta".into(), "Romeu".into()])).unwrap();
        let branches = s.matches(r#""properties":{"tool":"#).count();
        assert_eq!(branches, 7, "\"tool\" tem de vir antes de \"args\" em cada ramo: {s}");
    }

    #[test]
    fn relative_dates_are_computed() {
        let p = tool_selection_prompt(
            &["Julieta".into(), "Romeu".into()],
            None,
            "2021-03-14",
            "2026-03-31",
            "2026-03-31",
        );
        assert!(p.contains("\"ano passado\" = 2025-01-01 a 2025-12-31"), "{p}");
        assert!(p.contains("\"mês passado\" = 2026-02-01 a 2026-02-28"), "{p}");
        assert!(p.contains("\"últimos 12 meses\" = 2025-03-31 a 2026-03-31"), "{p}");
        assert!(!tool_selection_prompt(&[], None, "", "", "ontem").contains("ano passado\" ="));
    }

    #[test]
    fn relative_range_only_when_unambiguous() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let today = d("2026-11-20");
        let r = |q: &str| relative_range(q, today);
        assert_eq!(
            r("quanto tempo ela demora pra responder no ano passado?"),
            Some((d("2025-01-01"), d("2025-12-31")))
        );
        assert_eq!(r("e nesse mês?"), Some((d("2026-11-01"), d("2026-11-20"))));
        assert_eq!(r("mês passado"), Some((d("2026-10-01"), d("2026-10-31"))));
        assert_eq!(r("nos últimos 12 meses"), Some((d("2025-11-20"), d("2026-11-20"))));
        // O ano inteiro estaria errado: outro período junto.
        assert_eq!(r("o que ela mandou no natal do ano passado?"), None);
        assert_eq!(r("no verão passado"), None);
        assert_eq!(r("quem responde mais rápido?"), None);
    }

    #[test]
    fn prompt_knows_who_asks() {
        let authors = ["Matheus".to_string(), "Julieta".to_string()];
        // Sem quem pergunta: o texto medido no evals.
        let p = tool_selection_prompt(&authors, None, "2024-01-01", "2024-12-31", "2024-12-31");
        assert!(p.contains("Quem pergunta é uma das duas, mas você não sabe qual: \"eu\", \"me\" e \"mim\" nunca viram \"author\". Preencha"), "{p}");
        assert!(
            p.contains(r#""quantas vezes eu falei 'oi'?" → {"tool":"count_word","args":{"word":"oi"}}"#),
            "{p}"
        );
        let p = tool_selection_prompt(&authors, Some("Matheus"), "2024-01-01", "2024-12-31", "2024-12-31");
        assert!(p.contains("Quem pergunta é Matheus"), "{p}");
        assert!(p.contains("\"dele\" são Julieta. Preencha"), "{p}");
        assert!(
            p.contains(r#"{"tool":"count_word","args":{"word":"oi","author":"Matheus"}}"#),
            "{p}"
        );
    }

    #[test]
    fn redundant_range_is_dropped() {
        let d = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let (first, last) = (d("2021-03-14"), d("2026-02-27"));
        let call = |from: &str, to: &str| ToolCall::MessagesByHour {
            author: None,
            from: Some(d(from)),
            to: Some(d(to)),
        };
        let range = |c: ToolCall| c.without_redundant_range(first, last).range();

        // Período inteiro (ou além dele) equivale a não filtrar.
        assert_eq!(range(call("2021-03-14", "2026-02-27")), (None, None));
        assert_eq!(range(call("2020-01-01", "2030-12-31")), (None, None));
        // Só a ponta que não restringe some.
        assert_eq!(range(call("2021-03-14", "2024-12-31")), (None, Some(d("2024-12-31"))));
        assert_eq!(range(call("2024-01-01", "2026-02-27")), (Some(d("2024-01-01")), None));
        assert_eq!(
            range(call("2024-01-01", "2024-12-31")),
            (Some(d("2024-01-01")), Some(d("2024-12-31")))
        );
    }
}
