//! ARDEのAPI。どの呼び出しも待つので、画面のスレッドからは呼ばない。

use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::RequestBuilder;
use ureq::http::Method;

use crate::config::{Card, Config};
use crate::i18n::Lang;

#[derive(Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub message: String,
    pub links: Vec<String>,
    pub vrc_name: String,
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

pub struct Api {
    agent: ureq::Agent,
    base: String,
    authorization: String,
}

impl Api {
    pub fn new(config: &Config) -> Api {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build();
        Api {
            agent: agent.into(),
            base: config.api.trim_end_matches('/').to_owned(),
            authorization: format!("Bearer {}", config.key),
        }
    }

    fn headers<B>(&self, request: RequestBuilder<B>) -> RequestBuilder<B> {
        request.header("authorization", &self.authorization)
    }

    fn send<T: DeserializeOwned>(&self, method: Method, path: &str, body: Option<Value>, invite: &str) -> Result<T, Error> {
        let url = format!("{}{path}", self.base);
        let response = match (method, body) {
            (Method::GET, _) => self.headers(self.agent.get(&url)).call(),
            (Method::PUT, Some(body)) => {
                let mut request = self.headers(self.agent.put(&url));
                if !invite.is_empty() {
                    request = request.header("x-invite-code", invite);
                }
                request.send_json(body)
            }
            (Method::POST, Some(body)) => self.headers(self.agent.post(&url)).send_json(body),
            (Method::DELETE, Some(body)) => self.headers(self.agent.delete(&url)).force_send_body().send_json(body),
            (Method::DELETE, None) => self.headers(self.agent.delete(&url)).call(),
            _ => self.headers(self.agent.post(&url)).send_empty(),
        };
        let mut response = response.map_err(|error| Error::Network(error.to_string()))?;
        let status = response.status();
        let text = response.body_mut().read_to_string().map_err(|error| Error::Network(error.to_string()))?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            let code = value["error"].as_str().map_or_else(|| status.as_u16().to_string(), str::to_owned);
            return Err(Error::Api(code));
        }
        serde_json::from_value(value).map_err(|error| Error::Network(error.to_string()))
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
