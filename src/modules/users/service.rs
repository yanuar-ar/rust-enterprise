//! Users business logic. Depends on the repository trait (not the concrete impl)
//! so it can be unit-tested with a mock.

use std::sync::Arc;

use argon2::Params;
use uuid::Uuid;

use super::dto::{CreateUserRequest, UserResponse};
use super::repository::{NewUser, UsersRepository};
use crate::error::AppError;
use crate::security;

pub struct UserService {
    repo: Arc<dyn UsersRepository>,
    argon2: Params,
}

impl UserService {
    pub fn new(repo: Arc<dyn UsersRepository>, argon2: Params) -> Self {
        Self { repo, argon2 }
    }

    /// Create a user: hash the password off the async worker, then persist.
    pub async fn create(&self, req: CreateUserRequest) -> Result<UserResponse, AppError> {
        let password = req.password;
        let params = self.argon2.clone();
        let password_hash =
            tokio::task::spawn_blocking(move || security::hash_password(&password, params))
                .await
                .map_err(|e| AppError::Internal(format!("hashing task failed: {e}")))??;

        let user = self
            .repo
            .create(NewUser {
                email: req.email,
                password_hash,
                name: req.name,
            })
            .await?;
        Ok(user.into())
    }

    pub async fn get(&self, id: Uuid) -> Result<UserResponse, AppError> {
        self.repo.find_by_id(id).await.map(UserResponse::from)
    }

    pub async fn list(&self, limit: i64, offset: i64) -> Result<Vec<UserResponse>, AppError> {
        let users = self.repo.list(limit, offset).await?;
        Ok(users.into_iter().map(UserResponse::from).collect())
    }

    pub async fn update_name(&self, id: Uuid, name: &str) -> Result<UserResponse, AppError> {
        self.repo
            .update_name(id, name)
            .await
            .map(UserResponse::from)
    }

    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.repo.delete(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Argon2Settings;
    use crate::modules::users::repository::{MockUsersRepository, User};
    use chrono::Utc;

    fn test_params() -> Params {
        Argon2Settings::fast_for_tests().params().unwrap()
    }

    fn sample_user(email: &str, name: &str) -> User {
        User {
            id: Uuid::new_v4(),
            email: email.to_string(),
            password_hash: "$argon2id$dummy".to_string(),
            name: name.to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn create_req(email: &str, name: &str) -> CreateUserRequest {
        CreateUserRequest {
            email: email.to_string(),
            name: name.to_string(),
            password: "supersecret".to_string(),
        }
    }

    mod create {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn returns_created_user_and_persists_hashed_password() {
                let mut repo = MockUsersRepository::new();
                repo.expect_create()
                    .withf(|new: &NewUser| {
                        // password is hashed (PHC), email/name passed through
                        new.password_hash.starts_with("$argon2")
                            && new.email == "a@b.test"
                            && new.name == "Alice"
                    })
                    .times(1)
                    .returning(|new| Ok(sample_user(&new.email, &new.name)));

                let svc = UserService::new(Arc::new(repo), test_params());
                let resp = svc.create(create_req("a@b.test", "Alice")).await.unwrap();
                assert_eq!(resp.email, "a@b.test");
                assert_eq!(resp.name, "Alice");
            }
        }

        mod negatives {
            use super::*;

            #[tokio::test]
            async fn propagates_conflict_on_duplicate_email() {
                let mut repo = MockUsersRepository::new();
                repo.expect_create()
                    .returning(|_| Err(AppError::Conflict("email already exists".into())));

                let svc = UserService::new(Arc::new(repo), test_params());
                let err = svc
                    .create(create_req("dup@b.test", "Dup"))
                    .await
                    .unwrap_err();
                assert!(matches!(err, AppError::Conflict(_)));
            }
        }

        mod edge_cases {
            use super::*;

            #[test]
            fn rejects_invalid_email_at_dto_validation() {
                use validator::Validate;
                let req = create_req("not-an-email", "X");
                assert!(req.validate().is_err());
            }

            #[test]
            fn rejects_short_password_at_dto_validation() {
                use validator::Validate;
                let mut req = create_req("a@b.test", "X");
                req.password = "short".to_string();
                assert!(req.validate().is_err());
            }
        }
    }

    mod get {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn returns_existing_user() {
                let id = Uuid::new_v4();
                let mut repo = MockUsersRepository::new();
                repo.expect_find_by_id()
                    .withf(move |arg: &Uuid| *arg == id)
                    .returning(|_| Ok(sample_user("a@b.test", "Alice")));
                let svc = UserService::new(Arc::new(repo), test_params());
                assert_eq!(svc.get(id).await.unwrap().email, "a@b.test");
            }
        }

        mod negatives {
            use super::*;

            #[tokio::test]
            async fn missing_id_is_not_found() {
                let mut repo = MockUsersRepository::new();
                repo.expect_find_by_id()
                    .returning(|_| Err(AppError::NotFound));
                let svc = UserService::new(Arc::new(repo), test_params());
                assert!(matches!(
                    svc.get(Uuid::new_v4()).await.unwrap_err(),
                    AppError::NotFound
                ));
            }
        }
    }

    mod update_name {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn returns_updated_user() {
                let mut repo = MockUsersRepository::new();
                repo.expect_update_name()
                    .returning(|_, name| Ok(sample_user("a@b.test", name)));
                let svc = UserService::new(Arc::new(repo), test_params());
                let resp = svc.update_name(Uuid::new_v4(), "Renamed").await.unwrap();
                assert_eq!(resp.name, "Renamed");
            }
        }

        mod negatives {
            use super::*;

            #[tokio::test]
            async fn missing_id_is_not_found() {
                let mut repo = MockUsersRepository::new();
                repo.expect_update_name()
                    .returning(|_, _| Err(AppError::NotFound));
                let svc = UserService::new(Arc::new(repo), test_params());
                assert!(matches!(
                    svc.update_name(Uuid::new_v4(), "X").await.unwrap_err(),
                    AppError::NotFound
                ));
            }
        }
    }

    mod delete {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn removes_existing_user() {
                let mut repo = MockUsersRepository::new();
                repo.expect_delete().times(1).returning(|_| Ok(()));
                let svc = UserService::new(Arc::new(repo), test_params());
                assert!(svc.delete(Uuid::new_v4()).await.is_ok());
            }
        }

        mod negatives {
            use super::*;

            #[tokio::test]
            async fn missing_id_is_not_found() {
                let mut repo = MockUsersRepository::new();
                repo.expect_delete().returning(|_| Err(AppError::NotFound));
                let svc = UserService::new(Arc::new(repo), test_params());
                assert!(matches!(
                    svc.delete(Uuid::new_v4()).await.unwrap_err(),
                    AppError::NotFound
                ));
            }
        }
    }

    mod list {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn maps_all_users_to_responses() {
                let mut repo = MockUsersRepository::new();
                repo.expect_list().returning(|_, _| {
                    Ok(vec![
                        sample_user("a@b.test", "A"),
                        sample_user("c@d.test", "C"),
                    ])
                });
                let svc = UserService::new(Arc::new(repo), test_params());
                assert_eq!(svc.list(20, 0).await.unwrap().len(), 2);
            }
        }

        mod edge_cases {
            use super::*;

            #[tokio::test]
            async fn empty_table_returns_empty_list() {
                let mut repo = MockUsersRepository::new();
                repo.expect_list().returning(|_, _| Ok(vec![]));
                let svc = UserService::new(Arc::new(repo), test_params());
                assert!(svc.list(20, 0).await.unwrap().is_empty());
            }
        }
    }
}
