//! ARDEのAPI。どの呼び出しも待つので、画面のスレッドからは呼ばない。

use std::fmt;
use std::ops::Deref;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use ureq::Body;
use ureq::http::{Method, Request, Response};

use crate::config::{Card, Config, hex};
use crate::i18n::Lang;

#[derive(Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    #[serde(flatten)]
    pub card: Card,
    pub vrc_name: String,
    pub photo: Option<String>,
}

impl Deref for Profile {
    type Target = Card;

    fn deref(&self) -> &Card {
        &self.card
    }
}

#[derive(Deserialize, Clone)]
pub struct Encounter {
    pub id: i64,
    pub at: String,
    pub card: Profile,
}

#[derive(Deserialize, Clone)]
pub struct Block {
    pub id: i64,
    pub name: String,
}

#[derive(Clone)]
pub enum Error {
    /// APIが返したエラー名
    Api(String),
    Network(String),
}

/// 画面では選んだ言語で表示する。これはコンソール用
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&Lang::Ja.strings().error(self))
    }
}

/// ビルド時に決まる接続先と署名鍵(build.rs)
const BASE: &str = env!("ARDE_API_URL");
const APP_KEY: &str = env!("ARDE_APP_KEY");
const MAX_PHOTO_RESPONSE: u64 = 8 * 1024 * 1024;

/// サーバー(api/src/index.ts の署名の確認)と同じ組み立て方
fn sign(app_key: &str, method: &str, path: &str, time: u64, key: &str, body: &[u8]) -> String {
    let message = format!("{method}\n{path}\n{time}\n{}\n{}", hex(&Sha256::digest(key)), hex(&Sha256::digest(body)));
    let mut mac = Hmac::<Sha256>::new_from_slice(app_key.as_bytes()).expect("HMACは任意の長さの鍵を使える");
    mac.update(message.as_bytes());
    hex(&mac.finalize().into_bytes())
}

fn network(error: impl fmt::Display) -> Error {
    Error::Network(error.to_string())
}

pub struct Api {
    agent: ureq::Agent,
    key: String,
}

impl Api {
    pub fn new(config: &Config) -> Api {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build();
        Api { agent: agent.into(), key: config.key.clone() }
    }

    fn send<T: DeserializeOwned>(&self, method: Method, path: &str, body: Option<Value>, invite: &str) -> Result<T, Error> {
        let body = body.map(|body| ("application/json", body.to_string().into_bytes()));
        let mut response = self.call(method, path, body, invite)?;
        if response.status() == 204 {
            return serde_json::from_value(Value::Null).map_err(network);
        }
        let text = response.body_mut().read_to_string().map_err(network)?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        serde_json::from_value(value).map_err(network)
    }

    fn call(&self, method: Method, path: &str, body: Option<(&str, Vec<u8>)>, invite: &str) -> Result<Response<Body>, Error> {
        // 署名した内容と同じバイト列を送る
        let (kind, body) = body.unwrap_or_default();
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let mut request = Request::builder()
            .uri(format!("{}{path}", BASE.trim_end_matches('/')))
            .header("authorization", format!("Bearer {}", self.key))
            .header("x-arde-time", time.to_string())
            .header("x-arde-signature", sign(APP_KEY, method.as_str(), path, time, &self.key, &body))
            .method(method);
        if !invite.is_empty() {
            request = request.header("x-invite-code", invite);
        }
        let response = if body.is_empty() {
            request.body(()).map(|request| self.agent.run(request))
        } else {
            request.header("content-type", kind).body(body).map(|request| self.agent.run(request))
        };
        let mut response = response.map_err(network)?.map_err(network)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.body_mut().read_to_string().map_err(network)?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let code = value["error"].as_str().map_or_else(|| status.as_u16().to_string(), str::to_owned);
        Err(Error::Api(code))
    }

    fn photo(&self, path: &str) -> Result<Vec<u8>, Error> {
        let mut response = self.call(Method::GET, path, None, "")?;
        response.body_mut().with_config().limit(MAX_PHOTO_RESPONSE).read_to_vec().map_err(network)
    }

