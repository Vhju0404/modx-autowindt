//! Embedded asset layout & AES-256-GCM local secret encryption vault (`data/.vault.key`).
#![allow(dead_code)]

pub mod layout;

use std::fs;
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use rand::RngCore;

pub struct SecretVault {
    key: [u8; 32],
}

impl SecretVault {
    pub fn open(data_dir: &Path) -> Self {
        let _ = fs::create_dir_all(data_dir);
        let key_path = data_dir.join(".vault.key");
        if let Ok(raw) = fs::read(&key_path) {
            if raw.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&raw);
                return Self { key };
            }
            if let Ok(text) = std::str::from_utf8(&raw) {
                if let Ok(dec) = base64::engine::general_purpose::STANDARD.decode(text.trim()) {
                    if dec.len() == 32 {
                        let mut key = [0u8; 32];
                        key.copy_from_slice(&dec);
                        return Self { key };
                    }
                }
            }
        }
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let _ = fs::write(&key_path, key);
        Self { key }
    }

    pub fn encrypt(&self, plain: &str) -> String {
        if plain.is_empty() || plain.starts_with("v1:") {
            return plain.to_string();
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key).expect("aes256 key");
        let mut iv = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut iv);
        let nonce = Nonce::from_slice(&iv);
        let Ok(ct) = cipher.encrypt(nonce, plain.as_bytes()) else {
            return plain.to_string();
        };
        let mut blob = Vec::with_capacity(12 + ct.len());
        blob.extend_from_slice(&iv);
        blob.extend_from_slice(&ct);
        format!("v1:{}", base64::engine::general_purpose::STANDARD.encode(blob))
    }

    pub fn decrypt(&self, stored: &str) -> String {
        if let Some(rest) = stored.strip_prefix("v1:") {
            let Ok(blob) = base64::engine::general_purpose::STANDARD.decode(rest.trim()) else {
                return String::new();
            };
            if blob.len() < 13 {
                return String::new();
            }
            let cipher = Aes256Gcm::new_from_slice(&self.key).expect("aes256 key");
            let nonce = Nonce::from_slice(&blob[..12]);
            if let Ok(pt) = cipher.decrypt(nonce, &blob[12..]) {
                return String::from_utf8(pt).unwrap_or_default();
            }
            return String::new();
        }
        if let Some(rest) = stored.strip_prefix("b64:") {
            if let Ok(pt) = base64::engine::general_purpose::STANDARD.decode(rest.trim()) {
                return String::from_utf8(pt).unwrap_or_default();
            }
        }
        stored.to_string()
    }
}
