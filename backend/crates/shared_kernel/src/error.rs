use std::error::Error;

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, thiserror::Error)]
pub enum UseCaseError {
    #[error("validation failed on {field:?}: {message}")]
    Validation {
        field: Option<String>,
        message: String,
    },
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("rate limited")]
    RateLimited,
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
            UseCaseError::Validation { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            UseCaseError::Unauthorized => StatusCode::UNAUTHORIZED,
            UseCaseError::Forbidden => StatusCode::FORBIDDEN,
            UseCaseError::NotFound(_) => StatusCode::NOT_FOUND,
            UseCaseError::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            UseCaseError::Conflict(_) => StatusCode::CONFLICT,
            UseCaseError::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            UseCaseError::ExternalService(_) => StatusCode::BAD_GATEWAY,
            UseCaseError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn body(&self) -> ErrorBody {
        let (code, message, field) = match self {
            UseCaseError::Validation { field, message } => {
                ("validation_error", message.clone(), field.clone())
            }
            UseCaseError::Unauthorized => {
                ("unauthorized", "Faça login para continuar.".into(), None)
            }
            UseCaseError::Forbidden => (
                "forbidden",
                "Você não tem permissão para esta ação.".into(),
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
            UseCaseError::RateLimited => (
                "rate_limited",
                "Limite atingido. Aguarde um pouco e tente novamente.".into(),
                None,
            ),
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
        UseCaseError::Internal(error.to_string())
    }
}

impl From<QueryRejection> for UseCaseError {
    fn from(rejection: QueryRejection) -> Self {
        let field = std::iter::successors(Some(&rejection as &dyn Error), |&error| error.source())
            .find_map(|error| {
                error.downcast_ref::<serde_path_to_error::Error<serde::de::value::Error>>()
            })
            .map(|error| error.path().to_string())
            .filter(|path| path != ".");
        UseCaseError::Validation {
            field,
            message: "Parâmetros de consulta inválidos.".into(),
        }
    }
}

impl IntoResponse for UseCaseError {
    fn into_response(self) -> Response {
        if let UseCaseError::Internal(detail) | UseCaseError::ExternalService(detail) = &self {
            tracing::error!(error = %detail, "request failed");
        }
        (self.status(), Json(self.body())).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                UseCaseError::Conflict("stale".into()),
                409,
                "conflict",
                "O registro foi alterado ou já existe. Atualize e tente novamente.",
            ),
            (
                UseCaseError::RateLimited,
                429,
                "rate_limited",
                "Limite atingido. Aguarde um pouco e tente novamente.",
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
    fn into_response_uses_the_mapped_status() {
        assert_eq!(
            UseCaseError::Forbidden.into_response().status(),
            StatusCode::FORBIDDEN
        );
    }
}
