//! HTTP routes (contract: docs/sdlc/01-core-loop/api.md).
use crate::auth::COOKIE;
use crate::store::{App, UserError};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use pipeline::model::Gate;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;

#[derive(Clone)]
pub struct Ctx {
    pub app: App,
    pub cookie_secure: bool,
}

pub struct ApiError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        ApiError(e.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (code, kind) = match self.0.downcast_ref::<UserError>() {
            Some(UserError::NotFound(_)) => (StatusCode::NOT_FOUND, "not_found"),
            Some(UserError::Invalid(_)) => (StatusCode::BAD_REQUEST, "invalid"),
            None => {
                tracing::error!("{:#}", self.0);
                (StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        };
        (
            code,
            Json(json!({"error": kind, "message": format!("{:#}", self.0)})),
        )
            .into_response()
    }
}

type R<T> = Result<Json<T>, ApiError>;

pub fn router(ctx: Ctx, web_dir: Option<PathBuf>) -> Router {
    let api = Router::new()
        .route("/riders", get(riders).post(create_rider))
        .route("/riders/{id}", axum::routing::patch(update_rider))
        .route("/riders/{id}/history", get(history))
        .route("/settings", get(settings).put(put_settings))
        .route("/uploads", post(upload))
        .route("/rides", get(list_rides))
        .route("/rides/assign", post(assign_rides))
        .route(
            "/rides/{id}",
            get(ride).patch(patch_ride).delete(delete_ride),
        )
        .route("/rides/{id}/assign-laps", post(assign_laps))
        .route("/rides/{id}/confirm-zone", post(confirm_zone))
        .route("/trash", get(trash))
        .route("/trash/{id}/restore", post(restore))
        .route("/trash/empty", post(empty_trash))
        .route("/tracks", get(tracks))
        .route("/tracks/{id}", axum::routing::patch(patch_track))
        .route("/tracks/{id}/gate", put(put_gate))
        .route("/venues/{id}", axum::routing::patch(patch_venue))
        .route("/logout", post(logout))
        .route_layer(middleware::from_fn_with_state(ctx.clone(), require_session))
        .route("/login", post(login))
        .route("/health", get(health))
        .layer(DefaultBodyLimit::max(256 * 1024 * 1024));
    let mut r = Router::new().nest("/api", api).with_state(ctx);
    if let Some(dir) = web_dir {
        let index = dir.join("index.html");
        // no-cache = "ask before reusing": a reload after a deploy gets the new app, and an
        // unchanged file still costs only a 304 (ServeDir answers If-Modified-Since).
        let files = Router::new()
            .fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
            .layer(SetResponseHeaderLayer::overriding(
                axum::http::header::CACHE_CONTROL,
                axum::http::HeaderValue::from_static("no-cache"),
            ));
        r = r.fallback_service(files);
    }
    r
}

async fn require_session(
    State(ctx): State<Ctx>,
    jar: CookieJar,
    req: Request,
    next: Next,
) -> Response {
    if let Some(c) = jar.get(COOKIE)
        && ctx.app.session_valid(c.value()).await.unwrap_or(false)
    {
        return next.run(req).await;
    }
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"error": "unauthorized", "message": "please log in"})),
    )
        .into_response()
}

async fn health(State(ctx): State<Ctx>) -> R<serde_json::Value> {
    let i = ctx.app.last_integrity().await?;
    Ok(Json(
        json!({"ok": true, "integrity": if i.ok { "ok" } else { "problem" }, "integrity_message": i.message, "checked_at": i.checked_at}),
    ))
}

#[derive(Deserialize)]
struct LoginBody {
    password: String,
}

async fn login(
    State(ctx): State<Ctx>,
    jar: CookieJar,
    Json(b): Json<LoginBody>,
) -> Result<Response, ApiError> {
    match ctx.app.login(&b.password).await? {
        Some(token) => {
            let c = Cookie::build((COOKIE, token))
                .path("/")
                .http_only(true)
                .same_site(SameSite::Lax)
                .secure(ctx.cookie_secure)
                .max_age(time_days(90))
                .build();
            Ok((jar.add(c), StatusCode::NO_CONTENT).into_response())
        }
        None => {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await; // slow down guessing
            Ok((
                StatusCode::UNAUTHORIZED,
                Json(json!({"error": "unauthorized", "message": "wrong password"})),
            )
                .into_response())
        }
    }
}

fn time_days(d: i64) -> time::Duration {
    time::Duration::days(d)
}

async fn logout(State(ctx): State<Ctx>, jar: CookieJar) -> Result<Response, ApiError> {
    if let Some(c) = jar.get(COOKIE) {
        ctx.app.logout(c.value()).await?;
    }
    Ok((
        jar.remove(Cookie::build(COOKIE).path("/")),
        StatusCode::NO_CONTENT,
    )
        .into_response())
}

async fn riders(State(ctx): State<Ctx>) -> R<Vec<crate::store::Rider>> {
    Ok(Json(ctx.app.riders().await?))
}

#[derive(Deserialize)]
struct RiderBody {
    name: Option<String>,
    color: Option<String>,
    #[serde(default, with = "serde_with_option")]
    bike: Option<Option<String>>,
}

mod serde_with_option {
    // distinguishes "field missing" (None) from "null" (Some(None))
    use serde::{Deserialize, Deserializer};
    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        d: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Ok(Some(Option::deserialize(d)?))
    }
}

async fn create_rider(State(ctx): State<Ctx>, Json(b): Json<RiderBody>) -> R<crate::store::Rider> {
    Ok(Json(
        ctx.app
            .create_rider(
                b.name.as_deref().unwrap_or(""),
                b.color.as_deref().unwrap_or(""),
                b.bike.flatten(),
            )
            .await?,
    ))
}

