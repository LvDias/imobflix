use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ask::spend::{Payer, reserve, settle};
use crate::application::ports::{ChatTools, Model, ReplyEnd, Told, Turn};
use crate::application::repositories::traits::SpendRepository;
use crate::context::AssistantConfig;

pub const REFUSED: &str = "A IA não respondeu a este pedido. Tente perguntar de outro jeito.";
const TEXT_MAX: usize = 2_000;
/// Below the 60 seconds that the Caddyfile waits for the headers of an answer.
const LIMIT: Duration = Duration::from_secs(50);

#[derive(Clone, Copy)]
pub enum ImprovedField {
    Presentation,
    Experience,
}

pub struct ImproveTextRequest {
    pub field: ImprovedField,
    pub text: String,
}

#[derive(Debug, PartialEq)]
pub struct ImproveTextResponse {
    pub text: String,
}

/// Only the text that the person typed goes, so it asks neither for the choice of the owner nor
/// for the acceptance of the chat.
pub struct ImproveTextUseCase {
    pub(crate) config: Option<AssistantConfig>,
    pub(crate) spend_repository: Arc<dyn SpendRepository>,
    pub(crate) tools: Arc<dyn ChatTools>,
    pub(crate) model: Arc<dyn Model>,
}

impl ImproveTextUseCase {
    /// `stopping` ends when the server is asked to stop.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ImproveTextRequest,
        stopping: impl Future<Output = ()> + Send,
    ) -> Result<ImproveTextResponse, UseCaseError> {
        let config = AssistantConfig::require(self.config.as_ref(), actor.workspace_id())?;
        actor.require_change()?;
        let text = request.text.trim();
        let invalid = |message| Err(UseCaseError::validation("text", message));
        if text.is_empty() {
            return invalid("Escreva o texto.");
        }
        if text.chars().count() > TEXT_MAX {
            return invalid("O texto passa de 2.000 caracteres. Envie um menor.");
        }
        if self.tools.hide_numbers(text) != text {
            return invalid("Tire o CPF ou o CNPJ do texto e tente de novo.");
        }
        let field = match request.field {
            ImprovedField::Presentation => "presentation",
            ImprovedField::Experience => "experience",
        };
        let turns = [Turn::Person(
            json!({ "field": field, "text": text }).to_string(),
        )];
        let payer = Payer {
            workspace_id: actor.workspace_id(),
            user_id: actor.user_id(),
            answer_id: Uuid::now_v7(),
        };
        let (spend, model) = (self.spend_repository.as_ref(), self.model.as_ref());
        let call = reserve(spend, config, model, payer, &turns, false).await?;
        let mut usage = None;
        let mut on_told = |told: Told<'_>| {
            if let Told::Usage(told) = told {
                usage = Some(told);
            }
        };
        let reply = tokio::select! {
            reply = model.reply(&turns, false, &mut on_told) => Some(reply),
            () = stopping => None,
            () = tokio::time::sleep(LIMIT) => None,
        };
        if matches!(&reply, Some(Err(error)) if error.is_free) {
            settle(spend, &call, 0, None).await;
        } else if let Some(usage) = usage {
            settle(spend, &call, model.price(usage), Some(usage)).await;
        }
        let unusable = |reason: &str| Err(UseCaseError::ExternalService(reason.into()));
        let reply = match reply {
            None => return unusable("the improved text did not come in time"),
            Some(reply) => reply.map_err(|error| UseCaseError::ExternalService(error.reason))?,
        };
        let improved = reply.text.trim();
        match reply.end {
            ReplyEnd::Refused => Err(UseCaseError::LimitReached {
                code: "answer_refused",
                message: REFUSED.into(),
                retry_after: None,
            }),
            ReplyEnd::Complete if !improved.is_empty() && improved.chars().count() <= TEXT_MAX => {
                Ok(ImproveTextResponse {
                    text: improved.into(),
                })
            }
            _ => unusable("the improved text cannot be used"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{LazyLock, Mutex};

    use async_trait::async_trait;
    use serde_json::Value;
    use shared_kernel::Channel;
    use tracing::Dispatch;
    use tracing::instrument::WithSubscriber;
    use tracing::subscriber::NoSubscriber;

    use super::*;
    use crate::application::ports::{ModelError, ModelReply, OnTold, Subject, ToolAnswer};
    use crate::application::repositories::fakes::InMemorySpendRepository;
    use crate::context::Workspaces;
    use crate::enterprise::entities::{Ceilings, Usage};

    const TEXT: &str = "Trabalho com imoveis a dez ano";
    const BETTER: &str = "Trabalho com imóveis há dez anos.";

    static SECOND_DISPATCH: LazyLock<Dispatch> =
        LazyLock::new(|| Dispatch::new(NoSubscriber::new()));

    struct NoTools;

    #[async_trait]
    impl ChatTools for NoTools {
        async fn call(&self, _: &Actor, _: &str, _: &Value) -> Option<ToolAnswer> {
            None
        }

        fn subject(&self, _: &str) -> Option<Subject> {
            None
        }

        fn hide_numbers(&self, text: &str) -> String {
            text.replace("52998224725", "[CPF oculto]")
        }
    }

    /// Without a reply it says what it read and never ends.
    struct Script {
        reply: Option<Result<ModelReply, ModelError>>,
        asked: Mutex<Vec<(Vec<Turn>, bool)>>,
    }

    #[async_trait]
    impl Model for Script {
        async fn reply(
            &self,
            turns: &[Turn],
            may_use_tools: bool,
            on_told: &mut OnTold<'_>,
        ) -> Result<ModelReply, ModelError> {
            self.asked
                .lock()
                .unwrap()
                .push((turns.to_vec(), may_use_tools));
            let mut usage = Usage {
                input: 1,
                ..Default::default()
            };
            on_told(Told::Usage(usage));
            let Some(reply) = &self.reply else {
                return std::future::pending().await;
            };
            if reply.is_ok() {
                usage.output = Some(2);
                on_told(Told::Usage(usage));
            }
            reply.clone()
        }

        fn most(&self, _: &[Turn], _: bool) -> Result<i64, UseCaseError> {
            Ok(10)
        }

        fn price(&self, usage: Usage) -> i64 {
            usage.input + usage.output.unwrap_or(5)
        }

        fn name(&self) -> &'static str {
            "invented-model"
        }
    }

    struct Scene {
        actor: Actor,
        spend: Arc<InMemorySpendRepository>,
        model: Arc<Script>,
        improve: ImproveTextUseCase,
    }

    fn scene(reply: Option<Result<ModelReply, ModelError>>) -> Scene {
        let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], Channel::Web);
        let spend = Arc::new(InMemorySpendRepository::default());
        let model = Arc::new(Script {
            reply,
            asked: Mutex::default(),
        });
        let improve = ImproveTextUseCase {
            config: Some(AssistantConfig {
                workspaces: Workspaces::Only(vec![actor.workspace_id()]),
                ceilings: Ceilings::ROOMY,
            }),
            spend_repository: spend.clone(),
            tools: Arc::new(NoTools),
            model: model.clone(),
        };
        Scene {
            actor,
            spend,
            model,
            improve,
        }
    }

    impl Scene {
        async fn improve(&self, text: &str) -> Result<ImproveTextResponse, UseCaseError> {
            let request = ImproveTextRequest {
                field: ImprovedField::Experience,
                text: text.into(),
            };
            let never = std::future::pending();
            self.improve.handle(&self.actor, request, never).await
        }

        fn sent(&self) -> usize {
            self.model.asked.lock().unwrap().len()
        }
    }

    fn says(text: &str, end: ReplyEnd) -> Option<Result<ModelReply, ModelError>> {
        Some(Ok(ModelReply {
            blocks: vec![],
            text: text.into(),
            tool_uses: vec![],
            end,
        }))
    }

    #[tokio::test]
    async fn the_text_goes_alone_as_data_and_is_charged_what_it_cost() {
        let scene = scene(says(&format!("{BETTER}\n"), ReplyEnd::Complete));
        let improved = scene.improve(&format!(" {TEXT} ")).await.unwrap();
        assert_eq!(improved.text, BETTER);
        let sent = json!({ "field": "experience", "text": TEXT }).to_string();
        let expected = [(vec![Turn::Person(sent)], false)];
        assert_eq!(*scene.model.asked.lock().unwrap(), expected);
        assert_eq!(scene.spend.charged(), [Some(3)]);
    }

    #[tokio::test]
    async fn a_text_that_cannot_go_is_refused_before_any_reserve() {
        let scene = scene(says(BETTER, ReplyEnd::Complete));
        for text in [" ", &"é".repeat(2_001), "Meu CPF é 52998224725"] {
            let refused = scene.improve(text).await;
            assert!(matches!(refused, Err(UseCaseError::Validation { .. })));
        }
        assert_eq!((scene.sent(), scene.spend.charged()), (0, vec![]));
        scene.improve(&"é".repeat(2_000)).await.unwrap();
    }

    #[tokio::test]
    async fn it_does_not_exist_without_the_key_or_out_of_the_list() {
        let mut scene = scene(says(BETTER, ReplyEnd::Complete));
        let elsewhere = AssistantConfig {
            workspaces: Workspaces::Only(vec![Uuid::now_v7()]),
            ceilings: Ceilings::ROOMY,
        };
        for config in [None, Some(elsewhere)] {
            scene.improve.config = config;
            let refused = scene.improve(TEXT).await;
            assert!(matches!(refused, Err(UseCaseError::NotFound(_))));
        }
        assert_eq!((scene.sent(), scene.spend.charged()), (0, vec![]));
    }

    #[tokio::test]
    async fn an_answer_that_is_not_a_whole_text_never_comes_back_and_is_charged() {
        for (text, end) in [
            (BETTER, ReplyEnd::Cut),
            (BETTER, ReplyEnd::Tools),
            (" \n", ReplyEnd::Complete),
            (&"é".repeat(2_001), ReplyEnd::Complete),
        ] {
            let scene = scene(says(text, end));
            let failed = scene.improve(TEXT).await;
            assert!(matches!(failed, Err(UseCaseError::ExternalService(_))));
            assert_eq!(scene.spend.charged(), [Some(3)], "{end:?}");
        }
        let refusing = scene(says(BETTER, ReplyEnd::Refused));
        let refused = refusing.improve(TEXT).await.unwrap_err();
        assert_eq!(refused.status(), 409);
        let told = refused.body().error;
        assert_eq!(
            (told.code, told.message.as_str()),
            ("answer_refused", REFUSED)
        );
        assert_eq!(refusing.spend.charged(), [Some(3)]);
    }

    #[tokio::test]
    async fn a_failure_costs_what_the_model_told_and_nothing_when_it_is_free() {
        for (is_free, charged) in [(true, 0), (false, 6)] {
            let reason = "the model is down".into();
            let scene = scene(Some(Err(ModelError { reason, is_free })));
            let failed = scene.improve(TEXT).await;
            assert!(matches!(failed, Err(UseCaseError::ExternalService(_))));
            assert_eq!(scene.spend.charged(), [Some(charged)]);
        }
    }

    #[tokio::test]
    async fn a_server_that_stops_does_not_wait_for_the_model() {
        let scene = scene(None);
        let request = ImproveTextRequest {
            field: ImprovedField::Presentation,
            text: TEXT.into(),
        };
        let stopping = tokio::time::sleep(Duration::from_millis(20));
        let stopped = scene.improve.handle(&scene.actor, request, stopping).await;
        assert!(matches!(stopped, Err(UseCaseError::ExternalService(_))));
        assert_eq!(scene.spend.charged(), [Some(6)]);
    }

    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Logs {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_ceiling_stops_it_before_the_model_and_no_log_has_a_text() {
        LazyLock::force(&SECOND_DISPATCH);
        let mut scene = scene(says(BETTER, ReplyEnd::Complete));
        let ceilings = Ceilings {
            everyone: 100,
            account: 12,
        };
        scene.improve.config.as_mut().unwrap().ceilings = ceilings;
        let logs = Logs::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        let refused = async {
            scene.improve(TEXT).await.unwrap();
            scene.improve(TEXT).await.unwrap_err()
        };
        let refused = refused.with_subscriber(subscriber).await;
        assert_eq!(refused.status(), 429);
        assert_eq!(refused.body().error.code, "monthly_limit_reached");
        assert_eq!((scene.sent(), scene.spend.charged()), (1, vec![Some(3)]));
        let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
        assert!(logs.contains("a limit of the chat was reached"), "{logs}");
        assert!(!logs.contains(TEXT) && !logs.contains(BETTER), "{logs}");
    }
}
