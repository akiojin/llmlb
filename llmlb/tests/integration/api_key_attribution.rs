//! Issue #1031, work order unit 6: attribution under races, in usage records and
//! in the unlimited audit record.

use crate::support::api_keys::{eventually, World, KEYS};
use chrono::{Duration, Utc};
use llmlb::{
    audit::types::{ActorType, AuditLogEntry, AuditLogFilter},
    db::audit_log::{create_archive_pool, AuditLogStorage},
};
use serde_json::{json, Value};
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, ResponseTemplate,
};

const STREAM: &str = concat!(
    "data: {\"id\":\"1\",\"object\":\"chat.completion.chunk\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hi\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"1\",\"object\":\"chat.completion.chunk\",\"model\":\"m\",\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":4,\"total_tokens\":7}}\n\n",
    "data: [DONE]\n\n",
);

/// ①: whichever commits first, no key is left usable without its membership.
#[tokio::test]
async fn issue_races_with_the_end_of_membership() {
    let w = World::new().await;
    for round in 0..6 {
        if round > 0 {
            w.join(&w.a, &w.y, "member").await;
        }
        let member = format!("/api/organizations/{}/members/{}", w.a, w.y.id);
        let (issued, removed) = tokio::join!(
            w.call(&w.x.jwt, "POST", KEYS, w.request("shared", &w.a)),
            w.call(&w.root.jwt, "DELETE", &member, Value::Null)
        );
        assert_eq!(removed.0, 204);
        assert!(matches!(issued.0, 201 | 400), "{}", issued.0);
        if issued.0 == 201 {
            assert!(!w.infers(issued.1["key"].as_str().unwrap()).await);
        }
        assert_eq!(
            w.count("SELECT count(*) FROM api_keys WHERE revoked_at IS NULL")
                .await,
            0
        );
    }
}

/// ⑦: usage accepted for A stays with A whatever happens before it completes.
/// Token counts of a streamed chat are not part of its history record.
#[tokio::test]
async fn usage_stays_with_the_accepted_organization() {
    for (change, stream) in ["none", "remove", "delete", "archive"]
        .into_iter()
        .flat_map(|change| [(change, false), (change, true)])
    {
        let forwarded = std::sync::Arc::new(tokio::sync::Notify::new());
        let answer = ResponseTemplate::new(200).set_delay(std::time::Duration::from_millis(700));
        let answer = if stream {
            answer.set_body_raw(STREAM, "text/event-stream")
        } else {
            answer.set_body_json(json!({
                "id":"1","object":"chat.completion","model":"m",
                "choices":[{"index":0,"message":{"role":"assistant","content":"hi"},
                            "finish_reason":"stop"}],
                "usage":{"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}
            }))
        };
        let w = World::new().await;
        let upstream = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"object":"list","data":[{"id":"m","object":"model"}]})),
            )
            .mount(&upstream)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with({
                let forwarded = forwarded.clone();
                move |_: &wiremock::Request| {
                    forwarded.notify_one();
                    answer.clone()
                }
            })
            .mount(&upstream)
            .await;
        let (status, endpoint) = w
            .call(
                "sk_debug",
                "POST",
                "/api/endpoints",
                json!({"name":"upstream","base_url":upstream.uri()}),
            )
            .await;
        assert_eq!(status, 201);
        for step in ["test", "sync"] {
            let path = format!("/api/endpoints/{}/{step}", endpoint["id"].as_str().unwrap());
            assert_eq!(w.call("sk_debug", "POST", &path, json!({})).await.0, 200);
        }
        let a = w.issue("shared", &w.a).await;
        let b = w.issue("shared", &w.b).await;
        let input =
            json!({"model":"m","stream":stream,"messages":[{"role":"user","content":"hi"}]});
        let accepted = w.call(&a.key, "POST", "/v1/chat/completions", input.clone());
        let meanwhile = async {
            // The request has been accepted and forwarded.
            forwarded.notified().await;
            let member = |org: &str| format!("/api/organizations/{org}/members/{}", w.y.id);
            let steps = match change {
                "remove" => vec![("DELETE", member(&w.a), Value::Null, 204)],
                "delete" => vec![
                    ("DELETE", member(&w.a), Value::Null, 204),
                    ("DELETE", member(&w.b), Value::Null, 204),
                    ("DELETE", format!("/api/users/{}", w.y.id), Value::Null, 204),
                ],
                "archive" => vec![(
                    "POST",
                    format!("/api/organizations/{}/archive", w.a),
                    json!({"name":"East"}),
                    204,
                )],
                _ => vec![],
            };
            for (method, path, input, expected) in steps {
                assert_eq!(
                    w.call(&w.root.jwt, method, &path, input).await.0,
                    expected,
                    "{change}"
                );
            }
        };
        let (response, ()) = tokio::join!(accepted, meanwhile);
        assert_eq!(response.0, 200, "{change}");
        let mut expected = vec![(a.id.clone(), w.a.clone())];
        if change != "delete" {
            assert_eq!(
                w.call(&b.key, "POST", "/v1/chat/completions", input)
                    .await
                    .0,
                200
            );
            expected.push((b.id.clone(), w.b.clone()));
        }
        let rows: Vec<(String, String, String, Option<i64>)> = eventually(
            || async {
                sqlx::query_as(
                    "SELECT api_key_id,organization_id,user_id,total_tokens FROM request_history
                     WHERE api_key_id IS NOT NULL ORDER BY timestamp",
                )
                .fetch_all(&w.pool)
                .await
                .unwrap()
            },
            |rows: &Vec<_>| rows.len() == expected.len(),
        )
        .await;
        assert_eq!(rows.len(), expected.len(), "{change}");
        for (row, (key, organization)) in rows.iter().zip(&expected) {
            assert_eq!((&row.0, &row.1), (key, organization), "{change}");
            assert_eq!(row.2, w.y.id, "{change}");
            assert_eq!(row.3, (!stream).then_some(7), "{change}");
        }
        let totals: Vec<(String, i64)> = sqlx::query_as(
            "SELECT organization_id,count(*) FROM request_history
             WHERE organization_id IS NOT NULL GROUP BY organization_id",
        )
        .fetch_all(&w.pool)
        .await
        .unwrap();
        assert_eq!(totals.len(), expected.len());
        assert!(totals.iter().all(|(_, requests)| *requests == 1));
    }
}

