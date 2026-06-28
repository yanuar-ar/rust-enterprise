//! Aggregated OpenAPI document served via Swagger UI.

use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::openapi::Server;
use utoipa::{Modify, OpenApi};

/// The single source of truth for the API version prefix. All module routes are
/// mounted under this scope in `lib.rs::configure_app`, and the OpenAPI document
/// advertises it via `servers` (see [`ServerAddon`]). Bumping the API version is
/// a one-line change here — `#[utoipa::path]` attributes stay version-relative.
pub const API_V1: &str = "/api/v1";

/// Adds the `bearer` (JWT) security scheme used by protected routes.
struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearer",
                SecurityScheme::Http(
                    HttpBuilder::new()
                        .scheme(HttpAuthScheme::Bearer)
                        .bearer_format("JWT")
                        .build(),
                ),
            );
        }
    }
}

/// Advertises the version prefix as the API server base, so the version lives in
/// one place ([`API_V1`]) instead of being repeated in every `#[utoipa::path]`.
/// Swagger UI prepends this base, so "Try it out" hits `/api/v1/...`.
struct ServerAddon;

impl Modify for ServerAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        openapi.servers = Some(vec![Server::new(API_V1)]);
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "rust-enterprise API", description = "Actix-web + PostgreSQL enterprise template"),
    paths(
        crate::modules::health::controller::liveness,
        crate::modules::health::controller::readiness,
        crate::modules::users::controller::create,
        crate::modules::users::controller::list,
        crate::modules::users::controller::get,
        crate::modules::users::controller::update,
        crate::modules::users::controller::delete,
        crate::modules::auth::controller::register,
        crate::modules::auth::controller::login,
        crate::modules::auth::controller::me,
    ),
    components(schemas(
        crate::modules::health::dto::LivenessResponse,
        crate::modules::health::dto::ReadinessResponse,
        crate::modules::users::dto::UserResponse,
        crate::modules::users::dto::CreateUserRequest,
        crate::modules::users::dto::UpdateUserRequest,
        crate::modules::auth::dto::RegisterRequest,
        crate::modules::auth::dto::LoginRequest,
        crate::modules::auth::dto::TokenResponse,
    )),
    modifiers(&SecurityAddon, &ServerAddon),
    tags(
        (name = "health", description = "Liveness and readiness probes"),
        (name = "users", description = "User CRUD"),
        (name = "auth", description = "Authentication"),
    )
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_includes_registered_paths() {
        let json = ApiDoc::openapi().to_json().unwrap();
        // Paths stay version-relative; the version lives in `servers`.
        assert!(json.contains("/health"));
        assert!(json.contains("/users"));
        assert!(json.contains("/auth/login"));
        assert!(json.contains("/auth/me"));
    }

    #[test]
    fn document_advertises_version_prefix_as_server() {
        let json = ApiDoc::openapi().to_json().unwrap();
        assert!(json.contains(API_V1));
    }

    #[test]
    fn document_defines_bearer_security_scheme() {
        let json = ApiDoc::openapi().to_json().unwrap();
        assert!(json.contains("bearer"));
        assert!(json.contains("JWT"));
    }
}