async fn update_rider(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(b): Json<RiderBody>,
) -> R<crate::store::Rider> {
    Ok(Json(
        ctx.app.update_rider(id, b.name, b.color, b.bike).await?,
    ))
}

async fn history(State(ctx): State<Ctx>, Path(id): Path<i64>) -> R<crate::store::History> {
    Ok(Json(ctx.app.history(id).await?))
}

async fn settings(State(ctx): State<Ctx>) -> R<crate::store::Settings> {
    Ok(Json(ctx.app.settings().await?))
}

#[derive(Deserialize)]
struct SettingsBody {
    #[serde(default, with = "serde_with_option")]
    watch_wearer_id: Option<Option<i64>>,
    owner_id: Option<i64>,
}

async fn put_settings(
    State(ctx): State<Ctx>,
    Json(b): Json<SettingsBody>,
) -> R<crate::store::Settings> {
    Ok(Json(
        ctx.app
            .update_settings(b.watch_wearer_id, b.owner_id)
            .await?,
    ))
}

async fn upload(State(ctx): State<Ctx>, mut mp: Multipart) -> R<Vec<crate::store::UploadResult>> {
    let mut out = Vec::new();
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| UserError::Invalid(e.to_string()))?
    {
        let name = field.file_name().unwrap_or("upload").to_string();
        let bytes = field
            .bytes()
            .await
            .map_err(|e| UserError::Invalid(e.to_string()))?;
        out.push(ctx.app.import(&bytes, &name).await);
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct RangeQ {
    from: Option<String>,
    to: Option<String>,
}

async fn list_rides(
    State(ctx): State<Ctx>,
    Query(q): Query<RangeQ>,
) -> R<Vec<crate::store::RideSummary>> {
    Ok(Json(
        ctx.app
            .list_rides(q.from.as_deref(), q.to.as_deref(), false)
            .await?,
    ))
}

async fn ride(State(ctx): State<Ctx>, Path(id): Path<i64>) -> R<crate::store::RideDetail> {
    Ok(Json(ctx.app.ride_detail(id).await?))
}

#[derive(Deserialize)]
struct PatchRide {
    activity_type: String,
}

async fn patch_ride(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(b): Json<PatchRide>,
) -> R<crate::store::RideDetail> {
    Ok(Json(ctx.app.set_activity(id, &b.activity_type).await?))
}

async fn delete_ride(State(ctx): State<Ctx>, Path(id): Path<i64>) -> Result<StatusCode, ApiError> {
    ctx.app.delete_ride(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AssignBody {
    ride_ids: Vec<i64>,
    rider_id: i64,
}

async fn assign_rides(
    State(ctx): State<Ctx>,
    Json(b): Json<AssignBody>,
) -> R<Vec<crate::store::RideSummary>> {
    Ok(Json(ctx.app.assign_rides(&b.ride_ids, b.rider_id).await?))
}

#[derive(Deserialize)]
struct AssignLaps {
    lap_idxs: Option<Vec<i64>>,
    moto: Option<i64>,
    rider_id: i64,
}

async fn assign_laps(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(b): Json<AssignLaps>,
) -> R<crate::store::RideDetail> {
    Ok(Json(
        ctx.app
            .assign_laps(id, b.lap_idxs, b.moto, b.rider_id)
            .await?,
    ))
}

#[derive(Deserialize)]
struct ZoneBody {
    entry_s: f64,
    exit_s: f64,
}

async fn confirm_zone(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(b): Json<ZoneBody>,
) -> R<crate::store::RideDetail> {
    Ok(Json(ctx.app.confirm_zone(id, b.entry_s, b.exit_s).await?))
}

async fn trash(State(ctx): State<Ctx>) -> R<Vec<crate::store::RideSummary>> {
    Ok(Json(ctx.app.list_rides(None, None, true).await?))
}

async fn restore(State(ctx): State<Ctx>, Path(id): Path<i64>) -> R<crate::store::RideSummary> {
    Ok(Json(ctx.app.restore_ride(id).await?))
}

#[derive(Deserialize)]
struct EmptyBody {
    confirm: bool,
}

async fn empty_trash(State(ctx): State<Ctx>, Json(b): Json<EmptyBody>) -> R<serde_json::Value> {
    if !b.confirm {
        return Err(
            UserError::Invalid("send {\"confirm\": true} to delete for good".into()).into(),
        );
    }
    Ok(Json(json!({"deleted": ctx.app.empty_trash().await?})))
}

async fn tracks(State(ctx): State<Ctx>) -> R<Vec<crate::store::Track>> {
    Ok(Json(ctx.app.tracks().await?))
}

#[derive(Deserialize)]
struct PatchTrack {
    label: Option<String>,
    #[serde(rename = "type")]
    track_type: Option<String>,
    kind: Option<String>,
}

async fn patch_track(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(b): Json<PatchTrack>,
) -> R<crate::store::Track> {
    Ok(Json(
        ctx.app
            .update_track(id, b.label, b.track_type, b.kind)
            .await?,
    ))
}

async fn put_gate(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(g): Json<Gate>,
) -> R<crate::store::Track> {
    Ok(Json(ctx.app.set_gate(id, g).await?))
}

#[derive(Deserialize)]
struct VenueBody {
    name: String,
}

async fn patch_venue(
    State(ctx): State<Ctx>,
    Path(id): Path<i64>,
    Json(b): Json<VenueBody>,
) -> Result<StatusCode, ApiError> {
    ctx.app.rename_venue(id, &b.name).await?;
    Ok(StatusCode::NO_CONTENT)
}
