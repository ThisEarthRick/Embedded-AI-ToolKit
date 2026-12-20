use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;

use crate::error::AppError;
use crate::state::AppState;

/// Serves the built frontend for non-API paths and returns the JSON error
/// envelope for unknown API routes.
pub async fn fallback(State(state): State<AppState>, req: Request) -> Response {
    let path = req.uri().path();
    if path == "/api" || path.starts_with("/api/") {
        return AppError::not_found("Route not found").into_response();
    }

    let Some(frontend) = state.frontend.clone() else {
        return (
            StatusCode::NOT_FOUND,
            "Frontend is not configured. Set FRONTEND_DIR to the built frontend directory.",
        )
            .into_response();
    };

    match frontend.as_ref().clone().oneshot(req).await {
        Ok(response) => response.map(Body::new),
        Err(infallible) => match infallible {},
    }
}
