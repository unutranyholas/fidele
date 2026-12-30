//! Requests of the command line to the window of a checkout.

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::time::Duration;
use ureq::http::Response;
use ureq::{Body, BodyWithConfig};

/// An address left by a window that is gone may belong to a program that says nothing.
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct Http {
    address: String,
    agent: ureq::Agent,
}

/// Whose window answers at an address.
#[derive(Deserialize)]
pub struct About {
    pub root: String,
}

#[derive(Deserialize)]
struct Refused {
    message: String,
}

impl Http {
    pub fn at(address: &str) -> Self {
        // Without the reader's proxy, which knows nothing of this computer's own ports.
        let config = ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build();
        let agent = config.into();
        Self { address: address.to_owned(), agent }
    }

    pub fn about(&self) -> Result<About> {
        let request = self.agent.get(self.url("about")).config().timeout_global(Some(PATIENCE)).build();
        Ok(self.answer(request.call())?.read_json()?)
    }

    pub fn post<T: DeserializeOwned>(&self, what: &str, body: &impl Serialize) -> Result<T> {
        Ok(self.answer(self.agent.post(self.url(what)).send_json(body))?.read_json()?)
    }

    pub fn get<T: DeserializeOwned>(&self, what: &str, query: &[(&str, &str)]) -> Result<T> {
        let answer = self.agent.get(self.url(what)).query_pairs(query.iter().copied()).call();
        Ok(self.answer(answer)?.read_json()?)
    }

    fn url(&self, what: &str) -> String {
        format!("{}/api/{what}", self.address)
    }

    fn answer(&self, answer: Result<Response<Body>, ureq::Error>) -> Result<BodyWithConfig<'static>> {
        let answer = answer.with_context(|| format!("Fidele doesn't answer at {}", self.address))?;
        let failed = !answer.status().is_success();
        // A file may be larger than the 10 MB ureq reads by default.
        let body = answer.into_body().into_with_config().limit(200 * 1024 * 1024);

        if failed {
            bail!(body.read_json::<Refused>()?.message);
        }

        Ok(body)
    }
}
