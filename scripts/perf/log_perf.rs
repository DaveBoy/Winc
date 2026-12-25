//! 日志搜索对照用例；只由脚本临时安装到 winc-editor/examples，不改生产代码。
#![allow(clippy::disallowed_methods)]

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use winc_core::Lines;
use winc_editor::{Document, DocumentId, MAX_RESULTS, ProjectSearch, Query};

fn samples(root: &Path, mib: usize) -> io::Result<()> {
    fs::create_dir(root)?;
    for dir in ["large", "small", "dense", "long", "encoding"] {
        fs::create_dir_all(root.join(dir))?;
    }
    let line = format!(
        "{:<126}\r\n",
        "12-25 12:00:00.000 123 456 I worker: status=ok"
    );
    let mut block = line.repeat(8192).into_bytes();
    block[1_048_576 - 128..1_048_576 - 120].copy_from_slice(b"HIT-2026");
    let mut file = BufWriter::new(File::create(root.join("large/events.log"))?);
    for _ in 0..mib {
        file.write_all(&block)?;
    }
    file.flush()?;
    for i in 0..32 {
        let dir = root.join(format!("small/group{i}"));
        fs::create_dir(&dir)?;
        for j in 0..128 {
            let mut f = File::create(dir.join(format!("part{j}.log")))?;
            f.write_all(&block[..4096 - 128])?;
            f.write_all(&block[1_048_576 - 128..])?;
        }
    }
    fs::write(
        root.join("dense/events.log"),
        "ERROR timeout\n".repeat(30_000),
    )?;
    fs::write(
        root.join("long/data.log"),
        format!("{{\"data\":\"{}HIT-2026\"}}\n", "x".repeat(262_144)).repeat(32),
    )?;
    let text = "异常：连接超时\r\n".repeat(128);
    fs::write(root.join("encoding/utf8.log"), &text)?;
    let mut utf16 = vec![255, 254];
    for c in text.encode_utf16() {
        utf16.extend(c.to_le_bytes());
    }
    fs::write(root.join("encoding/utf16.log"), utf16)?;
    let (gbk, _, _) = encoding_rs::GBK.encode(&text);
    fs::write(root.join("encoding/gbk.log"), gbk.as_ref())?;
    Ok(())
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
fn measure(root: &Path, name: &str, mib: usize) {
    let (folder, needle, expected) = match name {
        "large" => ("large", "HIT-2026", mib),
        "small" => ("small", "HIT-2026", 4096),
        "long" => ("long", "HIT-2026", 32),
        "dense" => ("dense", "ERROR", 20_000),
        "encoding" => ("encoding", "连接超时", 384),
        "zero" | "stop" => ("large", "MISSING-2026", 0),
        "regex" => ("large", r"HIT-\d{4}", mib),
        _ => panic!("未知场景：{name}"),
    };
    assert_eq!(MAX_RESULTS, 20_000);
    let query = Query {
        text: needle.into(),
        regex: name == "regex",
        case_sensitive: true,
        include_ignored: true,
        ..Query::default()
    };
    let mut engine = ProjectSearch::default();
    let (tx, rx) = mpsc::channel();
    let root = root.join(folder);
    let start = Instant::now();
    engine.start(&root, &query, vec![], move || {
        let _ = tx.send(());
    });
    let mut first = None;
    let mut stop_requested = None;
    let mut scanned = 0;
    assert!(engine.error().is_none(), "{:?}", engine.error());
    while engine.is_running() {
        let stopping = name == "stop" && stop_requested.is_none();
        let delay = if stopping {
            Duration::from_millis(8).saturating_sub(start.elapsed())
        } else {
            Duration::from_secs(120)
        };
        let ready = rx.recv_timeout(delay).is_ok();
        if stopping && !ready {
            stop_requested = Some(Instant::now());
            engine.stop();
        } else {
            assert!(ready, "搜索唤醒超时");
        }
        scanned = scanned.max(engine.scanned());
        engine.poll();
        if engine.total() > 0 && first.is_none() {
            first = Some(ms(start));
        }
    }
    let total = engine.total();
    let truncated = engine.is_truncated();
    let elapsed = ms(start);
    let stop = stop_requested.map(ms);
    assert_eq!(stop.is_some(), name == "stop");
    assert!(!engine.remote_failed() && !engine.gave_up());
    let mut load = 0.0;
    let mut locate = 0.0;
    let opened = matches!(name, "long" | "large" | "encoding");
    if opened {
        for (i, f) in engine.results.iter().enumerate() {
            if let Some(hit) = f.matches.last() {
                let t = Instant::now();
                let doc = Document::open_any(DocumentId(i as u64 + 1), f.path.clone());
                let content = doc.text();
                std::hint::black_box(content.line_prefix(0, 256));
                load += ms(t);
                let t = Instant::now();
                let pos = content.line_start(hit.line);
                let found = content.substring(pos + hit.cols.start, pos + hit.cols.end);
                assert_eq!(found, needle);
                locate += ms(t);
            }
        }
    }
    assert_eq!(total, expected, "{name}");
    assert_eq!(
        truncated,
        matches!(name, "stop" | "dense"),
        "{name} truncated"
    );
    let fmt = |n: Option<f64>| n.map_or_else(String::new, |v| format!("{v:.6}"));
    println!(
        "{name},{scanned},{total},{truncated},{},{elapsed:.6},{},{},{}",
        fmt(first),
        fmt(stop),
        fmt(opened.then_some(load)),
        fmt(opened.then_some(locate))
    );
    io::stdout().flush().unwrap();
    let mut byte = [0];
    let _ = io::stdin().read(&mut byte);
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let root = Path::new(&a[1]);
    let mib = a[3].parse().unwrap();
    if a[2] == "generate" {
        samples(root, mib).unwrap();
    } else {
        measure(root, &a[2], mib);
    }
}
