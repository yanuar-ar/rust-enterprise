//! Auth HTTP handlers and route registration.

use actix_web::{web, HttpResponse};
use validator::Validate;

use super::dto::{LoginRequest, RegisterRequest};
use super::service::AuthService;
use crate::error::AppError;
use crate::middleware::auth::AuthUser;

/// Register `/auth` routes under their own scope.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/auth")
            .route("/register", web::post().to(register))
            .route("/login", web::post().to(login))
            .route("/me", web::get().to(me)),
    );
}

#[utoipa::path(
    post, path = "/auth/register", tag = "auth",
    request_body = RegisterRequest,
    responses(
        (status = 201, description = "Registered", body = super::dto::TokenResponse),
        (status = 409, description = "Email already exists"),
        (status = 422, description = "Validation error")
    )
)]
pub async fn register(
    svc: web::Data<AuthService>,
    body: web::Json<RegisterRequest>,
) -> Result<HttpResponse, AppError> {
    let req = body.into_inner();
    req.validate()?;
    let token = svc.register(req).await?;
    Ok(HttpResponse::Created().json(token))
}

#[utoipa::path(
    post, path = "/auth/login", tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Logged in", body = super::dto::TokenResponse),
        (status = 401, description = "Invalid credentials"),
        (status = 422, description = "Validation error")
    )
)]
pub async fn login(
    svc: web::Data<AuthService>,
    body: web::Json<LoginRequest>,
) -> Result<HttpResponse, AppError> {
    let req = body.into_inner();
    req.validate()?;
    let token = svc.login(req).await?;
    Ok(HttpResponse::Ok().json(token))
}

#[utoipa::path(
    get, path = "/auth/me", tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Current user", body = crate::modules::users::dto::UserResponse),
        (status = 401, description = "Unauthorized")
    )
)]
pub async fn me(svc: web::Data<AuthService>, user: AuthUser) -> Result<HttpResponse, AppError> {
    let profile = svc.me(user.user_id).await?;
    Ok(HttpResponse::Ok().json(profile))
}
