//! Aggregated OpenAPI document served via Swagger UI.

use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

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
    modifiers(&SecurityAddon),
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
        assert!(json.contains("/health"));
        assert!(json.contains("/users"));
        assert!(json.contains("/auth/login"));
        assert!(json.contains("/auth/me"));
    }

    #[test]
    fn document_defines_bearer_security_scheme() {
        let json = ApiDoc::openapi().to_json().unwrap();
        assert!(json.contains("bearer"));
        assert!(json.contains("JWT"));
    }
}
