//! ログファイル読み取りユーティリティ
//!
//! `tracing_subscriber` のJSONライン形式ログを解析し、直近のエントリを取得する。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, ErrorKind, Read, Seek, SeekFrom},
    path::Path,
};

/// 末尾から 1 回に読む量
const TAIL_BLOCK_BYTES: u64 = 64 * 1024;

/// 構造化ログエントリ
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogEntry {
    /// タイムスタンプ（UTC）
    pub timestamp: Option<String>,
    /// ログレベル (INFO, WARN, ERROR, ...)
    pub level: Option<String>,
    /// ログターゲット（モジュールパス）
    pub target: Option<String>,
    /// メッセージ本文
    pub message: Option<String>,
    /// 任意の追加フィールド
    #[serde(default)]
    pub fields: Map<String, Value>,
    /// ソースファイル名
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// ソース行番号
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
}

/// JSONライン形式のログファイルから最新エントリを取得する
pub fn tail_json_logs(path: &Path, limit: usize) -> io::Result<Vec<LogEntry>> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };

    tail_json_entries(file, limit)
}

/// 末尾から一定量ずつさかのぼって読み、最新 `limit` 件を古い順に返す。
///
/// 必要な件数がそろった時点で止めるため、ファイル全体は読まない。
fn tail_json_entries<R: Read + Seek>(mut reader: R, limit: usize) -> io::Result<Vec<LogEntry>> {
    let mut position = reader.seek(SeekFrom::End(0))?;
    let mut entries = VecDeque::with_capacity(limit);
    // まだ行頭が見つかっていない、読み取り済み範囲の先頭側の断片
    let mut partial: Vec<u8> = Vec::new();

    while position > 0 && entries.len() < limit {
        let size = position.min(TAIL_BLOCK_BYTES);
        position -= size;
        reader.seek(SeekFrom::Start(position))?;

        let mut block = Vec::with_capacity(size as usize + partial.len());
        reader.by_ref().take(size).read_to_end(&mut block)?;
        block.append(&mut partial);

        // 改行で区切れた行だけを後ろから解析する。行の区切りはバイト単位で探すので、
        // 複数バイト文字が読み取り範囲の境目にかかっても壊れない
        while entries.len() < limit {
            let Some(newline) = block.iter().rposition(|&byte| byte == b'\n') else {
                break;
            };
            if let Some(entry) = parse_log_line(&block[newline + 1..]) {
                entries.push_front(entry);
            }
            block.truncate(newline);
        }
        partial = block;
    }

    // ファイルの先頭まで読んだときは、残りが 1 行目になる
    if position == 0 && entries.len() < limit {
        if let Some(entry) = parse_log_line(&partial) {
            entries.push_front(entry);
        }
    }

    Ok(entries.into())
}

