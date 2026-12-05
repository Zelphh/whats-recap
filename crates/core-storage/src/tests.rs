use super::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const CHAT: &str = "\
12/01/2023 08:00 - Julieta: bom dia
12/01/2023 08:05 - Romeu: bom dia! vamos viajar pra Floripa?
12/01/2023 08:06 - Julieta: bora
12/01/2023 20:00 - Romeu: comprei as passagens
13/01/2023 09:00 - Julieta: <Mídia oculta>
";

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wr-storage-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn import(dir: &Path, chat: &str) -> Result<(Db, ImportSummary)> {
    let txt = dir.join("chat.txt");
    std::fs::write(&txt, chat).unwrap();
    let db_path = dir.join("chat.db");
    let mut phases = Vec::new();
    let summary = import_new(
        &db_path,
        &core_parser::Source::open(&txt)?,
        &ImportOptions::default(),
        &mut |p| phases.push(p.phase),
        &AtomicBool::new(false),
    )?;
    assert_eq!(phases.first(), Some(&ImportPhase::Detect));
    assert!(!db_path.with_extension("db.partial").exists());
    Ok((Db::open(&db_path)?, summary))
}

#[test]
fn period_ignores_system_messages() {
    let dir = tmp("period");
    let chat = format!(
        "01/01/2023 10:00 - As mensagens são protegidas com a criptografia de ponta a ponta.
{CHAT}"
    );
    let (db, s) = import(&dir, &chat).unwrap();
    let ts = |d: &str| {
        chrono::NaiveDateTime::parse_from_str(d, "%d/%m/%Y %H:%M")
            .unwrap()
            .and_utc()
            .timestamp()
    };
    assert_eq!(
        (s.first_ts, s.last_ts),
        (ts("12/01/2023 08:00"), ts("13/01/2023 09:00"))
    );

    // Bancos antigos: a migração v3 recalcula o período do resumo.
    db.conn()
        .execute_batch(
            "UPDATE meta SET value = json_set(value, '$.firstTs', 0) WHERE key = 'summary';
             PRAGMA user_version = 2;",
        )
        .unwrap();
    drop(db);
    let db = Db::open(dir.join("chat.db")).unwrap();
    assert_eq!(db.summary().unwrap().first_ts, ts("12/01/2023 08:00"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn import_and_query() {
    let dir = tmp("basic");
    let (mut db, s) = import(&dir, CHAT).unwrap();
    assert_eq!(s.message_count, 5);
    assert_eq!(s.authors, vec!["Julieta", "Romeu"]);
    // 08:06 → 20:00 passa de 6h: nova sessão; 20:00 → 09:00 também.
    assert_eq!(s.session_count, 3);
    assert_eq!(db.summary().unwrap().message_count, 5);

    let page = db.messages_from(2, 2).unwrap();
    assert_eq!(page.iter().map(|m| m.id).collect::<Vec<_>>(), vec![2, 3]);
    assert_eq!(page[0].session_id, 1);
    assert_eq!(db.messages_from(4, 1).unwrap()[0].session_id, 2);

    let hits = db.search("floripa", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, 2);
    // Prefixo e acentos.
    assert_eq!(db.search("passag", 10).unwrap().len(), 1);
    assert!(db.search("\"", 10).is_ok());
    let any = db.search_any(&["viajar".into(), "passagens".into()], 10).unwrap();
    assert_eq!(any.iter().map(|m| m.id).collect::<Vec<_>>().len(), 2);
    assert!(db.search_any(&[], 10).unwrap().is_empty());

    let ts = chrono::NaiveDate::from_ymd_opt(2023, 1, 13)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    assert_eq!(db.first_id_at_or_after(ts.and_utc().timestamp()).unwrap(), Some(5));

    assert_eq!(db.rebuild_sessions(24 * 3600).unwrap(), 1);
    assert_eq!(db.summary().unwrap().session_count, 1);
    assert_eq!(db.messages_from(5, 1).unwrap()[0].session_id, 1);

    db.cache_set("x", &vec![1, 2, 3]).unwrap();
    assert_eq!(db.cache_get::<Vec<i32>>("x").unwrap(), Some(vec![1, 2, 3]));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn rejects_groups() {
    let dir = tmp("group");
    let chat = format!("{CHAT}13/01/2023 09:01 - Carla: oi\n");
    assert!(matches!(import(&dir, &chat), Err(StorageError::GroupNotSupported(a)) if a.len() == 3));
    assert!(!dir.join("chat.db").exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn cancelled_import_leaves_nothing() {
    let dir = tmp("cancel");
    let txt = dir.join("chat.txt");
    std::fs::write(&txt, CHAT).unwrap();
    let db_path = dir.join("chat.db");
    let r = import_new(
        &db_path,
        &core_parser::Source::open(&txt).unwrap(),
        &ImportOptions::default(),
        &mut |_| {},
        &AtomicBool::new(true),
    );
    assert!(matches!(r, Err(StorageError::Cancelled)));
    assert!(!db_path.exists());
    assert!(!db_path.with_extension("db.partial").exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn migrates_v1_database() {
    let dir = tmp("migrate");
    let (db, _) = import(&dir, CHAT).unwrap();
    // Simula um banco criado antes da fase 4.
    db.conn()
        .execute_batch("DROP TABLE media_thumbs; PRAGMA user_version = 1;")
        .unwrap();
    drop(db);
    let mut db = Db::open(dir.join("chat.db")).unwrap();
    let v: i32 = db
        .conn()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(v, schema::VERSION);
    let row = MediaRow {
        file: "STK-1.webp".into(),
        sha256: Some("ab".into()),
        phash: Some("00ff".into()),
        duration_ms: None,
    };
    db.insert_media(std::slice::from_ref(&row), &[("ab".into(), vec![1, 2, 3])])
        .unwrap();
    assert_eq!(db.sticker_thumb("STK-1.webp").unwrap(), Some(vec![1, 2, 3]));
    assert_eq!(db.media_map().unwrap()["STK-1.webp"], row);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn chunks_keep_vectors_and_resume() {
    let dir = tmp("chunks");
    let (mut db, _) = import(&dir, CHAT).unwrap();
    db.replace_chunks(&[(1, 3), (3, 4), (5, 5)]).unwrap();
    assert_eq!(db.chunk_counts().unwrap(), (3, 0));
    let pending = db.pending_chunks(2).unwrap();
    assert_eq!(
        pending.iter().map(|c| (c.start_id, c.end_id)).collect::<Vec<_>>(),
        [(1, 3), (3, 4)]
    );

    db.set_chunk_embeddings(&[(pending[0].id, vec![0.5, -1.25])]).unwrap();
    assert_eq!(db.chunk_counts().unwrap(), (3, 1));
    // Retoma pelos que faltam.
    assert_eq!(db.pending_chunks(10).unwrap()[0].start_id, 3);
    let mut seen = Vec::new();
    db.for_each_chunk_vector(|c, v| seen.push((c.start_id, v.to_vec())))
        .unwrap();
    assert_eq!(seen, [(1, vec![0.5, -1.25])]);

    // Trocar os trechos apaga os vetores antigos.
    db.replace_chunks(&[(1, 5)]).unwrap();
    assert_eq!(db.chunk_counts().unwrap(), (1, 0));
    drop(db);
    std::fs::remove_dir_all(dir).ok();
}
