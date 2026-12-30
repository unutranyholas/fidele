//! The addresses that `plugin/hooks/tell.sh` and the command line ask.

use super::answers::{Answers, Author};
use super::http::{Request, Response};
use super::origin::is_local;
use crate::agents::hook::HookInput;
use crate::api::{AGENT, Event, Lines, Status, ToShow};
use anyhow::Result;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

#[derive(Deserialize)]
struct Session {
    session: String,
}

#[derive(Deserialize)]
struct Said {
    id: String,
    text: String,
    /// The reader when absent.
    author: Option<String>,
}

#[derive(Deserialize)]
struct StatusOf {
    id: String,
    status: Status,
}

#[derive(Deserialize)]
struct Moved {
    id: String,
    path: String,
    lines: Lines,
}

pub fn answer(answers: &Answers, request: &Request) -> Response {
    if !is_local(request.host.as_deref(), request.origin.as_deref()) {
        return Response {
            body: b"Only pages of this computer are answered.".to_vec(),
            ..Response::empty(403)
        };
    }

    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/api/about") => told(Ok(json!({ "root": answers.checkout().root() }))),
        ("GET", "/api/comments") => told(answers.comments()),
        ("POST", "/api/comments/reply") => asked(request, |Said { id, text, author }| {
            let is_agent = author.as_deref() == Some(AGENT);
            answers.reply(&id, &text, if is_agent { Author::Agent } else { Author::Reader })
        }),
        ("POST", "/api/comments/status") => {
            asked(request, |StatusOf { id, status }| answers.set_status(&id, status))
        }
        ("POST", "/api/comments/move") => {
            asked(request, |Moved { id, path, lines }| answers.move_thread(&id, &path, lines))
        }
        ("POST", "/api/agents/listen") => asked(request, |Session { session }| answers.listen(&session)),
        ("POST", "/api/agents/hook") => asked(request, |hook: HookInput| {
            Ok(match answers.hook(&hook) {
                Some(reason) => json!({ "decision": "block", "reason": reason }),
                None => json!({}),
            })
        }),
        ("GET", "/api/docs/broken") => told(answers.broken_links()),
        ("POST", "/api/show") => asked(request, |what: ToShow| Ok(json!({ "shown": answers.show(&what)? }))),
        ("POST", "/api/front") => told(Ok(json!({ "shown": answers.events.publish(&Event::Front) }))),
        _ => Response::empty(404),
    }
}

fn asked<A: DeserializeOwned, T: Serialize>(
    request: &Request,
    answer: impl FnOnce(A) -> Result<T>,
) -> Response {
    match serde_json::from_slice(&request.body) {
        Ok(asked) => told(answer(asked)),
        Err(error) => {
            eprintln!("{} was asked wrongly: {error}", request.path);
            Response::empty(400)
        }
    }
}

fn told<T: Serialize>(answer: Result<T>) -> Response {
    let written = answer.and_then(|answer| Ok(serde_json::to_vec(&answer)?));

    let (status, body) = match written {
        Ok(body) => (200, body),
        Err(error) => {
            let refused = json!({ "_tag": "Refused", "message": format!("{error:#}") });
            (400, refused.to_string().into_bytes())
        }
    };

    Response { status, content_type: "application/json", body }
}