fn access(key: &str, owner: &str, detail: Value, days: i64) -> AuditLogEntry {
    AuditLogEntry {
        id: None,
        timestamp: Utc::now() - Duration::days(days),
        http_method: "POST".into(),
        request_path: "/v1/chat/completions".into(),
        status_code: 200,
        actor_type: ActorType::ApiKey,
        actor_id: Some(key.into()),
        actor_username: None,
        api_key_owner_id: Some(owner.into()),
        client_ip: None,
        duration_ms: Some(1),
        input_tokens: Some(100_000),
        output_tokens: Some(100_000),
        total_tokens: Some(200_000),
        model_name: Some("m".into()),
        endpoint_id: None,
        detail: Some(detail.to_string()),
        batch_id: None,
        is_migrated: false,
    }
}

/// ⑩: IDs recorded for issuer, user and target survive deletion, a new account
/// with the same name, 90 and 365 days, and the move to the archive database.
#[tokio::test]
async fn audit_identities_are_kept_without_limit() {
    let w = World::new().await;
    let key = w.issue("personal", &w.a).await;
    let detail = json!({"api_key_user_id":w.y.id,"organization_id":w.a});
    let storage = AuditLogStorage::new(w.pool.clone());
    storage
        .insert_batch(&[
            access(&key.id, &w.x.id, detail.clone(), 91),
            access(&key.id, &w.x.id, detail.clone(), 366),
        ])
        .await
        .unwrap();
    let events = "SELECT id,occurred_at,actor_id,target_id,after_json FROM management_events
                  WHERE target_id=? ORDER BY id";
    type Event = (i64, String, String, String, String);
    let before: Vec<Event> = sqlx::query_as(events)
        .bind(&key.id)
        .fetch_all(&w.pool)
        .await
        .unwrap();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].2, w.x.id);

    for organization in [&w.a, &w.b] {
        let member = format!("/api/organizations/{organization}/members/{}", w.y.id);
        assert_eq!(
            w.call(&w.root.jwt, "DELETE", &member, Value::Null).await.0,
            204
        );
    }
    for id in [&w.y.id, &w.x.id] {
        let user = format!("/api/users/{id}");
        assert_eq!(
            w.call(&w.root.jwt, "DELETE", &user, Value::Null).await.0,
            204
        );
    }
    for name in [&w.x.name, &w.y.name] {
        let (status, body) = w
            .call(
                &w.root.jwt,
                "POST",
                "/api/users",
                json!({"username":name,"role":"admin"}),
            )
            .await;
        assert_eq!(status, 201);
        assert!(![&w.x.id, &w.y.id].contains(&&body["user"]["id"].as_str().unwrap().to_string()));
    }

    let dir = tempfile::tempdir().unwrap();
    let archive = create_archive_pool(dir.path().join("archive.db").to_str().unwrap())
        .await
        .unwrap();
    storage.archive_old_entries(90, &archive).await.unwrap();
    let mut kept = storage.query(&AuditLogFilter::default()).await.unwrap();
    kept.extend(
        storage
            .query_archive(&AuditLogFilter::default(), &archive)
            .await
            .unwrap(),
    );
    let kept: Vec<_> = kept
        .iter()
        .filter(|entry| entry.actor_id.as_deref() == Some(&key.id))
        .collect();
    assert_eq!(kept.len(), 2);
    for entry in kept {
        assert_eq!(entry.api_key_owner_id.as_deref(), Some(w.x.id.as_str()));
        assert_eq!(
            serde_json::from_str::<Value>(entry.detail.as_ref().unwrap()).unwrap(),
            detail
        );
    }
    let after: Vec<Event> = sqlx::query_as(events)
        .bind(&key.id)
        .fetch_all(&w.pool)
        .await
        .unwrap();
    assert_eq!(after[0], before[0]);
    let issuer: (String, String) =
        sqlx::query_as("SELECT created_by,user_id FROM api_keys WHERE id=?")
            .bind(&key.id)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!(issuer, (w.x.id.clone(), w.y.id.clone()));
}

