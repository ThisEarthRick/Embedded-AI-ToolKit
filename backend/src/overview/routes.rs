use axum::extract::State;
use axum::Json;

use crate::error::AppError;
use crate::overview::repo::{self, Overview};
use crate::state::AppState;

pub async fn overview(State(state): State<AppState>) -> Result<Json<Overview>, AppError> {
    Ok(Json(repo::load(&state.db).await?))
}
