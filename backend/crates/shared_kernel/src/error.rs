use std::error::Error;

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use time::Duration;
use utoipa::ToSchema;

/// Only comes where the code limits the wait with `lock_timeout`.
const LOCK_NOT_AVAILABLE: &str = "55P03";
const UNSTORABLE_TEXT: [&str; 2] = ["22021", "22P05"];
/// Data exceptions: the message of the database may repeat the value that it refused.
const REFUSED_VALUE: &str = "22";

#[derive(Debug, thiserror::Error)]
pub enum UseCaseError {
    #[error("validation failed on {field:?}: {message}")]
    Validation {
        field: Option<String>,
        message: String,
    },
    #[error("code invalid")]
    CodeInvalid,
    #[error("code expired")]
    CodeExpired,
    #[error("code blocked")]
    CodeBlocked,
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    #[error("workspace required")]
    WorkspaceRequired,
    #[error("workspace choice required")]
    WorkspaceChoiceRequired,
    #[error("workspace changed")]
    WorkspaceChanged,
    #[error("invitation changed")]
    InvitationChanged,
    #[error("account suspended")]
    AccountSuspended,
    #[error("commission changed")]
    CommissionChanged,
    #[error("terms outdated")]
    TermsOutdated,
    #[error("agency unavailable")]
    AgencyUnavailable,
    #[error("sign-up closed")]
    SignUpClosed,
    #[error("two-factor required")]
    TwoFactorRequired,
    #[error("platform entry required")]
    PlatformEntryRequired,
    #[error("page outdated")]
    PageOutdated,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("refused: {0}")]
    Refused(String),
    #[error("rate limited")]
    RateLimited { retry_after: Duration },
    #[error("busy")]
    Busy { retry_after: Duration },
    #[error("the body took too long to arrive")]
    BodyTooSlow,
    #[error("daily limit reached")]
    DailyLimitReached { retry_after: Duration },
    #[error("sending unavailable")]
    SendingUnavailable { retry_after: Duration },
    /// Without `retry_after`, waiting does not help.
    #[error("limit reached: {code}")]
    LimitReached {
        code: &'static str,
        message: String,
        retry_after: Option<Duration>,
    },
    #[error("external service failed: {0}")]
    ExternalService(String),
    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: &'static str,
    pub message: String,
    pub field: Option<String>,
}