fn parse_log_line(line: &[u8]) -> Option<LogEntry> {
    let value: Value = serde_json::from_slice(line).ok()?;

    let timestamp = value
        .get("timestamp")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let level = value
        .get("level")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let target = value
        .get("target")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let file = value
        .get("file")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let line_no = value.get("line").and_then(|v| v.as_u64());

    let mut fields = value
        .get("fields")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let message = fields
        .remove("message")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .or_else(|| {
            value
                .get("message")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });

    Some(LogEntry {
        timestamp,
        level,
        target,
        message,
        fields,
        file,
        line: line_no,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::{Cursor, Write};
    use tempfile::tempdir;

    /// 読み取ったバイト数を数えるリーダー
    struct CountingReader {
        inner: Cursor<Vec<u8>>,
        bytes_read: usize,
    }

    impl CountingReader {
        fn new(data: impl Into<Vec<u8>>) -> Self {
            Self {
                inner: Cursor::new(data.into()),
                bytes_read: 0,
            }
        }
    }

    impl Read for CountingReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.bytes_read += n;
            Ok(n)
        }
    }

    impl Seek for CountingReader {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }

    fn log_line(message: &str) -> String {
        format!(r#"{{"level":"INFO","fields":{{"message":"{message}"}}}}"#)
    }

    fn messages(entries: &[LogEntry]) -> Vec<&str> {
        entries
            .iter()
            .map(|entry| entry.message.as_deref().unwrap())
            .collect()
    }

    // Issue #1068: 大きなファイルでも、末尾の必要な分だけを読むこと
    #[test]
    fn tail_reads_only_the_end_of_a_large_file() {
        let data: String = (0..100_000)
            .map(|i| log_line(&format!("entry {i}")) + "\n")
            .collect();
        let total = data.len();
        let mut reader = CountingReader::new(data);

        let entries = tail_json_entries(&mut reader, 200).unwrap();

        let expected: Vec<String> = (99_800..100_000).map(|i| format!("entry {i}")).collect();
        assert_eq!(messages(&entries), expected);
        assert!(
            reader.bytes_read * 10 < total,
            "{total} バイト中 {} バイトを読んでいる",
            reader.bytes_read
        );
    }

    // Issue #1068: 末尾に不正な行が続いても、有効な行が件数分そろうまでさかのぼること
    #[test]
    fn tail_looks_past_invalid_lines_to_fill_the_limit() {
        let mut data = format!("{}\n{}\n", log_line("first"), log_line("second"));
        data.push_str(&"not-json\n".repeat(50_000));
        data.push_str(&log_line("last"));

        let entries = tail_json_entries(CountingReader::new(data), 2).unwrap();

        assert_eq!(messages(&entries), ["second", "last"]);
    }

    // Issue #1068: 読み取り単位より長い行や、単位の境目にかかる複数バイト文字が壊れないこと
    #[test]
    fn tail_keeps_lines_longer_than_a_read_block() {
        let long = "長い本文".repeat(50_000);
        let data = format!(
            "{}\n{}\r\n{}\n",
            log_line("前の行"),
            log_line(&long),
            log_line("次の行")
        );

        let entries = tail_json_entries(CountingReader::new(data), 10).unwrap();

        assert_eq!(messages(&entries), ["前の行", long.as_str(), "次の行"]);
    }

    // Issue #1068: 壊れた文字コードの行は読み飛ばし、他の行は返すこと
    #[test]
    fn tail_skips_lines_with_invalid_utf8() {
        let mut data = log_line("before").into_bytes();
        data.extend_from_slice(b"\n\xff\xfe\n");
        data.extend_from_slice(log_line("after").as_bytes());

        let entries = tail_json_entries(CountingReader::new(data), 10).unwrap();

        assert_eq!(messages(&entries), ["before", "after"]);
    }

    #[test]
    fn tail_returns_latest_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("logs.jsonl");
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();

        writeln!(
            file,
            r#"{{"timestamp":"2025-11-14T00:00:00Z","level":"INFO","target":"app","fields":{{"message":"first","runtime_id":"a"}}}}"#
        )
        .unwrap();
        writeln!(
            file,
            r#"{{"timestamp":"2025-11-14T00:01:00Z","level":"ERROR","target":"app","fields":{{"message":"second"}},"file":"main.rs","line":42}}"#
        )
        .unwrap();

        let entries = tail_json_logs(&path, 5).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].message.as_deref(), Some("first"));
        assert_eq!(entries[1].message.as_deref(), Some("second"));
        assert_eq!(entries[1].file.as_deref(), Some("main.rs"));
        assert_eq!(entries[1].line, Some(42));
        assert_eq!(
            entries[0].fields.get("runtime_id").and_then(|v| v.as_str()),
            Some("a")
        );
    }

    #[test]
    fn tail_skips_invalid_lines() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("logs.jsonl");
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();

        writeln!(file, "not-json").unwrap();
        writeln!(
            file,
            r#"{{"timestamp":"2025-11-14T00:02:00Z","level":"INFO","fields":{{"message":"valid"}}}}"#
        )
        .unwrap();

        let entries = tail_json_logs(&path, 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].message.as_deref(), Some("valid"));
    }

    #[test]
    fn tail_handles_missing_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing.jsonl");
        let entries = tail_json_logs(&path, 10).unwrap();
        assert!(entries.is_empty());
    }
}
