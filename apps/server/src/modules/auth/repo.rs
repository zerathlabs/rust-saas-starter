use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

#[derive(FromRow)]
pub struct LoginAccountRow {
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub email_verified: bool,
    pub password_hash: String,
}

#[derive(FromRow)]
pub struct SessionListRow {
    pub id: Uuid,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(FromRow)]
pub struct UserBasicRow {
    pub id: Uuid,
    pub name: String,
    pub email: String,
}

#[derive(FromRow)]
pub struct UpdatedProfileRow {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub email_verified: bool,
}

pub struct NewSession<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_hash: &'a str,
    pub expires_at: DateTime<Utc>,
    pub ip_address: Option<&'a str>,
    pub user_agent: Option<&'a str>,
}

pub struct AuthRepo;

impl AuthRepo {
    pub async fn user_exists_by_email(pool: &PgPool, email: &str) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar::<_, bool>(r#"SELECT EXISTS(SELECT 1 FROM "user" WHERE email = $1)"#)
            .bind(email)
            .fetch_one(pool)
            .await
    }

    pub async fn insert_user(
        conn: &mut PgConnection,
        id: Uuid,
        name: &str,
        email: &str,
        phone: Option<&str>,
        email_verified: bool,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO "user" (id, name, email, phone, email_verified)
            VALUES ($1, $2, $3, $4, $5)
            "#,
        )
        .bind(id)
        .bind(name)
        .bind(email)
        .bind(phone)
        .bind(email_verified)
        .execute(conn)
        .await?;

        Ok(())
    }

    pub async fn insert_credential_account(
        conn: &mut PgConnection,
        user_id: Uuid,
        password_hash: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO account (id, user_id, account_id, provider_id, password)
            VALUES ($1, $2, $3, 'credential', $4)
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(user_id.to_string())
        .bind(password_hash)
        .execute(conn)
        .await?;

        Ok(())
    }

    pub async fn insert_session(
        conn: &mut PgConnection,
        input: NewSession<'_>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO session (id, user_id, token, expires_at, ip_address, user_agent)
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(input.id)
        .bind(input.user_id)
        .bind(input.token_hash)
        .bind(input.expires_at)
        .bind(input.ip_address)
        .bind(input.user_agent)
        .execute(conn)
        .await?;

        Ok(())
    }

    pub async fn find_login_account(
        pool: &PgPool,
        email: &str,
    ) -> Result<Option<LoginAccountRow>, sqlx::Error> {
        sqlx::query_as::<_, LoginAccountRow>(
            r#"
            SELECT
                u.id AS user_id,
                u.name,
                u.email::text AS email,
                u.phone,
                u.email_verified,
                a.password AS password_hash
            FROM "user" u
            JOIN account a ON u.id = a.user_id
            WHERE u.email = $1
              AND a.provider_id = 'credential'
              AND a.password IS NOT NULL
            "#,
        )
        .bind(email)
        .fetch_optional(pool)
        .await
    }

    pub async fn delete_session_by_hash(
        pool: &PgPool,
        token_hash: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM session WHERE token = $1")
            .bind(token_hash)
            .execute(pool)
            .await?;

        Ok(())
    }

    pub async fn update_profile(
        pool: &PgPool,
        user_id: Uuid,
        name: &str,
        phone: Option<&str>,
    ) -> Result<UpdatedProfileRow, sqlx::Error> {
        sqlx::query_as::<_, UpdatedProfileRow>(
            r#"
            UPDATE "user"
            SET name = $2,
                phone = $3,
                updated_at = now()
            WHERE id = $1
            RETURNING id, name, email::text AS email, phone, email_verified
            "#,
        )
        .bind(user_id)
        .bind(name)
        .bind(phone)
        .fetch_one(pool)
        .await
    }

    pub async fn find_credential_password_hash(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar::<_, String>(
            r#"
            SELECT password
            FROM account
            WHERE user_id = $1 AND provider_id = 'credential' AND password IS NOT NULL
            "#,
        )
        .bind(user_id)
        .fetch_optional(pool)
        .await
    }

    pub async fn update_credential_password(
        conn: &mut PgConnection,
        user_id: Uuid,
        password_hash: &str,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query(
            r#"
            UPDATE account
            SET password = $2, updated_at = now()
            WHERE user_id = $1 AND provider_id = 'credential'
            "#,
        )
        .bind(user_id)
        .bind(password_hash)
        .execute(conn)
        .await?;

        Ok(res.rows_affected())
    }

    pub async fn list_active_sessions(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<Vec<SessionListRow>, sqlx::Error> {
        sqlx::query_as::<_, SessionListRow>(
            r#"
            SELECT id, ip_address, user_agent, created_at, expires_at
            FROM session
            WHERE user_id = $1 AND expires_at > now()
            ORDER BY created_at DESC
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
    }

    pub async fn delete_session_for_user(
        pool: &PgPool,
        session_id: Uuid,
        user_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query("DELETE FROM session WHERE id = $1 AND user_id = $2")
            .bind(session_id)
            .bind(user_id)
            .execute(pool)
            .await?;

        Ok(res.rows_affected())
    }

    pub async fn delete_other_sessions(
        conn: &mut PgConnection,
        user_id: Uuid,
        current_session_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let res = sqlx::query("DELETE FROM session WHERE user_id = $1 AND id != $2")
            .bind(user_id)
            .bind(current_session_id)
            .execute(conn)
            .await?;

        Ok(res.rows_affected())
    }

    pub async fn delete_all_user_sessions(
        conn: &mut PgConnection,
        user_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM session WHERE user_id = $1")
            .bind(user_id)
            .execute(conn)
            .await?;

        Ok(())
    }

    pub async fn find_user_for_verification(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<Option<(String, String, bool)>, sqlx::Error> {
        sqlx::query_as::<_, (String, String, bool)>(
            r#"SELECT name, email::text AS email, email_verified FROM "user" WHERE id = $1"#,
        )
        .bind(user_id)
        .fetch_optional(pool)
        .await
    }

    pub async fn find_user_by_email(
        pool: &PgPool,
        email: &str,
    ) -> Result<Option<UserBasicRow>, sqlx::Error> {
        sqlx::query_as::<_, UserBasicRow>(
            r#"SELECT id, name, email::text AS email FROM "user" WHERE email = $1"#,
        )
        .bind(email)
        .fetch_optional(pool)
        .await
    }

    pub async fn delete_verifications_matching(
        conn: &mut PgConnection,
        prefix: &str,
        value: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM verification WHERE starts_with(identifier, $1) AND value = $2")
            .bind(prefix)
            .bind(value)
            .execute(conn)
            .await?;

        Ok(())
    }

    pub async fn insert_verification(
        conn: &mut PgConnection,
        identifier: &str,
        value: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO verification (id, identifier, value, expires_at)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(identifier)
        .bind(value)
        .bind(expires_at)
        .execute(conn)
        .await?;

        Ok(())
    }

    pub async fn consume_verification(
        conn: &mut PgConnection,
        identifier: &str,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar::<_, String>(
            r#"
            DELETE FROM verification
            WHERE identifier = $1 AND expires_at > now()
            RETURNING value
            "#,
        )
        .bind(identifier)
        .fetch_optional(conn)
        .await
    }

    pub async fn mark_email_verified(
        conn: &mut PgConnection,
        user_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            UPDATE "user"
            SET email_verified = true, updated_at = now()
            WHERE id = $1
            "#,
        )
        .bind(user_id)
        .execute(conn)
        .await?;

        Ok(())
    }
}
