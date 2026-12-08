use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete as delete_route, get, patch, put};
use axum::{Json, Router};

use crate::error::AppResult;
use crate::extract::{CurrentUser, JsonBody};
use crate::models::{
    CategoryRule, CombinedTransactionSummary, CreateCategoryBody, CreateEntryBody,
    CreateManualTransactionBody, FinanceEntryType, ReplaceEntriesBody, UpdateTransactionBody,
};
use crate::services::{finance, is_month_key, transactions};
use crate::state::AppState;

type QueryMap = Query<HashMap<String, String>>;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/summary", get(summary))
        .route("/categories", get(list_categories).post(add_category))
        .route("/entries", get(list_entries).post(add_entry))
        .route("/revenues", put(replace_revenues))
        .route("/costs", put(replace_costs))
        .route("/rules", get(list_rules))
        .route("/rules/{id}", delete_route(delete_rule))
        .route("/{id}", patch(update).delete(delete))
}

/// Past months don't change, so the browser may cache them for an hour.
fn cacheable_if_past(month: Option<&str>, mut response: Response) -> Response {
    if transactions::is_past_month(month) {
        response.headers_mut().insert(
            CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=3600"),
        );
    }
    response
}

/// With `?previousMonth=YYYY-MM`, returns `{ current, previous }` for comparison.
async fn summary(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): QueryMap,
) -> AppResult<Response> {
    let filters = transactions::parse_filters(&query);

    if let Some(previous_month) = query.get("previousMonth").filter(|m| is_month_key(m)) {
        let mut previous_filters = filters.clone();
        previous_filters.month = Some(previous_month.clone());
        let (current, previous) = tokio::try_join!(
            transactions::summary(&state, user.id(), &filters),
            transactions::summary(&state, user.id(), &previous_filters),
        )?;
        return Ok(Json(CombinedTransactionSummary {
            current,
            previous: Some(previous),
        })
        .into_response());
    }

    let summary = transactions::summary(&state, user.id(), &filters).await?;
    Ok(cacheable_if_past(
        query.get("month").map(String::as_str),
        Json(summary).into_response(),
    ))
}

async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): QueryMap,
) -> AppResult<Response> {
    let page = transactions::list(&state, user.id(), &query).await?;
    Ok(cacheable_if_past(
        query.get("month").map(String::as_str),
        Json(page).into_response(),
    ))
}

async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<CreateManualTransactionBody>,
) -> AppResult<impl IntoResponse> {
    Ok((
        StatusCode::CREATED,
        Json(transactions::create_manual(&state, user.id(), body).await?),
    ))
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<UpdateTransactionBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        transactions::update(&state, user.id(), &id, body).await?,
    ))
}

async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    transactions::delete(&state, user.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The rules saved by "Also change similar transactions".
async fn list_rules(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<Json<Vec<CategoryRule>>> {
    Ok(Json(transactions::list_rules(&state, user.id()).await?))
}

async fn delete_rule(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    transactions::delete_rule(&state, user.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The shared default categories plus the ones this user created.
async fn list_categories(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<impl IntoResponse> {
    Ok(Json(finance::list_categories(&state, user.id()).await?))
}

async fn add_category(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<CreateCategoryBody>,
) -> AppResult<impl IntoResponse> {
    Ok((
        StatusCode::CREATED,
        Json(finance::add_category(&state, user.id(), body).await?),
    ))
}

async fn list_entries(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): QueryMap,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        finance::list_entries(&state, user.id(), query.get("type").map(String::as_str)).await?,
    ))
}

async fn add_entry(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<CreateEntryBody>,
) -> AppResult<impl IntoResponse> {
    Ok((
        StatusCode::CREATED,
        Json(finance::add_entry(&state, user.id(), body).await?),
    ))
}

async fn replace_revenues(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<ReplaceEntriesBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        finance::replace_entries(&state, user.id(), FinanceEntryType::Income, body.0).await?,
    ))
}

async fn replace_costs(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<ReplaceEntriesBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        finance::replace_entries(&state, user.id(), FinanceEntryType::Expense, body.0).await?,
    ))
}
