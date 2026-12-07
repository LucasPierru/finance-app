//! Categories and sub-categories.
//!
//! A category with no `user_id` is a shared default (from `migrations/0002_default_categories.sql`); one with a
//! `user_id` was created by that user and is visible only to them. Every function here takes the
//! user's id and only ever sees the defaults plus that user's own categories.

use std::collections::HashMap;

use sqlx::{FromRow, PgPool};

use crate::error::{AppError, AppResult};
use crate::models::{FinanceCategory, FinanceEntryType, SubCategory};

/// SQL condition: category `c` is visible to the user bound as `$1`.
const VISIBLE: &str = "(c.user_id IS NULL OR c.user_id = $1)";

#[derive(FromRow)]
struct CategoryRow {
    id: String,
    kind: String,
    name: String,
    keywords: Vec<String>,
}

#[derive(FromRow)]
struct SubCategoryRow {
    id: String,
    category_id: String,
    kind: String,
    name: String,
    keywords: Vec<String>,
}

fn to_category(row: CategoryRow, sub_categories: Vec<SubCategory>) -> AppResult<FinanceCategory> {
    Ok(FinanceCategory {
        id: row.id,
        kind: FinanceEntryType::from_db(&row.kind)?,
        name: row.name,
        keywords: row.keywords,
        sub_categories,
    })
}

/// The categories the user can see, with their sub-categories, ordered by type then name.
pub async fn list(db: &PgPool, user_id: &str) -> AppResult<Vec<FinanceCategory>> {
    let categories_sql = format!(
        "SELECT c.id, c.type AS kind, c.name, c.keywords FROM categories c
         WHERE {VISIBLE} ORDER BY c.type ASC, c.name ASC"
    );
    let subs_sql = format!(
        "SELECT sc.id, sc.category_id, sc.type AS kind, sc.name, sc.keywords
         FROM subcategories sc JOIN categories c ON c.id = sc.category_id
         WHERE {VISIBLE} ORDER BY sc.name ASC"
    );
    let (categories, subs) = tokio::try_join!(
        sqlx::query_as::<_, CategoryRow>(&categories_sql)
            .bind(user_id)
            .fetch_all(db),
        sqlx::query_as::<_, SubCategoryRow>(&subs_sql)
            .bind(user_id)
            .fetch_all(db),
    )?;

    let mut subs_by_category: HashMap<String, Vec<SubCategory>> = HashMap::new();
    for sub in subs {
        subs_by_category
            .entry(sub.category_id.clone())
            .or_default()
            .push(SubCategory {
                id: sub.id,
                category_id: sub.category_id,
                kind: FinanceEntryType::from_db(&sub.kind)?,
                name: sub.name,
                keywords: sub.keywords,
            });
    }

    categories
        .into_iter()
        .map(|row| {
            let subs = subs_by_category.remove(&row.id).unwrap_or_default();
            to_category(row, subs)
        })
        .collect()
}

pub async fn find_by_id(
    db: &PgPool,
    user_id: &str,
    id: &str,
    kind: FinanceEntryType,
) -> AppResult<Option<FinanceCategory>> {
    let row: Option<CategoryRow> = sqlx::query_as(&format!(
        "SELECT c.id, c.type AS kind, c.name, c.keywords FROM categories c
         WHERE {VISIBLE} AND c.id = $2 AND c.type = $3"
    ))
    .bind(user_id)
    .bind(id)
    .bind(kind.as_str())
    .fetch_optional(db)
    .await?;
    row.map(|row| to_category(row, Vec::new())).transpose()
}

/// Finds a category by name, ignoring case. A default wins over the user's own.
pub async fn find_by_name(
    db: &PgPool,
    user_id: &str,
    name: &str,
    kind: FinanceEntryType,
) -> AppResult<Option<FinanceCategory>> {
    let row: Option<CategoryRow> = sqlx::query_as(&format!(
        "SELECT c.id, c.type AS kind, c.name, c.keywords FROM categories c
         WHERE {VISIBLE} AND c.type = $2 AND LOWER(c.name) = LOWER($3)
         ORDER BY c.user_id NULLS FIRST LIMIT 1"
    ))
    .bind(user_id)
    .bind(kind.as_str())
    .bind(name)
    .fetch_optional(db)
    .await?;
    row.map(|row| to_category(row, Vec::new())).transpose()
}

/// Finds a category one of whose keywords is `keyword`, ignoring case. A default wins over the user's own.
pub async fn find_by_keyword(
    db: &PgPool,
    user_id: &str,
    keyword: &str,
    kind: FinanceEntryType,
) -> AppResult<Option<FinanceCategory>> {
    let row: Option<CategoryRow> = sqlx::query_as(&format!(
        "SELECT c.id, c.type AS kind, c.name, c.keywords FROM categories c
         WHERE {VISIBLE} AND c.type = $2
           AND EXISTS (SELECT 1 FROM unnest(c.keywords) AS kw WHERE LOWER(kw) = LOWER($3))
         ORDER BY c.user_id NULLS FIRST LIMIT 1"
    ))
    .bind(user_id)
    .bind(kind.as_str())
    .bind(keyword)
    .fetch_optional(db)
    .await?;
    row.map(|row| to_category(row, Vec::new())).transpose()
}

/// Creates a category owned by the user, or returns theirs if they already have one with that name.
pub async fn create(
    db: &PgPool,
    user_id: &str,
    kind: FinanceEntryType,
    name: &str,
) -> AppResult<FinanceCategory> {
    let row: CategoryRow = sqlx::query_as(
        "INSERT INTO categories (id, user_id, type, name, keywords) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (user_id, type, LOWER(name)) WHERE user_id IS NOT NULL
           DO UPDATE SET name = categories.name
         RETURNING id, type AS kind, name, keywords",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(user_id)
    .bind(kind.as_str())
    .bind(name)
    .bind(vec![name.to_lowercase()])
    .fetch_one(db)
    .await?;
    to_category(row, Vec::new())
}

/// Checks that the user may file a transaction under these ids: the category must be a default
/// or theirs, and a sub-category must belong to a category they can see (to `category_id`, when
/// both are given).
pub async fn check_usable(
    db: &PgPool,
    user_id: &str,
    category_id: Option<&str>,
    sub_category_id: Option<&str>,
) -> AppResult<()> {
    if let Some(id) = category_id {
        let found: Option<String> = sqlx::query_scalar(&format!(
            "SELECT c.id FROM categories c WHERE {VISIBLE} AND c.id = $2"
        ))
        .bind(user_id)
        .bind(id)
        .fetch_optional(db)
        .await?;
        if found.is_none() {
            return Err(AppError::bad_request("Unknown category"));
        }
    }

    if let Some(id) = sub_category_id {
        let parent: Option<String> = sqlx::query_scalar(&format!(
            "SELECT sc.category_id FROM subcategories sc JOIN categories c ON c.id = sc.category_id
             WHERE {VISIBLE} AND sc.id = $2"
        ))
        .bind(user_id)
        .bind(id)
        .fetch_optional(db)
        .await?;
        match parent {
            None => return Err(AppError::bad_request("Unknown sub-category")),
            Some(parent) if category_id.is_some_and(|c| c != parent) => {
                return Err(AppError::bad_request(
                    "The sub-category doesn't belong to that category",
                ))
            }
            Some(_) => {}
        }
    }
    Ok(())
}