/// ⑩, AUD-001 AC-012: usage reports give the same answer when every audit-only
/// table is missing, so none of them reads one, directly or indirectly.
#[tokio::test]
async fn usage_reports_never_read_audit_records() {
    let w = World::new().await;
    let key = w.issue("shared", &w.a).await;
    sqlx::query(
        "INSERT INTO request_history(id,timestamp,request_type,model,endpoint_id,endpoint_name,
         endpoint_ip,client_ip,request_body,response_body,duration_ms,status,completed_at,
         input_tokens,output_tokens,total_tokens,api_key_id)
         VALUES(?,?,'Chat','m',?,'e','127.0.0.1','10.0.0.1','{}','{}',5,'success',?,3,4,7,?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(Utc::now().to_rfc3339())
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(Utc::now().to_rfc3339())
    .bind(&key.id)
    .execute(&w.pool)
    .await
    .unwrap();
    AuditLogStorage::new(w.pool.clone())
        .insert_batch(&[access(&key.id, &w.x.id, Value::Null, 0)])
        .await
        .unwrap();
    let paths = [
        "/api/dashboard/overview",
        "/api/dashboard/stats",
        "/api/dashboard/stats/tokens",
        "/api/dashboard/stats/tokens/daily",
        "/api/dashboard/stats/tokens/monthly",
        "/api/dashboard/request-history",
        "/api/dashboard/request-responses",
        "/api/dashboard/request-responses/export",
        "/api/dashboard/model-stats",
        "/api/dashboard/clients",
        "/api/dashboard/clients/timeline",
        "/api/dashboard/clients/models",
        "/api/dashboard/clients/heatmap",
        "/api/dashboard/clients/10.0.0.1/detail",
        "/api/dashboard/clients/10.0.0.1/api-keys",
    ];
    let mut before = Vec::new();
    for path in paths {
        let (status, body) = w.call(&w.root.jwt, "GET", path, Value::Null).await;
        assert_eq!(status, 200, "{path}");
        assert!(
            !body.to_string().contains("200000"),
            "{path} counts audit rows"
        );
        before.push(stable(body));
    }
    let audit: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type='table' AND
         (name IN ('audit_log_entries','audit_batch_hashes','audit_hash_chain_state','audit_log_fts')
          OR name LIKE '%\\_events' ESCAPE '\\')",
    )
    .fetch_all(&w.pool)
    .await
    .unwrap();
    assert_eq!(audit.len(), 6, "{audit:?}");
    for table in &audit {
        assert!(table
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_'));
        sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE {table}")))
            .execute(&w.pool)
            .await
            .unwrap();
    }
    for (path, before) in paths.iter().zip(before) {
        let (status, body) = w.call(&w.root.jwt, "GET", path, Value::Null).await;
        assert_eq!(status, 200, "{path}");
        assert_eq!(stable(body), before, "{path}");
    }
    println!(
        "usage reports checked: {}, audit-only tables referenced: 0 of {}",
        paths.len(),
        audit.len()
    );
}

/// Drop the times at which a report was generated.
fn stable(mut body: Value) -> Value {
    fn clean(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.retain(|key, _| {
                    !matches!(
                        key.as_str(),
                        "generated_at" | "generation_time_ms" | "uptime_seconds"
                    )
                });
                map.values_mut().for_each(clean);
            }
            Value::Array(items) => items.iter_mut().for_each(clean),
            _ => {}
        }
    }
    clean(&mut body);
    body
}
