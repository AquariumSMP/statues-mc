//! Skin download from the Mojang API. Everything received is untrusted.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::http::Uri;

use crate::skin::{ArmModel, Skin, decode_skin};

const TEXTURE_HOST: &str = "textures.minecraft.net";
const MAX_JSON: u64 = 64 * 1024;
const MAX_SKIN: u64 = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("Nombre no válido: de 1 a 16 letras, números o _")]
    InvalidName,
    #[error("No existe ningún jugador con ese nombre")]
    NotFound,
    #[error("Ese jugador no tiene una skin propia")]
    NoCustomSkin,
    #[error("Mojang ha limitado las peticiones: espera un momento y vuelve a intentarlo")]
    RateLimited,
    #[error("Mojang no responde: tiempo de espera agotado")]
    Timeout,
    #[error("No se pudo conectar con Mojang: comprueba tu conexión")]
    Network,
    #[error("Respuesta no válida de Mojang: {0}")]
    BadResponse(String),
}

pub fn validate_username(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The skin and the PNG it was decoded from.
pub fn fetch_skin(username: &str) -> Result<(Skin, Vec<u8>), FetchError> {
    if !validate_username(username) {
        return Err(FetchError::InvalidName);
    }
    // No redirects: a 3xx is reported by check_status instead of leaving the checked host.
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("statues-mc")
        .build()
        .into();

    let url = format!("https://api.mojang.com/users/profiles/minecraft/{username}");
    let id = parse_id(&get(&agent, &url, MAX_JSON)?)?;
    let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}");
    let (url, arms) = parse_profile(&get(&agent, &url, MAX_JSON)?)?;
    let png = get(&agent, &url, MAX_SKIN).map_err(|e| match e {
        // The player exists, only the texture is missing.
        FetchError::NotFound => bad("no se encontró la imagen de la skin"),
        e => e,
    })?;
    let skin = decode_skin(&png, arms).map_err(|e| bad(&e.to_string()))?;
    Ok((skin, png))
}

fn get(agent: &Agent, url: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
    let mut response = agent.get(url).call().map_err(transport_error)?;
    check_status(response.status().as_u16())?;
    let body = response.body_mut().with_config().limit(limit);
    body.read_to_vec().map_err(transport_error)
}

/// ureq's own text is English, so only the kind of failure is kept.
fn transport_error(e: ureq::Error) -> FetchError {
    match e {
        ureq::Error::BodyExceedsLimit(_) => bad("respuesta demasiado grande"),
        ureq::Error::Timeout(_) => FetchError::Timeout,
        _ => FetchError::Network,
    }
}

fn bad(detail: &str) -> FetchError {
    FetchError::BadResponse(detail.to_owned())
}

fn check_status(status: u16) -> Result<(), FetchError> {
    match status {
        200 => Ok(()),
        204 | 404 => Err(FetchError::NotFound),
        429 => Err(FetchError::RateLimited),
        _ => Err(bad(&format!("código HTTP {status}"))),
    }
}

/// Accepts only the official texture host and returns its https form.
fn skin_url(url: &str) -> Result<String, FetchError> {
    let foreign = || bad("la skin no está en textures.minecraft.net");
    let uri: Uri = url.parse().map_err(|_| foreign())?;
    // The authority includes userinfo and port, so an exact match rejects both.
    let official = matches!(uri.scheme_str(), Some("http" | "https"))
        && uri.authority().is_some_and(|a| a.as_str() == TEXTURE_HOST);
    match uri.path_and_query() {
        Some(path) if official => Ok(format!("https://{TEXTURE_HOST}{path}")),
        _ => Err(foreign()),
    }
}

fn parse_json<T: DeserializeOwned>(json: &[u8]) -> Result<T, FetchError> {
    serde_json::from_slice(json).map_err(|_| bad("JSON no válido"))
}

/// Player id from the username lookup.
fn parse_id(body: &[u8]) -> Result<String, FetchError> {
    #[derive(Deserialize)]
    struct Lookup {
        id: String,
    }
    let Lookup { id } = parse_json(body)?;
    // It goes into the next URL.
    if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(id)
    } else {
        Err(bad("identificador de jugador no válido"))
    }
}