    pub fn put_photo(&self, jpeg: &[u8]) -> Result<(), Error> {
        self.call(Method::PUT, "/v1/card/photo", Some(("image/jpeg", jpeg.to_vec())), "").map(drop)
    }

    pub fn delete_photo(&self) -> Result<(), Error> {
        self.send(Method::DELETE, "/v1/card/photo", None, "")
    }

    pub fn own_photo(&self) -> Result<Vec<u8>, Error> {
        self.photo("/v1/card/photo")
    }

    pub fn encounter_photo(&self, id: i64) -> Result<Vec<u8>, Error> {
        self.photo(&format!("/v1/encounters/{id}/photo"))
    }

    pub fn put_card(&self, card: &Card, invite: &str) -> Result<(), Error> {
        self.send::<Value>(Method::PUT, "/v1/card", Some(json!(card)), invite).map(drop)
    }

    pub fn delete_card(&self) -> Result<(), Error> {
        self.send(Method::DELETE, "/v1/card", None, "")
    }

    /// 同じ room の相手が現れるまで待つ
    pub fn exchange(&self, room: &str, vrc_name: &str) -> Result<Profile, Error> {
        #[derive(Deserialize)]
        struct Matched {
            partner: Profile,
        }
        let body = json!({ "room": room, "vrcName": vrc_name });
        self.send::<Matched>(Method::POST, "/v1/exchange", Some(body), "").map(|matched| matched.partner)
    }

    pub fn cancel(&self, room: &str) -> Result<(), Error> {
        self.send(Method::DELETE, "/v1/exchange", Some(json!({ "room": room })), "")
    }

    pub fn encounters(&self) -> Result<Vec<Encounter>, Error> {
        #[derive(Deserialize)]
        struct List {
            encounters: Vec<Encounter>,
        }
        self.send::<List>(Method::GET, "/v1/encounters", None, "").map(|list| list.encounters)
    }

    pub fn delete_encounter(&self, id: i64) -> Result<(), Error> {
        self.send(Method::DELETE, &format!("/v1/encounters/{id}"), None, "")
    }

    pub fn block(&self, encounter: i64) -> Result<(), Error> {
        self.send(Method::POST, &format!("/v1/encounters/{encounter}/block"), None, "")
    }

    pub fn blocks(&self) -> Result<Vec<Block>, Error> {
        #[derive(Deserialize)]
        struct List {
            blocks: Vec<Block>,
        }
        self.send::<List>(Method::GET, "/v1/blocks", None, "").map(|list| list.blocks)
    }

    pub fn unblock(&self, id: i64) -> Result<(), Error> {
        self.send(Method::DELETE, &format!("/v1/blocks/{id}"), None, "")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::config::Palette;

    #[test]
    fn 相手の名刺は足りない項目を既定値で読む() {
        let old = json!({ "id": "abc", "name": "n", "vrcName": "v" });
        let profile: super::Profile = serde_json::from_value(old).unwrap();
        assert_eq!((profile.name.as_str(), profile.vrc_name.as_str(), profile.photo.as_deref()), ("n", "v", None));
        assert_eq!(profile.palette, Palette::Cyan);
        let new = json!({ "name": "n", "palette": "mint", "photo": "ab", "weekday": { "start": 1, "end": 2 } });
        let profile: super::Profile = serde_json::from_value(new).unwrap();
        assert_eq!((profile.palette, profile.photo.as_deref()), (Palette::Mint, Some("ab")));
        assert_eq!(profile.weekday.map(|hours| hours.end), Some(2));
    }

    /// サーバー側と同じ値になることを確かめる(期待値は Node の crypto で計算したもの)
    #[test]
    fn signature_matches_the_server() {
        assert_eq!(super::sign("app", "PUT", "/v1/card", 1_700_000_000, "key", b"{}"), "53c09636abe32b6d397f6d985d03e03774223399f264f076652b57df0d481140");
    }
}