#!/usr/bin/env bats

# audit-separation（AUD-001 FR-012・AC-012 / Issue #1031）の判定と配線のテスト
# 無期限の監査記録を、使用履歴・出力・集計から直接にも間接にも読ませない。
# 参照先を読み取れない SQL は合格にしない。

setup() {
    REPO_ROOT="$BATS_TEST_DIRNAME/../.."
    SCRIPT="$REPO_ROOT/scripts/checks/check-audit-separation.mjs"
    export SRC_DIR="$BATS_TEST_TMPDIR/src"
    export MIGRATIONS_DIR="$BATS_TEST_TMPDIR/migrations"
    export RULES="$BATS_TEST_TMPDIR/rules.json"
    mkdir -p "$SRC_DIR/db" "$SRC_DIR/api" "$MIGRATIONS_DIR"
    cat > "$MIGRATIONS_DIR/1.sql" <<'EOF'
CREATE TABLE audit_entries (id INTEGER, actor TEXT);
CREATE TABLE events (id INTEGER);
CREATE TABLE history (id INTEGER, model TEXT);
EOF
    cat > "$SRC_DIR/db/audit.rs" <<'EOF'
pub struct AuditStore;
impl AuditStore {
    pub fn count(&self) { sqlx::query("SELECT count(*) FROM audit_entries"); }
}
pub fn actors() { sqlx::query("SELECT actor FROM audit_entries"); }
EOF
    cat > "$SRC_DIR/db/events.rs" <<'EOF'
pub fn record() { sqlx::query("INSERT INTO events VALUES (?)"); }
EOF
    cat > "$SRC_DIR/api/history.rs" <<'EOF'
// audit_entries はここでは読まない
pub fn report(count: usize) { sqlx::query("SELECT model FROM history"); }
#[cfg(test)]
mod tests {
    fn seed() { sqlx::query("SELECT * FROM audit_entries"); }
}
EOF
    cat > "$RULES" <<'EOF'
{
  "version": 1,
  "tables": ["audit_entries", "events"],
  "types": ["AuditStore"],
  "readers": [{ "file": "db/audit.rs", "reason": "実装" }],
  "writers": [{ "file": "db/events.rs", "tables": ["events"], "reason": "記録" }],
  "callers": [],
  "boundaries": [],
  "dynamic_sql": []
}
EOF
}

# 使用履歴のファイルに 1 行足して検査する
with_history() {
    printf '%s\n' "$@" >> "$SRC_DIR/api/history.rs"
    run node "$SCRIPT"
}

rejected() {
    echo "$output"
    [ "$status" -eq 1 ]
    [[ "$output" == *"$1"* ]]
}

@test "監査を読まない構成は合格する" {
    run node "$SCRIPT"
    echo "$output"
    [ "$status" -eq 0 ]
}

@test "使用履歴からの直接の参照と結合を検出する" {
    with_history 'fn a() { sqlx::query("SELECT h.id FROM history h JOIN audit_entries a ON a.id = h.id"); }'
    rejected "api/history.rs:7: 監査専用の audit_entries"
}

@test "監査を読む関数の呼出しを検出する" {
    with_history 'fn a() { crate::db::audit::actors(); }'
    rejected "actors を参照しています"
}

@test "別ファイルを挟んだ何段もの間接呼出しを検出する" {
    echo 'pub fn first() { crate::db::audit::actors(); }' > "$SRC_DIR/db/first.rs"
    echo 'use super::first::first; pub fn second() { first(); }' > "$SRC_DIR/db/second.rs"
    with_history 'use crate::db::second::second;' 'fn a() { second(); }'
    rejected "api/history.rs:8: 監査を読む関数（db/second.rs） second"
}

@test "監査を読む型を包んだ型の利用を検出する" {
    cat > "$SRC_DIR/db/wrapper.rs" <<'EOF'
pub struct Totals { inner: super::audit::AuditStore }
impl Totals { pub fn read(&self, store: &super::audit::AuditStore) { store.count(); } }
EOF
    with_history 'fn a(totals: &crate::db::wrapper::Totals) { totals.read(x); }'
    rejected "api/history.rs:7: 監査を読む read を持つ Totals"
}

