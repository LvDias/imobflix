use std::sync::Arc;

use axum::extract::Path;
use axum::extract::rejection::PathRejection;
use serde::Deserialize;
use shared_kernel::{Actor, UseCaseError};
use utoipa::IntoParams;
use uuid::Uuid;

use crate::application::usecases::position::register::{
    RegisterPositionRequest, RegisterPositionUseCase,
};
use crate::application::usecases::position::remove::{
    RemovePositionRequest, RemovePositionUseCase,
};
use crate::application::usecases::position::update::{
    UpdatePositionRequest, UpdatePositionUseCase,
};
use crate::application::usecases::position::{PositionDesk, PositionDetails};
use crate::context::FinanceContext;
use crate::infra::database::{PostgresPositionRepository, StoredPosition};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemovePositionQuery {
    pub version: i32,
}

pub fn desk<D: StoredPosition>(context: &FinanceContext) -> PositionDesk<D> {
    PositionDesk {
        book_access: context.book_access(),
        entry_repository: context.entry_repository(),
        position_repository: Arc::new(PostgresPositionRepository::new(context.pool.clone())),
    }
}

pub struct PositionState<D> {
    register: Arc<RegisterPositionUseCase<D>>,
    update: Arc<UpdatePositionUseCase<D>>,
    remove: Arc<RemovePositionUseCase<D>>,
}

impl<D> Clone for PositionState<D> {
    fn clone(&self) -> Self {
        Self {
            register: self.register.clone(),
            update: self.update.clone(),
            remove: self.remove.clone(),
        }
    }
}

impl<D: StoredPosition> PositionState<D> {
    pub fn new(context: &FinanceContext) -> Self {
        let desk = desk(context);
        Self {
            register: Arc::new(RegisterPositionUseCase::new(desk.clone())),
            update: Arc::new(UpdatePositionUseCase::new(desk.clone())),
            remove: Arc::new(RemovePositionUseCase::new(desk)),
        }
    }

    pub async fn register(
        &self,
        actor: &Actor,
        book_id: Uuid,
        action_id: Uuid,
        data: D,
    ) -> Result<PositionDetails<D>, UseCaseError> {
        let request = RegisterPositionRequest {
            book_id,
            action_id,
            data,
        };
        Ok(self.register.handle(actor, request).await?.data)
    }

    pub async fn update(
        &self,
        actor: &Actor,
        (book_id, id): (Uuid, Uuid),
        version: i32,
        data: D,
    ) -> Result<PositionDetails<D>, UseCaseError> {
        let request = UpdatePositionRequest {
            book_id,
            id,
            version,
            data,
        };
        Ok(self.update.handle(actor, request).await?.data)
    }

    pub async fn remove(
        &self,
        actor: &Actor,
        (book_id, id): (Uuid, Uuid),
        version: i32,
    ) -> Result<PositionDetails<D>, UseCaseError> {
        let request = RemovePositionRequest {
            book_id,
            id,
            version,
        };
        Ok(self.remove.handle(actor, request).await?.data)
    }
}

pub fn found<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(path)| path)
        .map_err(|_| UseCaseError::NotFound("book"))
}