impl UseCaseError {
    pub fn validation(field: &str, message: &str) -> Self {
        UseCaseError::Validation {
            field: Some(field.to_string()),
            message: message.to_string(),
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            UseCaseError::Validation { .. }
            | UseCaseError::PageOutdated
            | UseCaseError::CodeInvalid
            | UseCaseError::CodeExpired
            | UseCaseError::CodeBlocked => StatusCode::UNPROCESSABLE_ENTITY,
            UseCaseError::Unauthorized => StatusCode::UNAUTHORIZED,
            UseCaseError::Forbidden
            | UseCaseError::WorkspaceRequired
            | UseCaseError::AccountSuspended
            | UseCaseError::TermsOutdated
            | UseCaseError::AgencyUnavailable
            | UseCaseError::SignUpClosed
            | UseCaseError::TwoFactorRequired
            | UseCaseError::PlatformEntryRequired
            | UseCaseError::WorkspaceChoiceRequired => StatusCode::FORBIDDEN,
            UseCaseError::NotFound(_) => StatusCode::NOT_FOUND,
            UseCaseError::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            UseCaseError::Conflict(_)
            | UseCaseError::Refused(_)
            | UseCaseError::WorkspaceChanged
            | UseCaseError::InvitationChanged
            | UseCaseError::CommissionChanged
            | UseCaseError::LimitReached {
                retry_after: None, ..
            } => StatusCode::CONFLICT,
            UseCaseError::RateLimited { .. }
            | UseCaseError::DailyLimitReached { .. }
            | UseCaseError::SendingUnavailable { .. }
            | UseCaseError::LimitReached {
                retry_after: Some(_),
                ..
            } => StatusCode::TOO_MANY_REQUESTS,
            UseCaseError::Busy { .. } => StatusCode::SERVICE_UNAVAILABLE,
            UseCaseError::BodyTooSlow => StatusCode::REQUEST_TIMEOUT,
            UseCaseError::ExternalService(_) => StatusCode::BAD_GATEWAY,
            UseCaseError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn retry_after_seconds(&self) -> Option<i64> {
        match self {
            UseCaseError::RateLimited { retry_after }
            | UseCaseError::Busy { retry_after }
            | UseCaseError::DailyLimitReached { retry_after }
            | UseCaseError::SendingUnavailable { retry_after }
            | UseCaseError::LimitReached {
                retry_after: Some(retry_after),
                ..
            } => {
                let round_up = i64::from(retry_after.subsec_nanoseconds() > 0);
                Some(retry_after.whole_seconds().saturating_add(round_up).max(1))
            }
            _ => None,
        }
    }

    pub fn body(&self) -> ErrorBody {
        let (code, message, field) = match self {
            UseCaseError::Validation { field, message } => {
                ("validation_error", message.clone(), field.clone())
            }
            UseCaseError::CodeInvalid => (
                "code_invalid",
                "Código incorreto. Confira e tente de novo.".into(),
                Some("code".into()),
            ),
            UseCaseError::CodeExpired => (
                "code_expired",
                "Este código expirou. Peça um novo.".into(),
                Some("code".into()),
            ),
            UseCaseError::CodeBlocked => (
                "code_blocked",
                "Código bloqueado por excesso de tentativas. Peça um novo.".into(),
                Some("code".into()),
            ),
            UseCaseError::Unauthorized => {
                ("unauthorized", "Faça login para continuar.".into(), None)
            }
            UseCaseError::Forbidden => (
                "forbidden",
                "Você não tem permissão para esta ação.".into(),
                None,
            ),
            UseCaseError::WorkspaceRequired => (
                "workspace_required",
                "Crie sua conta para continuar.".into(),
                None,
            ),
            UseCaseError::WorkspaceChoiceRequired => (
                "workspace_choice_required",
                "Escolha a conta para continuar.".into(),
                None,
            ),
            UseCaseError::WorkspaceChanged => (
                "workspace_changed",
                "A conta ativa mudou em outra aba. Atualize a página para continuar.".into(),
                None,
            ),
            UseCaseError::InvitationChanged => (
                "invitation_changed",
                "Outro convite foi aberto em outra aba. Confira o convite antes de aceitar.".into(),
                None,
            ),
            UseCaseError::AccountSuspended => (
                "account_suspended",
                "Esta conta está suspensa. Fale com o suporte.".into(),
                None,
            ),
            UseCaseError::CommissionChanged => (
                "commission_changed",
                "Nada foi importado: uma comissão que você escolheu mudou no livro. Escolha a comissão de novo e importe.".into(),
                None,
            ),
            UseCaseError::TermsOutdated => (
                "terms_outdated",
                "Os Termos de uso e a Política de privacidade mudaram. Aceite a versão nova para continuar.".into(),
                None,
            ),
            UseCaseError::AgencyUnavailable => (
                "agency_unavailable",
                "A conta de imobiliária ainda não está disponível.".into(),
                None,
            ),
            UseCaseError::SignUpClosed => (
                "sign_up_closed",
                "O cadastro está fechado no momento. Se você recebeu um convite, abra o link do e-mail neste navegador.".into(),
                None,
            ),
            UseCaseError::TwoFactorRequired => (
                "two_factor_required",
                "Sua verificação em duas etapas mudou ou está desligada. Fale com quem cuida da equipe.".into(),
                None,
            ),
            UseCaseError::PlatformEntryRequired => (
                "platform_entry_required",
                "Sua entrada terminou. Confirme que é você para continuar.".into(),
                None,
            ),
            UseCaseError::PageOutdated => (
                "page_outdated",
                "Atualize a página para continuar.".into(),
                None,
            ),
            UseCaseError::NotFound(_) => ("not_found", "Registro não encontrado.".into(), None),
            UseCaseError::MethodNotAllowed => (
                "method_not_allowed",
                "Operação não permitida neste endereço.".into(),
                None,
            ),
            UseCaseError::Conflict(_) => (
                "conflict",
                "O registro foi alterado ou já existe. Atualize e tente novamente.".into(),
                None,
            ),
            UseCaseError::Refused(message) => ("refused", message.clone(), None),
            UseCaseError::RateLimited { .. } => (
                "rate_limited",
                "Muitas tentativas. Aguarde um pouco e tente de novo.".into(),
                None,
            ),
            UseCaseError::Busy { .. } => (
                "server_busy",
                "Há muitos pedidos agora. Tente de novo em alguns instantes.".into(),
                None,
            ),
            UseCaseError::BodyTooSlow => (
                "body_too_slow",
                "O envio demorou demais. Tente de novo com uma internet melhor.".into(),
                None,
            ),
            UseCaseError::DailyLimitReached { .. } => (
                "daily_limit_reached",
                "Você atingiu o limite de hoje. Tente de novo amanhã.".into(),
                None,
            ),
            UseCaseError::SendingUnavailable { .. } => (
                "sending_unavailable",
                "O envio de códigos está indisponível no momento. Tente de novo mais tarde.".into(),
                None,
            ),
            UseCaseError::LimitReached { code, message, .. } => (*code, message.clone(), None),
            UseCaseError::ExternalService(_) => (
                "external_service_error",
                "Um serviço externo falhou. Tente novamente em instantes.".into(),
                None,
            ),
            UseCaseError::Internal(_) => (
                "internal_error",
                "Erro interno. Tente novamente em instantes.".into(),
                None,
            ),
        };
        ErrorBody {
            error: ErrorDetail {
                code,
                message,
                field,
            },
        }
    }
}

impl From<sqlx::Error> for UseCaseError {
    fn from(error: sqlx::Error) -> Self {
        let code = error.as_database_error().and_then(|error| error.code());
        if code
            .as_ref()
            .is_some_and(|code| UNSTORABLE_TEXT.contains(&code.as_ref()))
        {
            return UseCaseError::Validation {
                field: None,
                message: "Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.".into(),
            };
        }
        if code.as_ref().is_some_and(|code| code == LOCK_NOT_AVAILABLE) {
            // A 409 is not logged, and a lock that never ends would refuse everybody in silence.
            tracing::warn!(%error, "a wait for a lock ran out");
            return UseCaseError::Refused(
                "Estes dados estão em uso agora, e nada mudou. Espere um pouco e tente de novo."
                    .into(),
            );
        }
        // This text reaches the log and `kernel.outbox.last_error`, so it never repeats a value.
        UseCaseError::Internal(match (&error, code) {
            (_, Some(code)) if code.starts_with(REFUSED_VALUE) => {
                format!("the database refused a value: {code}")
            }
            (sqlx::Error::ColumnDecode { index, .. }, _) => {
                format!("the column {index} could not be read")
            }
            (sqlx::Error::Decode(_), _) => "a value of the database could not be read".into(),
            _ => error.to_string(),
        })
    }
}

fn failing_field<E: Error + 'static>(rejection: &(dyn Error + 'static)) -> Option<String> {
    std::iter::successors(Some(rejection), |&error| error.source())
        .find_map(|error| error.downcast_ref::<serde_path_to_error::Error<E>>())
        .map(|error| error.path().to_string())
        .filter(|path| path != ".")
}

