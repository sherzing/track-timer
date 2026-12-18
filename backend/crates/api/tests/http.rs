//! HTTP surface: auth required, login, upload, list (contract api.md).
mod common;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::*;
use http_body_util::BodyExt;
use pipeline::synth::Scenario;
use tower::ServiceExt;

#[tokio::test]
async fn auth_upload_and_list() {
    let (_d, app) = app().await;
    app.set_password("correct horse").await.unwrap();
    let router = api::http::router(
        api::http::Ctx {
            app: app.clone(),
            cookie_secure: false,
        },
        None,
    );
    let get = |uri: &str, cookie: Option<&str>| {
        let mut b = Request::get(uri);
        if let Some(c) = cookie {
            b = b.header(header::COOKIE, c);
        }
        b.body(Body::empty()).unwrap()
    };
    assert_eq!(
        router
            .clone()
            .oneshot(get("/api/rides", None))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        router
            .clone()
            .oneshot(get("/api/health", None))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let login = |pw: &str| {
        Request::post("/api/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!("{{\"password\":\"{pw}\"}}")))
            .unwrap()
    };
    assert_eq!(
        router
            .clone()
            .oneshot(login("nope"))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let ok = router
        .clone()
        .oneshot(login("correct horse"))
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::NO_CONTENT);
    let set = ok
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set.contains("HttpOnly"));
    let cookie = set.split(';').next().unwrap().to_string();
    // multipart upload of two files, one broken
    let b = "XBOUNDARYX";
    let mut body = Vec::new();
    for (name, bytes) in [
        ("a.fit", fit(&Scenario::mx(vec![3], 1), 2.5, 1, START)),
        ("bad.fit", b"broken".to_vec()),
    ] {
        body.extend(format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
        body.extend(bytes);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{b}--\r\n").as_bytes());
    let up = Request::post("/api/uploads")
        .header(header::COOKIE, &cookie)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={b}"),
        )
        .body(Body::from(body))
        .unwrap();
    let res = router.clone().oneshot(up).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let v: serde_json::Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(v[0]["status"], "imported");
    assert_eq!(v[1]["status"], "error");
    let list = router
        .clone()
        .oneshot(get("/api/rides", Some(&cookie)))
        .await
        .unwrap();
    let v: serde_json::Value =
        serde_json::from_slice(&list.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 1);
    let id = v[0]["id"].as_i64().unwrap();
    let det = router
        .clone()
        .oneshot(get(&format!("/api/rides/{id}"), Some(&cookie)))
        .await
        .unwrap();
    let v: serde_json::Value =
        serde_json::from_slice(&det.into_body().collect().await.unwrap().to_bytes()).unwrap();
    for k in [
        "laps",
        "motos",
        "best_lap",
        "theoretical_best_s",
        "confidence",
        "zone",
        "gate",
        "points",
        "riders",
        "needs_confirm",
        "track",
    ] {
        assert!(v.get(k).is_some(), "missing {k}");
    }
    assert_eq!(v["points"][0].as_array().unwrap().len(), 4);
    let missing = router
        .clone()
        .oneshot(get("/api/rides/999", Some(&cookie)))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

/// After a deploy, a plain reload must load the new app: browsers may not reuse a cached copy
/// of the web files without asking the server first.
#[tokio::test]
async fn web_files_are_revalidated_on_every_load() {
    let (_d, app) = app().await;
    let web = tempfile::tempdir().unwrap();
    std::fs::write(web.path().join("index.html"), "<html></html>").unwrap();
    std::fs::write(web.path().join("main.dart.js"), "// app").unwrap();
    let router = api::http::router(
        api::http::Ctx {
            app,
            cookie_secure: false,
        },
        Some(web.path().to_path_buf()),
    );
    for uri in ["/", "/main.dart.js", "/rides/7"] {
        let res = router
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{uri}");
        assert_eq!(
            res.headers()
                .get(header::CACHE_CONTROL)
                .map(|v| v.to_str().unwrap()),
            Some("no-cache"),
            "{uri}"
        );
    }
}
