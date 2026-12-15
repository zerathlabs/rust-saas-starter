use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use tokio::sync::Semaphore;

// Bound concurrent Argon2id jobs (~19 MiB RAM + heavy CPU each) to prevent auth-flood OOMs.
static ARGON2_SEMAPHORE: LazyLock<Semaphore> = LazyLock::new(|| {
    let permits = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4);
    Semaphore::new(permits)
});

/// Hashes a password on a bounded background blocking thread to keep the Tokio runtime unblocked.
pub async fn hash_password(password: String) -> anyhow::Result<String> {
    let _permit = ARGON2_SEMAPHORE
        .acquire()
        .await
        .map_err(|_| anyhow::anyhow!("Argon2 concurrency limiter closed"))?;

    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();

        argon2
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|e| anyhow::anyhow!("Password hashing failed: {e}"))
    })
    .await
    .map_err(|e| anyhow::anyhow!("Tokio blocking task failed: {e}"))?
}

/// Verifies a password hash on a bounded background blocking thread in constant time.
pub async fn verify_password(password: String, password_hash: String) -> anyhow::Result<bool> {
    let _permit = ARGON2_SEMAPHORE
        .acquire()
        .await
        .map_err(|_| anyhow::anyhow!("Argon2 concurrency limiter closed"))?;

    tokio::task::spawn_blocking(move || {
        let parsed_hash = match PasswordHash::new(&password_hash) {
            Ok(h) => h,
            Err(_) => return Ok(false),
        };

        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_ok())
    })
    .await
    .map_err(|e| anyhow::anyhow!("Tokio blocking task failed: {e}"))?
}
