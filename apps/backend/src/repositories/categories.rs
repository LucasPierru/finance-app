use std::collections::HashMap;

use sqlx::{FromRow, PgPool};

use crate::error::AppResult;
use crate::models::{FinanceCategory, FinanceEntryType, SubCategory};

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

/// All categories with their sub-categories, ordered by type then name.
pub async fn list(db: &PgPool) -> AppResult<Vec<FinanceCategory>> {
    let (categories, subs) = tokio::try_join!(
        sqlx::query_as::<_, CategoryRow>(
            "SELECT id, type AS kind, name, keywords FROM categories ORDER BY type ASC, name ASC"
        )
        .fetch_all(db),
        sqlx::query_as::<_, SubCategoryRow>(
            "SELECT id, category_id, type AS kind, name, keywords FROM subcategories ORDER BY name ASC"
        )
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
    id: &str,
    kind: FinanceEntryType,
) -> AppResult<Option<FinanceCategory>> {
    let row: Option<CategoryRow> = sqlx::query_as(
        "SELECT id, type AS kind, name, keywords FROM categories WHERE id = $1 AND type = $2",
    )
    .bind(id)
    .bind(kind.as_str())
    .fetch_optional(db)
    .await?;
    row.map(|row| to_category(row, Vec::new())).transpose()
}

pub async fn find_by_name(
    db: &PgPool,
    name: &str,
    kind: FinanceEntryType,
) -> AppResult<Option<FinanceCategory>> {
    let row: Option<CategoryRow> = sqlx::query_as(
        "SELECT id, type AS kind, name, keywords FROM categories
         WHERE type = $1 AND LOWER(name) = LOWER($2) LIMIT 1",
    )
    .bind(kind.as_str())
    .bind(name)
    .fetch_optional(db)
    .await?;
    row.map(|row| to_category(row, Vec::new())).transpose()
}

pub async fn find_by_keyword(
    db: &PgPool,
    keyword: &str,
    kind: FinanceEntryType,
) -> AppResult<Option<FinanceCategory>> {
    let row: Option<CategoryRow> = sqlx::query_as(
        "SELECT id, type AS kind, name, keywords FROM categories
         WHERE type = $1 AND EXISTS (SELECT 1 FROM unnest(keywords) AS kw WHERE LOWER(kw) = LOWER($2))
         LIMIT 1",
    )
    .bind(kind.as_str())
    .bind(keyword)
    .fetch_optional(db)
    .await?;
    row.map(|row| to_category(row, Vec::new())).transpose()
}

pub async fn create(db: &PgPool, kind: FinanceEntryType, name: &str) -> AppResult<FinanceCategory> {
    let row: CategoryRow = sqlx::query_as(
        "INSERT INTO categories (id, type, name, keywords) VALUES ($1, $2, $3, $4)
         RETURNING id, type AS kind, name, keywords",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(kind.as_str())
    .bind(name)
    .bind(vec![name.to_lowercase()])
    .fetch_one(db)
    .await?;
    to_category(row, Vec::new())
}
