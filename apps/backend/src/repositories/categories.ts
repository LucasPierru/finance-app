import { randomUUID } from "node:crypto";
import { pool } from "@db/pool";
import type { FinanceCategory, FinanceEntryType, SubCategory } from "@finance-app/shared-types";

function asEntryType(value: unknown): FinanceEntryType {
  if (value === "income" || value === "expense") return value;
  throw new Error(`Unexpected entry type from DB: ${value}`);
}

function mapSubCategory(row: Record<string, unknown>): SubCategory {
  return {
    id: String(row.id),
    categoryId: String(row.category_id),
    type: asEntryType(row.type),
    name: String(row.name),
    keywords: Array.isArray(row.keywords) ? (row.keywords as string[]) : [],
  };
}

export function mapCategory(row: Record<string, unknown>, subCategories: SubCategory[] = []): FinanceCategory {
  return {
    id: String(row.id),
    type: asEntryType(row.type),
    name: String(row.name),
    keywords: Array.isArray(row.keywords) ? (row.keywords as string[]) : [],
    subCategories,
  };
}

export async function getCategories(): Promise<FinanceCategory[]> {
  const [catResult, subResult] = await Promise.all([
    pool.query(`SELECT id, type, name, keywords FROM categories ORDER BY type ASC, name ASC`),
    pool.query(`SELECT id, category_id, type, name, keywords FROM subcategories ORDER BY name ASC`),
  ]);

  const subsByCategory = new Map<string, SubCategory[]>();
  for (const row of subResult.rows) {
    const sub = mapSubCategory(row);
    const list = subsByCategory.get(sub.categoryId) ?? [];
    list.push(sub);
    subsByCategory.set(sub.categoryId, list);
  }

  return catResult.rows.map((row) => mapCategory(row, subsByCategory.get(String(row.id)) ?? []));
}

export async function getCategoryById(id: string, type: FinanceEntryType): Promise<FinanceCategory | null> {
  const result = await pool.query(
    `SELECT id, type, name, keywords FROM categories WHERE id = $1 AND type = $2`,
    [id, type],
  );
  return (result.rowCount ?? 0) > 0 ? mapCategory(result.rows[0]) : null;
}

export async function getCategoryByName(name: string, type: FinanceEntryType): Promise<FinanceCategory | null> {
  const result = await pool.query(
    `SELECT id, type, name, keywords FROM categories WHERE type = $1 AND LOWER(name) = LOWER($2) LIMIT 1`,
    [type, name],
  );
  return (result.rowCount ?? 0) > 0 ? mapCategory(result.rows[0]) : null;
}

export async function getCategoryByKeyword(keyword: string, type: FinanceEntryType): Promise<FinanceCategory | null> {
  const result = await pool.query(
    `SELECT id, type, name, keywords FROM categories
     WHERE type = $1
       AND EXISTS (SELECT 1 FROM unnest(keywords) AS kw WHERE LOWER(kw) = LOWER($2))
     LIMIT 1`,
    [type, keyword],
  );
  return (result.rowCount ?? 0) > 0 ? mapCategory(result.rows[0]) : null;
}

export async function createCategory(type: FinanceEntryType, name: string): Promise<FinanceCategory> {
  const result = await pool.query(
    `INSERT INTO categories (id, type, name, keywords)
     VALUES ($1, $2, $3, $4)
     RETURNING id, type, name, keywords`,
    [randomUUID(), type, name, [name.toLowerCase()]],
  );
  return mapCategory(result.rows[0]);
}
