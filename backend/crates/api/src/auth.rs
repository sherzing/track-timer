//! One family login: a password (argon2 hash) and server-side sessions (only the token hash is stored).
use crate::store::{App, now};
use anyhow::{Result, anyhow};
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use rand::RngCore;
use sqlx::Row;

pub const COOKIE: &str = "tt_session";
const SESSION_DAYS: i64 = 90;

pub fn hash_password(pw: &str) -> Result<String> {
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    let salt = SaltString::encode_b64(&b).map_err(|e| anyhow!(e.to_string()))?;
    Ok(Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map_err(|e| anyhow!(e.to_string()))?
        .to_string())
}

pub fn random_token(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut b);
    hex::encode(b)
}

/// A human-typeable password: 4 groups of 4 lowercase letters/digits (no look-alikes).
pub fn random_password() -> String {
    const A: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    let s: String = b.iter().map(|x| A[*x as usize % A.len()] as char).collect();
    format!("{}-{}-{}-{}", &s[0..4], &s[4..8], &s[8..12], &s[12..16])
}

impl App {
    /// The password hash: env TT_PASSWORD_HASH wins, else the one stored in settings.
    pub async fn password_hash(&self) -> Result<Option<String>> {
        if let Ok(h) = std::env::var("TT_PASSWORD_HASH")
            && !h.is_empty()
        {
            return Ok(Some(h));
        }
        Ok(
            sqlx::query("SELECT value FROM settings WHERE key = 'password_hash'")
                .fetch_optional(&self.pool)
                .await?
                .and_then(|r| r.get(0)),
        )
    }

    pub async fn set_password(&self, pw: &str) -> Result<()> {
        if pw.chars().count() < 8 {
            return Err(anyhow!("use at least 8 characters"));
        }
        let h = hash_password(pw)?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO settings(key, value) VALUES('password_hash', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value").bind(h).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM sessions")
            .execute(&mut *tx)
            .await?; // log everyone out
        tx.commit().await?;
        Ok(())
    }

    /// First start without a password: create one and write it to <data>/initial-password.txt (0600).
    pub async fn ensure_password(&self) -> Result<Option<std::path::PathBuf>> {
        if self.password_hash().await?.is_some() {
            return Ok(None);
        }
        let pw = random_password();
        self.set_password(&pw).await?;
        let p = self.data_dir.join("initial-password.txt");
        std::fs::write(&p, format!("{pw}\n"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(Some(p))
    }

    pub async fn login(&self, pw: &str) -> Result<Option<String>> {
        let Some(h) = self.password_hash().await? else {
            return Ok(None);
        };
        let parsed = PasswordHash::new(&h).map_err(|e| anyhow!(e.to_string()))?;
        if Argon2::default()
            .verify_password(pw.as_bytes(), &parsed)
            .is_err()
        {
            return Ok(None);
        }
        let token = random_token(32);
        let exp = (chrono::Utc::now() + chrono::Duration::days(SESSION_DAYS)).to_rfc3339();
        sqlx::query("INSERT INTO sessions(token_hash, created_at, expires_at) VALUES(?,?,?)")
            .bind(crate::rawstore::sha256_hex(token.as_bytes()))
            .bind(now())
            .bind(exp)
            .execute(&self.pool)
            .await?;
        Ok(Some(token))
    }

    pub async fn session_valid(&self, token: &str) -> Result<bool> {
        let r = sqlx::query("SELECT expires_at FROM sessions WHERE token_hash = ?")
            .bind(crate::rawstore::sha256_hex(token.as_bytes()))
            .fetch_optional(&self.pool)
            .await?;
        Ok(r.is_some_and(|r| r.get::<String, _>(0) > chrono::Utc::now().to_rfc3339()))
    }

    pub async fn logout(&self, token: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(crate::rawstore::sha256_hex(token.as_bytes()))
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
