use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use futures_util::stream;
use serde::Serialize;
use shared_kernel::UseCaseError;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinError;
use tracing::Instrument;
use utoipa::ToSchema;
use uuid::Uuid;

use super::conversation::ConversationMessageDto;
use crate::application::ports::{ChatSession, Subject};
use crate::application::usecases::ask::{Answer, AnswerEvent, AskRequest, AskResponse, AskUseCase};

const NO_ANSWER: &str = "A ajuda com IA não respondeu. Tente de novo em instantes.";
const REFUSED: &str = "A IA não respondeu a este pedido. Tente perguntar de outro jeito.";
const CUT: &str = "A resposta parou no meio. Tente de novo.";

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum AnswerSubjectDto {
    Contacts,
    Deals,
    FollowUps,
    Finance,
    Charges,
    Budgets,
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum AnswerEventDto {
    Started {
        conversation_id: Uuid,
        question: ConversationMessageDto,
    },
    Consulting {
        subject: AnswerSubjectDto,
    },
    Lines {
        text: String,
    },
    Done {
        answer: ConversationMessageDto,
        is_stored: bool,
    },
    Error {
        code: &'static str,
        message: String,
    },
}

type Asked = Result<Result<AskResponse, UseCaseError>, JoinError>;

impl From<AnswerEvent> for AnswerEventDto {
    fn from(event: AnswerEvent) -> Self {
        match event {
            AnswerEvent::Started {
                conversation_id,
                question,
            } => Self::Started {
                conversation_id,
                question: question.into(),
            },
            AnswerEvent::Consulting(subject) => Self::Consulting {
                subject: match subject {
                    Subject::Contacts => AnswerSubjectDto::Contacts,
                    Subject::Deals => AnswerSubjectDto::Deals,
                    Subject::FollowUps => AnswerSubjectDto::FollowUps,
                    Subject::Finance => AnswerSubjectDto::Finance,
                    Subject::Charges => AnswerSubjectDto::Charges,
                    Subject::Budgets => AnswerSubjectDto::Budgets,
                },
            },
            AnswerEvent::Lines(text) => Self::Lines { text },
        }
    }
}

impl From<Asked> for AnswerEventDto {
    fn from(asked: Asked) -> Self {
        let error = |code, message: &str| Self::Error {
            code,
            message: message.into(),
        };
        match asked {
            Ok(Ok(asked)) => match asked.answer {
                // Only a server that stops interrupts an answer somebody is still reading.
                Answer::Written { message, .. } if message.is_interrupted => {
                    error("answer_cut", CUT)
                }
                Answer::Written { message, is_stored } => Self::Done {
                    answer: message.into(),
                    is_stored,
                },
                Answer::Refused => error("answer_refused", REFUSED),
                Answer::Cut | Answer::Stopped => error("answer_cut", CUT),
            },
            // `Refused` is a wait for a lock that ran out. It says that nothing changed, and here the
            // question is already stored.
            Ok(Err(
                UseCaseError::ExternalService(_)
                | UseCaseError::Internal(_)
                | UseCaseError::Refused(_),
            ))
            | Err(_) => error("no_answer", NO_ANSWER),
            Ok(Err(refused)) => {
                let told = refused.body().error;
                error(told.code, &told.message)
            }
        }
    }
}

/// One JSON object in each line, until `done` or `error`. What fails before the question is
/// stored is an ordinary error of the API. The answer runs in a task of its own, so that closing
/// the response stops it and still keeps what had been shown. `stopping`, true when the server is
/// asked to stop, does the same and then ends the response.
pub async fn answer_lines(
    ask: Arc<AskUseCase>,
    session: Box<dyn ChatSession>,
    request: AskRequest,
    stopping: watch::Receiver<bool>,
) -> Result<Response, UseCaseError> {
    let (events, mut receiver) = mpsc::unbounded_channel();
    let answer = async move { ask.handle(&*session, request, &events).await };
    let task = tokio::spawn(answer.in_current_span());
    let Some(started) = receiver.recv().await else {
        return Err(match task.await {
            Ok(Err(error)) => error,
            _ => UseCaseError::Internal("the answer did not start".into()),
        });
    };
    let lines = stream::unfold(
        Some((Some(started), receiver, task, stopping)),
        |state| async move {
            let (started, mut receiver, task, mut stopping) = state?;
            let event = match started {
                Some(event) => Some(event),
                None => tokio::select! {
                    event = receiver.recv() => event,
                    () = asked_to_stop(&mut stopping) => {
                        receiver.close();
                        receiver.recv().await
                    }
                },
            };
            Some(match event {
                Some(event) => (line(&event.into()), Some((None, receiver, task, stopping))),
                None => (line(&task.await.into()), None),
            })
        },
    );
    let headers = [
        (CONTENT_TYPE, "application/x-ndjson"),
        (CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, Body::from_stream(lines)).into_response())
}

async fn asked_to_stop(stopping: &mut watch::Receiver<bool>) {
    if stopping.wait_for(|stopping| *stopping).await.is_err() {
        std::future::pending().await
    }
}

fn line(event: &AnswerEventDto) -> Result<String, Infallible> {
    let event = serde_json::to_string(event).unwrap_or_default();
    Ok(format!("{event}\n"))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use time::Duration;

    use super::*;

    const INTERNAL: &str = "invented internal text";

    fn last_line(asked: Asked) -> Value {
        let line = line(&asked.into()).unwrap();
        assert!(line.ends_with('\n') && !line.contains(INTERNAL), "{line}");
        serde_json::from_str(&line).unwrap()
    }

    #[tokio::test]
    async fn what_ends_an_answer_is_told_by_its_code_and_never_by_the_internal_text() {
        let ended = |answer| {
            Ok(Ok(AskResponse {
                conversation_id: Uuid::now_v7(),
                answer,
            }))
        };
        let crashed = tokio::spawn(async { panic!("{INTERNAL}") }).await;
        let limit = "O limite de uso da IA deste mês acabou. Ele volta em 01/01/2027.";
        for (asked, code, message) in [
            (ended(Answer::Refused), "answer_refused", REFUSED),
            (ended(Answer::Cut), "answer_cut", CUT),
            (ended(Answer::Stopped), "answer_cut", CUT),
            (
                Ok(Err(UseCaseError::ExternalService(INTERNAL.into()))),
                "no_answer",
                NO_ANSWER,
            ),
            (
                Ok(Err(UseCaseError::Internal(INTERNAL.into()))),
                "no_answer",
                NO_ANSWER,
            ),
            (crashed, "no_answer", NO_ANSWER),
            (
                Ok(Err(UseCaseError::LimitReached {
                    code: "monthly_limit_reached",
                    message: limit.into(),
                    retry_after: Some(Duration::DAY),
                })),
                "monthly_limit_reached",
                limit,
            ),
        ] {
            let expected = json!({ "type": "error", "code": code, "message": message });
            assert_eq!(last_line(asked), expected);
        }
    }

    #[test]
    fn what_ends_an_answer_after_it_started_never_says_that_nothing_changed() {
        for (error, expected) in [
            (UseCaseError::Refused("nada mudou".into()), "no_answer"),
            (UseCaseError::Internal("x".into()), "no_answer"),
            (UseCaseError::WorkspaceChanged, "workspace_changed"),
        ] {
            let ended: Asked = Ok(Err(error));
            let event = serde_json::to_value(AnswerEventDto::from(ended)).unwrap();
            assert_eq!(event["code"], expected, "{event}");
            assert!(!event.to_string().contains("nada mudou"), "{event}");
        }
    }
}
