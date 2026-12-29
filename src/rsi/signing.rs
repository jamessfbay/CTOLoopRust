use crate::{
    process::{hash, run},
    rsi::Scope,
};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::Path, process::Command};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Signing {
    pub source_key: String,
    pub receipt_key: String,
    pub source_signer: String,
    pub receipt_signer: String,
}

impl Signing {
    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            !self.source_signer.is_empty() && !self.receipt_signer.is_empty(),
            "PERFITRSI requires both signer paths"
        );
        ensure!(
            public(&self.source_key)? != public(&self.receipt_key)?,
            "PERFITRSI requires distinct capture and receipt keys"
        );
        Ok(())
    }
}

fn hex<const N: usize>(text: &str) -> Result<[u8; N]> {
    ensure!(
        text.len() == N * 2 && text.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid PERFITRSI key or signature encoding"
    );
    let mut bytes = [0; N];
    for (i, value) in bytes.iter_mut().enumerate() {
        *value = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)?;
    }
    Ok(bytes)
}

fn public(text: &str) -> Result<VerifyingKey> {
    let key = VerifyingKey::from_bytes(&hex(text)?)?;
    ensure!(!key.is_weak(), "invalid PERFITRSI verification key");
    Ok(key)
}

pub(super) fn check_registration(scope: &Scope, state: &Value) -> Result<()> {
    let keys = &state["trust"];
    match &scope.signing {
        None => ensure!(
            keys.is_null(),
            "configure repositories.rsi.signing for this signed PERFITRSI registration"
        ),
        Some(signing) => {
            ensure!(
                keys["source_key"]
                    .as_str()
                    .is_some_and(|k| k.eq_ignore_ascii_case(&signing.source_key))
                    && keys["receipt_key"]
                        .as_str()
                        .is_some_and(|k| k.eq_ignore_ascii_case(&signing.receipt_key)),
                "PERFITRSI signing keys differ from the registered keys"
            );
            ensure!(
                Path::new(&signing.source_signer).is_file()
                    && Path::new(&signing.receipt_signer).is_file(),
                "PERFITRSI signer executable is missing"
            );
        }
    }
    Ok(())
}

fn sign(path: &str, key: &str, message: &str, capture: &str) -> Result<String> {
    let mut command = Command::new(path);
    command.env_clear();
    let request = json!({"message":message,"capture":capture});
    let reply = run(&mut command, &request.to_string(), 5)?;
    ensure!(reply.code == 0, "PERFITRSI signer command failed");
    let signature = reply.text.trim();
    public(key)?
        .verify_strict(message.as_bytes(), &Signature::from_bytes(&hex(signature)?))
        .context("PERFITRSI signer returned a signature that failed verification")?;
    Ok(signature.into())
}

pub(super) fn attach(scope: &Scope, message: &mut Value) -> Result<()> {
    let Some(signing) = &scope.signing else {
        return Ok(());
    };
    let raw = message.to_string();
    let digest = hash(&raw);
    let source = sign(
        &signing.source_signer,
        &signing.source_key,
        &format!("perfit-rsi/source/v1\n{digest}"),
        &raw,
    )?;
    let receipt = sign(
        &signing.receipt_signer,
        &signing.receipt_key,
        &format!("perfit-rsi/receipt/v1\n{digest}\n{source}"),
        &raw,
    )?;
    message["proof"] = json!({"raw":raw,"source_signature":source,"receipt_signature":receipt});
    Ok(())
}
