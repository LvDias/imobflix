use std::convert::Infallible;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use futures_util::stream;
use serde::Serialize;
use shared_kernel::UseCaseError;
use tokio::sync::mpsc;
use tokio::task::JoinError;
use uuid::Uuid;

use super::conversation::ConversationMessageDto;
use crate::application::ports::{ChatSession, Subject};
use crate::application::usecases::ask::{Answer, AnswerEvent, AskRequest, AskResponse, AskUseCase};

const NO_ANSWER: &str = "A ajuda com IA não respondeu. Tente de novo em instantes.";
const REFUSED: &str = "A IA não respondeu a este pedido. Tente perguntar de outro jeito.";
const CUT: &str = "A resposta parou no meio. Tente de novo.";

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum SubjectDto {
    Contacts,
    Deals,
    FollowUps,
    Finance,
    Charges,
    Budgets,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AnswerEventDto {
    Started {
        conversation_id: Uuid,
        question: ConversationMessageDto,
    },
    Consulting {
        subject: SubjectDto,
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
                    Subject::Contacts => SubjectDto::Contacts,
                    Subject::Deals => SubjectDto::Deals,
                    Subject::FollowUps => SubjectDto::FollowUps,
                    Subject::Finance => SubjectDto::Finance,
                    Subject::Charges => SubjectDto::Charges,
                    Subject::Budgets => SubjectDto::Budgets,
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
/// the response stops it and still keeps what had been shown.
pub async fn answer_lines(
    ask: AskUseCase,
    session: impl ChatSession + 'static,
    request: AskRequest,
) -> Result<Response, UseCaseError> {
    let (events, mut receiver) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move { ask.handle(&session, request, &events).await });
    let Some(started) = receiver.recv().await else {
        return Err(match task.await {
            Ok(Err(error)) => error,
            _ => UseCaseError::Internal("the answer did not start".into()),
        });
    };
    let lines = stream::unfold(Some((Some(started), receiver, task)), |state| async move {
        let (started, mut receiver, task) = state?;
        let event = match started {
            Some(event) => Some(event),
            None => receiver.recv().await,
        };
        Some(match event {
            Some(event) => (line(&event.into()), Some((None, receiver, task))),
            None => (line(&task.await.into()), None),
        })
    });
    let headers = [
        (CONTENT_TYPE, "application/x-ndjson"),
        (CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, Body::from_stream(lines)).into_response())
}

fn line(event: &AnswerEventDto) -> Result<String, Infallible> {
    let event = serde_json::to_string(event).unwrap_or_default();
    Ok(format!("{event}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