/// Skin URL and arm model from a session server profile.
fn parse_profile(body: &[u8]) -> Result<(String, ArmModel), FetchError> {
    #[derive(Deserialize)]
    struct Profile {
        properties: Vec<Property>,
    }
    #[derive(Deserialize)]
    struct Property {
        name: String,
        value: String,
    }
    #[derive(Deserialize)]
    struct Payload {
        textures: Textures,
    }
    #[derive(Deserialize)]
    struct Textures {
        #[serde(rename = "SKIN")]
        skin: Option<Texture>,
    }
    #[derive(Deserialize)]
    struct Texture {
        url: String,
        metadata: Option<Metadata>,
    }
    #[derive(Deserialize)]
    struct Metadata {
        model: Option<String>,
    }

    let profile: Profile = parse_json(body)?;
    let property = profile.properties.iter().find(|p| p.name == "textures");
    let property = property.ok_or_else(|| bad("el perfil no tiene texturas"))?;
    let decoded = STANDARD
        .decode(&property.value)
        .map_err(|_| bad("base64 no válido"))?;
    let payload: Payload = parse_json(&decoded)?;
    let skin = payload.textures.skin.ok_or(FetchError::NoCustomSkin)?;
    let arms = match skin.metadata.and_then(|m| m.model).as_deref() {
        Some("slim") => ArmModel::Slim,
        _ => ArmModel::Classic,
    };
    Ok((skin_url(&skin.url)?, arms))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(textures: &str) -> Vec<u8> {
        let value = STANDARD.encode(textures);
        format!(r#"{{"id":"0","properties":[{{"name":"textures","value":"{value}"}}]}}"#)
            .into_bytes()
    }

    const URL: &str = "http://textures.minecraft.net/texture/abc";

    #[test]
    fn parse_profile_slim() {
        let body = profile(&format!(
            r#"{{"textures":{{"SKIN":{{"url":"{URL}","metadata":{{"model":"slim"}}}}}}}}"#
        ));
        let (url, arms) = parse_profile(&body).unwrap();
        assert_eq!(url, "https://textures.minecraft.net/texture/abc");
        assert_eq!(arms, ArmModel::Slim);
    }

    #[test]
    fn parse_profile_classic() {
        let body = profile(&format!(r#"{{"textures":{{"SKIN":{{"url":"{URL}"}}}}}}"#));
        assert_eq!(parse_profile(&body).unwrap().1, ArmModel::Classic);
    }

    #[test]
    fn no_skin_is_no_custom_skin() {
        let result = parse_profile(&profile(r#"{"textures":{}}"#));
        assert!(matches!(result, Err(FetchError::NoCustomSkin)));
    }

    #[test]
    fn bad_base64_is_bad_response() {
        for body in [
            &br#"{"properties":[{"name":"textures","value":"!!!"}]}"#[..],
            br#"{"properties":[]}"#,
            b"not json",
        ] {
            assert!(matches!(
                parse_profile(body),
                Err(FetchError::BadResponse(_))
            ));
        }
    }

    #[test]
    fn status_mapping() {
        assert!(check_status(200).is_ok());
        assert!(matches!(check_status(204), Err(FetchError::NotFound)));
        assert!(matches!(check_status(404), Err(FetchError::NotFound)));
        assert!(matches!(check_status(429), Err(FetchError::RateLimited)));
        for status in [302, 500] {
            assert!(matches!(
                check_status(status),
                Err(FetchError::BadResponse(_))
            ));
        }
    }

    #[test]
    fn network_failures_are_short_spanish() {
        let timeout = transport_error(ureq::Error::Timeout(ureq::Timeout::Global));
        assert_eq!(
            timeout.to_string(),
            "Mojang no responde: tiempo de espera agotado"
        );
        for e in [
            ureq::Error::HostNotFound,
            ureq::Error::ConnectionFailed,
            ureq::Error::Io(std::io::ErrorKind::ConnectionReset.into()),
        ] {
            assert_eq!(
                transport_error(e).to_string(),
                "No se pudo conectar con Mojang: comprueba tu conexión"
            );
        }
    }

    #[test]
    fn player_id_must_be_32_hex_digits() {
        let id = "069a79f444e94726a5befca90e38aaf5";
        let body = format!(r#"{{"id":"{id}","name":"x"}}"#);
        assert_eq!(parse_id(body.as_bytes()).unwrap(), id);
        for body in [&br#"{"id":"../x"}"#[..], br#"{"id":""}"#, b"{}"] {
            assert!(matches!(parse_id(body), Err(FetchError::BadResponse(_))));
        }
    }

    #[test]
    fn invalid_username_rejected() {
        for name in ["", "abcdefghijklmnopq", "a b", "../x", "ñ"] {
            assert!(!validate_username(name), "{name:?}");
            assert!(matches!(fetch_skin(name), Err(FetchError::InvalidName)));
        }
        assert!(validate_username("a"));
        assert!(validate_username("Abc_123_456_7890"));
    }

    #[test]
    fn rejects_foreign_skin_host() {
        for url in [
            "https://evil.example/texture/a",
            "https://textures.minecraft.net.evil.example/a",
            "https://textures.minecraft.net@evil.example/a",
            "https://user@textures.minecraft.net/a",
            "https://textures.minecraft.net:8080/a",
            "ftp://textures.minecraft.net/a",
            "textures.minecraft.net",
            "/texture/a",
            "",
        ] {
            assert!(
                matches!(skin_url(url), Err(FetchError::BadResponse(_))),
                "{url:?}"
            );
        }
    }

    #[test]
    #[ignore = "uses the real Mojang API"]
    fn fetches_a_real_skin() {
        let (skin, _) = fetch_skin("Notch").unwrap();
        println!("arms: {:?}, size: {:?}", skin.arms, skin.img.dimensions());
    }
}
