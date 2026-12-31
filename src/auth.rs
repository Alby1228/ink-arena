use axum::http::{HeaderMap, header};
use std::fmt::Write;

pub struct FactionToken {
    pub faction: &'static str,
    value: String,
    generated: bool,
}

impl FactionToken {
    pub fn load(factions: &[&'static str]) -> Result<Vec<Self>, Box<dyn std::error::Error>> {
        let mut tokens = Vec::<Self>::new();
        for &faction in factions {
            let variable = format!("INK_{}_TOKEN", faction.to_ascii_uppercase());
            let (value, generated) = match std::env::var(&variable) {
                Ok(value) => {
                    if value.len() < 24 || !value.bytes().all(is_token_character) {
                        return Err(format!("{variable} needs 24+ bearer-token characters").into());
                    }
                    (value, false)
                }
                Err(std::env::VarError::NotPresent) => {
                    let mut bytes = [0u8; 32];
                    getrandom::fill(&mut bytes)
                        .map_err(|error| format!("Unable to generate faction token: {error}"))?;
                    let mut value = String::with_capacity(64);
                    for byte in bytes {
                        write!(value, "{byte:02x}").expect("writing into string");
                    }
                    (value, true)
                }
                Err(error) => return Err(error.into()),
            };
            if tokens.iter().any(|existing| existing.value == value) {
                return Err("Each faction needs a distinct access token".into());
            }
            tokens.push(Self {
                faction,
                value,
                generated,
            });
        }
        Ok(tokens)
    }

    pub fn generated_value(&self) -> Option<&str> {
        self.generated.then_some(&self.value)
    }
}

pub fn identify(tokens: &[FactionToken], headers: &HeaderMap) -> Option<&'static str> {
    let authorization = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, secret) = authorization.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("Bearer") {
        return None;
    }
    let mut faction = None;
    for token in tokens {
        if equal_secret(token.value.as_bytes(), secret.as_bytes()) {
            faction = Some(token.faction);
        }
    }
    faction
}

fn is_token_character(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~+/".contains(&byte)
}

pub(crate) fn equal_secret(expected: &[u8], supplied: &[u8]) -> bool {
    if expected.len() != supplied.len() {
        return false;
    }
    expected
        .iter()
        .zip(supplied)
        .fold(0u8, |diff, (expected, supplied)| {
            diff | (expected ^ supplied)
        })
        == 0
}