impl From<QueryRejection> for UseCaseError {
    fn from(rejection: QueryRejection) -> Self {
        UseCaseError::Validation {
            field: failing_field::<serde::de::value::Error>(&rejection),
            message: "Parâmetros de consulta inválidos.".into(),
        }
    }
}

impl From<JsonRejection> for UseCaseError {
    fn from(rejection: JsonRejection) -> Self {
        UseCaseError::Validation {
            field: failing_field::<serde_json::Error>(&rejection),
            message: "Dados inválidos. Confira o preenchimento.".into(),
        }
    }
}

impl IntoResponse for UseCaseError {
    fn into_response(self) -> Response {
        if let UseCaseError::Internal(detail) | UseCaseError::ExternalService(detail) = &self {
            tracing::error!(error = %detail, "request failed");
        }
        let retry_after = self
            .retry_after_seconds()
            .map(|seconds| [(header::RETRY_AFTER, seconds.to_string())]);
        (self.status(), retry_after, Json(self.body())).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrations = false)]
    async fn a_null_character_in_any_text_is_invalid_data(pool: sqlx::PgPool) {
        let text = sqlx::query("SELECT $1::text").bind("Ana\0");
        let json = sqlx::query("SELECT $1::jsonb").bind(serde_json::json!({ "name": "Ana\0" }));
        for refused in [text.execute(&pool).await, json.execute(&pool).await] {
            let error = UseCaseError::from(refused.unwrap_err());
            assert_eq!(error.status(), StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(error.body().error.code, "validation_error");
        }
        let broken = sqlx::query("SELECT 1 / 0").execute(&pool).await;
        let error = UseCaseError::from(broken.unwrap_err());
        assert_eq!(error.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[sqlx::test(migrations = false)]
    async fn an_error_of_the_database_never_repeats_the_value(pool: sqlx::PgPool) {
        const EMAIL: &str = "ana@example.com";
        let refused = sqlx::query("SELECT $1::text::date").bind(EMAIL);
        let refused = refused.execute(&pool).await.unwrap_err();
        assert!(refused.to_string().contains(EMAIL), "{refused}");
        let unread = sqlx::query_scalar::<_, sqlx::types::Json<i32>>("SELECT to_jsonb($1::text)");
        let unread = unread.bind(EMAIL).fetch_one(&pool).await.unwrap_err();
        assert!(unread.to_string().contains(EMAIL), "{unread}");

        for (error, cause) in [(refused, "22007"), (unread, "column")] {
            let error = UseCaseError::from(error).to_string();
            assert!(error.contains(cause) && !error.contains(EMAIL), "{error}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_wait_that_ran_out_says_to_try_again(pool: sqlx::PgPool) {
        const HOLD: &str = "SELECT pg_advisory_xact_lock(7)";
        let mut holds = pool.begin().await.unwrap();
        sqlx::query(HOLD).execute(&mut *holds).await.unwrap();
        let mut waits = pool.begin().await.unwrap();
        let limit = sqlx::query("SET LOCAL lock_timeout = '50ms'");
        limit.execute(&mut *waits).await.unwrap();
        let error = sqlx::query(HOLD).execute(&mut *waits).await.unwrap_err();
        let error = UseCaseError::from(error);
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!(error.body().error.code, "refused");
    }

    #[test]
    fn every_variant_maps_to_its_status_code_and_pt_br_message() {
        let cases = [
            (
                UseCaseError::validation("per_page", "Máximo de 100 por página."),
                422,
                "validation_error",
                "Máximo de 100 por página.",
            ),
            (
                UseCaseError::Unauthorized,
                401,
                "unauthorized",
                "Faça login para continuar.",
            ),
            (
                UseCaseError::Forbidden,
                403,
                "forbidden",
                "Você não tem permissão para esta ação.",
            ),
            (
                UseCaseError::WorkspaceRequired,
                403,
                "workspace_required",
                "Crie sua conta para continuar.",
            ),
            (
                UseCaseError::WorkspaceChoiceRequired,
                403,
                "workspace_choice_required",
                "Escolha a conta para continuar.",
            ),
            (
                UseCaseError::WorkspaceChanged,
                409,
                "workspace_changed",
                "A conta ativa mudou em outra aba. Atualize a página para continuar.",
            ),
            (
                UseCaseError::InvitationChanged,
                409,
                "invitation_changed",
                "Outro convite foi aberto em outra aba. Confira o convite antes de aceitar.",
            ),
            (
                UseCaseError::AccountSuspended,
                403,
                "account_suspended",
                "Esta conta está suspensa. Fale com o suporte.",
            ),
            (
                UseCaseError::CommissionChanged,
                409,
                "commission_changed",
                "Nada foi importado: uma comissão que você escolheu mudou no livro. Escolha a comissão de novo e importe.",
            ),
            (
                UseCaseError::TermsOutdated,
                403,
                "terms_outdated",
                "Os Termos de uso e a Política de privacidade mudaram. Aceite a versão nova para continuar.",
            ),
            (
                UseCaseError::AgencyUnavailable,
                403,
                "agency_unavailable",
                "A conta de imobiliária ainda não está disponível.",
            ),
            (
                UseCaseError::SignUpClosed,
                403,
                "sign_up_closed",
                "O cadastro está fechado no momento. Se você recebeu um convite, abra o link do e-mail neste navegador.",
            ),
            (
                UseCaseError::TwoFactorRequired,
                403,
                "two_factor_required",
                "Sua verificação em duas etapas mudou ou está desligada. Fale com quem cuida da equipe.",
            ),
            (
                UseCaseError::PlatformEntryRequired,
                403,
                "platform_entry_required",
                "Sua entrada terminou. Confirme que é você para continuar.",
            ),
            (
                UseCaseError::PageOutdated,
                422,
                "page_outdated",
                "Atualize a página para continuar.",
            ),
            (
                UseCaseError::NotFound("audit_record"),
                404,
                "not_found",
                "Registro não encontrado.",
            ),
            (
                UseCaseError::MethodNotAllowed,
                405,
                "method_not_allowed",
                "Operação não permitida neste endereço.",
            ),
            (
                UseCaseError::Refused("Esta etapa tem 4 negócios.".into()),
                409,
                "refused",
                "Esta etapa tem 4 negócios.",
            ),
            (
                UseCaseError::Conflict("stale".into()),
                409,
                "conflict",
                "O registro foi alterado ou já existe. Atualize e tente novamente.",
            ),
            (
                UseCaseError::RateLimited {
                    retry_after: Duration::SECOND,
                },
                429,
                "rate_limited",
                "Muitas tentativas. Aguarde um pouco e tente de novo.",
            ),
            (
                UseCaseError::Busy {
                    retry_after: Duration::SECOND,
                },
                503,
                "server_busy",
                "Há muitos pedidos agora. Tente de novo em alguns instantes.",
            ),
            (
                UseCaseError::BodyTooSlow,
                408,
                "body_too_slow",
                "O envio demorou demais. Tente de novo com uma internet melhor.",
            ),
            (
                UseCaseError::DailyLimitReached {
                    retry_after: Duration::SECOND,
                },
                429,
                "daily_limit_reached",
                "Você atingiu o limite de hoje. Tente de novo amanhã.",
            ),
            (
                UseCaseError::SendingUnavailable {
                    retry_after: Duration::SECOND,
                },
                429,
                "sending_unavailable",
                "O envio de códigos está indisponível no momento. Tente de novo mais tarde.",
            ),
            (
                UseCaseError::LimitReached {
                    code: "monthly_limit_reached",
                    message: "Volta em 01/01/2027.".into(),
                    retry_after: Some(Duration::SECOND),
                },
                429,
                "monthly_limit_reached",
                "Volta em 01/01/2027.",
            ),
            (
                UseCaseError::LimitReached {
                    code: "conversation_too_long",
                    message: "Comece outra.".into(),
                    retry_after: None,
                },
                409,
                "conversation_too_long",
                "Comece outra.",
            ),
            (
                UseCaseError::ExternalService("s3 down".into()),
                502,
                "external_service_error",
                "Um serviço externo falhou. Tente novamente em instantes.",
            ),
            (
                UseCaseError::Internal("db down".into()),
                500,
                "internal_error",
                "Erro interno. Tente novamente em instantes.",
            ),
        ];
        for (error, status, code, message) in cases {
            assert_eq!(error.status().as_u16(), status);
            let body = error.body();
            assert_eq!(body.error.code, code);
            assert_eq!(body.error.message, message);
        }
    }

    #[test]
    fn validation_sets_field_and_internal_details_stay_private() {
        let body = serde_json::to_value(
            UseCaseError::validation("per_page", "Máximo de 100 por página.").body(),
        )
        .unwrap();
        assert_eq!(
            body,
            serde_json::json!({ "error": { "code": "validation_error", "message": "Máximo de 100 por página.", "field": "per_page" } })
        );
        let internal = UseCaseError::Internal("password=secret".into()).body();
        assert!(!internal.error.message.contains("secret"));
        assert_eq!(internal.error.field, None);
    }

    #[test]
    fn unusable_codes_return_422_on_the_code_field_with_distinct_codes() {
        for (error, code, message) in [
            (
                UseCaseError::CodeInvalid,
                "code_invalid",
                "Código incorreto. Confira e tente de novo.",
            ),
            (
                UseCaseError::CodeExpired,
                "code_expired",
                "Este código expirou. Peça um novo.",
            ),
            (
                UseCaseError::CodeBlocked,
                "code_blocked",
                "Código bloqueado por excesso de tentativas. Peça um novo.",
            ),
        ] {
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(
                serde_json::to_value(error.body()).unwrap(),
                serde_json::json!({ "error": { "code": code, "message": message, "field": "code" } })
            );
        }
    }

    #[test]
    fn every_429_carries_retry_after_in_whole_seconds_rounded_up() {
        for (retry_after, expected) in [
            (Duration::seconds(60), "60"),
            (Duration::milliseconds(1_001), "2"),
            (Duration::ZERO, "1"),
            (Duration::seconds(-5), "1"),
        ] {
            for error in [
                UseCaseError::RateLimited { retry_after },
                UseCaseError::DailyLimitReached { retry_after },
                UseCaseError::SendingUnavailable { retry_after },
                UseCaseError::LimitReached {
                    code: "monthly_limit_reached",
                    message: String::new(),
                    retry_after: Some(retry_after),
                },
            ] {
                let response = error.into_response();
                assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
                assert_eq!(response.headers()[header::RETRY_AFTER], expected);
            }
        }
        let other = UseCaseError::Forbidden.into_response();
        assert!(!other.headers().contains_key(header::RETRY_AFTER));
    }

    #[test]
    fn into_response_uses_the_mapped_status() {
        assert_eq!(
            UseCaseError::Forbidden.into_response().status(),
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn malformed_json_returns_422_on_the_offending_field_without_echoing_the_value() {
        #[derive(Debug, serde::Deserialize)]
        struct Body {
            #[allow(dead_code)]
            phone: String,
        }
        for (content_type, body, field) in [
            (true, r#"{"phone": 4321}"#, Some("phone")),
            (true, r#"{"phone": "4321"} trailing"#, None),
            (true, "{}", None),
            (false, r#"{"phone": "4321"}"#, None),
        ] {
            let mut request = axum::http::Request::post("/");
            if content_type {
                request = request.header(header::CONTENT_TYPE, "application/json");
            }
            let rejection = <Json<Body> as axum::extract::FromRequest<()>>::from_request(
                request.body(axum::body::Body::from(body)).unwrap(),
                &(),
            )
            .await
            .unwrap_err();

            let error = UseCaseError::from(rejection);

            assert_eq!(error.status().as_u16(), 422, "{body}");
            assert_eq!(error.body().error.field.as_deref(), field, "{body}");
            assert!(!error.to_string().contains("4321"));
        }
    }
}
