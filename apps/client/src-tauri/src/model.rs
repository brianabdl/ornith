use serde::{Deserialize, Serialize};

/// A saved server. Holds no secrets: passwords and tokens are asked for when needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub name: String,
    pub address: String,
    pub port: u16,
    pub user: String,
    pub group: Group,
    pub sign_in: SignIn,
    pub route: Vec<HostStop>,
    pub on_connect: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Group {
    Production,
    Staging,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SignIn {
    Automatic,
    Key { path: String },
    Password,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HostStop {
    Jump {
        host_id: String,
    },
    Socks5 {
        host: String,
        port: u16,
    },
    HttpProxy {
        host: String,
        port: u16,
    },
    Cloudflare {
        hostname: String,
        token_id: Option<String>,
    },
}

/// A saved command. Pasting it never presses Enter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub name: String,
    pub command: String,
}
