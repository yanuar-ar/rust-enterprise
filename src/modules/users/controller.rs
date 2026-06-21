//! Users HTTP handlers and route registration.

use actix_web::{web, HttpResponse};
use uuid::Uuid;
use validator::Validate;

use super::dto::{CreateUserRequest, Pagination, UpdateUserRequest};
use super::service::UserService;
use crate::error::AppError;

/// Register `/users` routes under their own scope.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/users")
            .route("", web::post().to(create))
            .route("", web::get().to(list))
            .route("/{id}", web::get().to(get))
            .route("/{id}", web::put().to(update))
            .route("/{id}", web::delete().to(delete)),
    );
}

#[utoipa::path(
    post, path = "/users", tag = "users",
    request_body = CreateUserRequest,
    responses(
        (status = 201, description = "User created", body = super::dto::UserResponse),
        (status = 409, description = "Email already exists"),
        (status = 422, description = "Validation error")
    )
)]
pub async fn create(
    svc: web::Data<UserService>,
    body: web::Json<CreateUserRequest>,
) -> Result<HttpResponse, AppError> {
    let req = body.into_inner();
    req.validate()?;
    let created = svc.create(req).await?;
    Ok(HttpResponse::Created().json(created))
}

#[utoipa::path(
    get, path = "/users", tag = "users",
    params(("limit" = Option<i64>, Query, description = "max items"),
           ("offset" = Option<i64>, Query, description = "skip items")),
    responses((status = 200, description = "List users", body = [super::dto::UserResponse]))
)]
pub async fn list(
    svc: web::Data<UserService>,
    query: web::Query<Pagination>,
) -> Result<HttpResponse, AppError> {
    let (limit, offset) = query.sanitized();
    let users = svc.list(limit, offset).await?;
    Ok(HttpResponse::Ok().json(users))
}

#[utoipa::path(
    get, path = "/users/{id}", tag = "users",
    params(("id" = Uuid, Path, description = "user id")),
    responses(
        (status = 200, description = "User", body = super::dto::UserResponse),
        (status = 404, description = "Not found")
    )
)]
pub async fn get(
    svc: web::Data<UserService>,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let user = svc.get(path.into_inner()).await?;
    Ok(HttpResponse::Ok().json(user))
}

#[utoipa::path(
    put, path = "/users/{id}", tag = "users",
    request_body = UpdateUserRequest,
    params(("id" = Uuid, Path, description = "user id")),
    responses(
        (status = 200, description = "Updated user", body = super::dto::UserResponse),
        (status = 404, description = "Not found"),
        (status = 422, description = "Validation error")
    )
)]
pub async fn update(
    svc: web::Data<UserService>,
    path: web::Path<Uuid>,
    body: web::Json<UpdateUserRequest>,
) -> Result<HttpResponse, AppError> {
    let req = body.into_inner();
    req.validate()?;
    let user = svc.update_name(path.into_inner(), &req.name).await?;
    Ok(HttpResponse::Ok().json(user))
}

#[utoipa::path(
    delete, path = "/users/{id}", tag = "users",
    params(("id" = Uuid, Path, description = "user id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete(
    svc: web::Data<UserService>,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    svc.delete(path.into_inner()).await?;
    Ok(HttpResponse::NoContent().finish())
}
