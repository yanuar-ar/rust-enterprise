//! Users CRUD integration tests against a real Postgres database.

use crate::helpers::spawn_app;
use serde_json::json;
use sqlx::PgPool;

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

mod crud {
    use super::*;

    mod positives {
        use super::*;

        #[sqlx::test]
        async fn full_round_trip_create_get_list_update_delete(pool: PgPool) {
            let app = spawn_app(pool).await;
            let c = client();

            // Create
            let resp = c
                .post(app.api_url("/users"))
                .json(&json!({"email": "crud@test.com", "name": "Crud", "password": "supersecret"}))
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), 201);
            let created: serde_json::Value = resp.json().await.unwrap();
            let id = created["id"].as_str().unwrap().to_string();
            assert_eq!(created["email"], "crud@test.com");
            assert!(created.get("password_hash").is_none());

            // Get
            let got: serde_json::Value = c
                .get(app.api_url(&format!("/users/{id}")))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(got["id"], id);

            // List
            let list: serde_json::Value = c
                .get(app.api_url("/users"))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert!(!list.as_array().unwrap().is_empty());

            // Update
            let updated: serde_json::Value = c
                .put(app.api_url(&format!("/users/{id}")))
                .json(&json!({"name": "Renamed"}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(updated["name"], "Renamed");

            // Delete
            let del = c
                .delete(app.api_url(&format!("/users/{id}")))
                .send()
                .await
                .unwrap();
            assert_eq!(del.status(), 204);

            // Confirm gone
            let after = c
                .get(app.api_url(&format!("/users/{id}")))
                .send()
                .await
                .unwrap();
            assert_eq!(after.status(), 404);
        }
    }

    mod negatives {
        use super::*;

        #[sqlx::test]
        async fn duplicate_email_conflicts(pool: PgPool) {
            let app = spawn_app(pool).await;
            let c = client();
            let body = json!({"email": "dup@test.com", "name": "Dup", "password": "supersecret"});

            let first = c
                .post(app.api_url("/users"))
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(first.status(), 201);

            let second = c
                .post(app.api_url("/users"))
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(second.status(), 409);
        }

        #[sqlx::test]
        async fn get_missing_is_404(pool: PgPool) {
            let app = spawn_app(pool).await;
            let resp = client()
                .get(app.api_url(&format!("/users/{}", uuid::Uuid::new_v4())))
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), 404);
        }

        #[sqlx::test]
        async fn invalid_payload_is_422(pool: PgPool) {
            let app = spawn_app(pool).await;
            let resp = client()
                .post(app.api_url("/users"))
                .json(&json!({"email": "not-an-email", "name": "X", "password": "short"}))
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), 422);
        }
    }
}