@test "監査を読むビューを、名前を変えた経由も含めて検出する" {
    echo 'CREATE VIEW v1 AS SELECT id FROM audit_entries; CREATE VIEW v2 AS SELECT id FROM v1;' > "$MIGRATIONS_DIR/2.sql"
    with_history 'fn a() { sqlx::query("SELECT id FROM v2"); }'
    rejected "ビュー v1"
    rejected "ビュー v2"
    rejected "監査専用の v2 を参照しています"
}

@test "使用履歴のトリガーからの参照を検出する" {
    echo 'CREATE TRIGGER t AFTER INSERT ON history BEGIN INSERT INTO history SELECT id, actor FROM audit_entries; END;' > "$MIGRATIONS_DIR/2.sql"
    run node "$SCRIPT"
    rejected "history のトリガー t"
}

@test "分割した表名を検出する" {
    with_history 'fn a() { sqlx::query(concat!("SELECT id FROM audit", "_entries")); }'
    rejected "concat!"
}

@test "実行時に連結した表名を検出する" {
    with_history 'fn a() { let s = "SELECT id FROM audit_".to_string() + "entries"; sqlx::query(&s); }'
    rejected "SQL の表名を読み取れません"
}

@test "エスケープで隠した表名を検出する" {
    with_history 'fn a() { sqlx::query("SELECT id FROM audit\u{5f}entries"); }'
    rejected "監査専用の audit_entries"
}

@test "差し込んだ表名は、関数を登録しても合格にしない" {
    sed -i.bak 's|"dynamic_sql": \[\]|"dynamic_sql": [{"file":"api/history.rs","function":"a","reason":"確認済み"}]|' "$RULES"
    with_history 'fn a(t: &str) { sqlx::query(&format!("SELECT id FROM {t}")); }'
    rejected "SQL の表名を読み取れません"
}

@test "参照先が不明な SQL は、登録するまで合格にしない" {
    with_history 'fn a(sql: &str) { sqlx::query_as::<_, Vec<(i64, String)>>(sql); }'
    rejected "実行時に組み立てた SQL です（関数 a）"
    sed -i.bak 's|"dynamic_sql": \[\]|"dynamic_sql": [{"file":"api/history.rs","function":"a","reason":"確認済み"}]|' "$RULES"
    run node "$SCRIPT"
    echo "$output"
    [ "$status" -eq 0 ]
}

@test "書込みだけを許可したファイルでの読出しを検出する" {
    echo 'fn b() { sqlx::query("SELECT id FROM events"); }' >> "$SRC_DIR/db/events.rs"
    run node "$SCRIPT"
    rejected "db/events.rs:2: 監査専用の events"
}

@test "使われていない許可を検出する" {
    rm "$SRC_DIR/db/events.rs"
    run node "$SCRIPT"
    rejected "使われていない許可です: writer db/events.rs events"
}

@test "検査対象や規則が無ければ合格にしない" {
    RULES="$BATS_TEST_TMPDIR/none.json" run node "$SCRIPT"
    [ "$status" -eq 2 ]
    rm "$MIGRATIONS_DIR/1.sql"
    run node "$SCRIPT"
    [ "$status" -eq 2 ]
}

@test "製品のコードが合格し、quality-checks と必須チェックで実行される" {
    cd "$REPO_ROOT"
    run env -u SRC_DIR -u MIGRATIONS_DIR -u RULES node "$SCRIPT"
    echo "$output"
    [ "$status" -eq 0 ]
    grep -Eq '^quality-checks:.* audit-separation( |$)' Makefile
    grep -q 'run: make audit-separation' .github/workflows/lint.yml
    grep -q "'scripts/checks/audit-separation.json'" .github/workflows/lint.yml
}
