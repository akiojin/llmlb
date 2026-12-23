//! テスト中のログの捕捉

#![allow(dead_code)]

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

/// テスト中に出力されたログを溜めるバッファ
#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

thread_local! {
    /// このスレッドで捕捉中のログの出力先（捕捉していなければ `None`）
    static THREAD_LOGS: RefCell<Option<LogBuffer>> = const { RefCell::new(None) };
}

/// ログを、出力したスレッドが捕捉中のバッファへ書き込む writer
struct ThreadLogWriter;

impl std::io::Write for ThreadLogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        THREAD_LOGS.with(|logs| {
            if let Some(buffer) = logs.borrow().as_ref() {
                buffer.0.lock().unwrap().extend_from_slice(buf);
            }
        });
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for ThreadLogWriter {
    type Writer = ThreadLogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        ThreadLogWriter
    }
}

/// 現在のスレッドのログの捕捉（破棄すると捕捉をやめる）
pub struct LogCapture {
    buffer: LogBuffer,
}

impl LogCapture {
    /// これまでに出力されたログ
    pub fn contents(&self) -> String {
        String::from_utf8_lossy(&self.buffer.0.lock().unwrap()).into_owned()
    }
}

impl Drop for LogCapture {
    fn drop(&mut self) {
        THREAD_LOGS.with(|logs| *logs.borrow_mut() = None);
    }
}

/// 現在のスレッドが出力するログを捕捉する
///
/// subscriber はプロセス全体に 1 つだけ置き、出力先だけをスレッドごとに分ける。
/// スレッドローカルな subscriber（`set_default`）は使わない: tracing は callsite の
/// 有効／無効をキャッシュするため、subscriber を持たない別スレッドのテストが同じ
/// ログ出力箇所を先に通ると無効として記録され、捕捉側でもログが出なくなる。
pub fn capture_logs() -> LogCapture {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let subscriber = tracing_subscriber::fmt()
            .with_writer(ThreadLogWriter)
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(subscriber)
            .expect("no other global subscriber may be installed in this test binary");
    });

    let buffer = LogBuffer::default();
    THREAD_LOGS.with(|logs| *logs.borrow_mut() = Some(buffer.clone()));
    LogCapture { buffer }
}
