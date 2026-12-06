import { randomUUID } from "node:crypto";
import { pool } from "@db/pool";
import type { FinanceEntry, FinanceEntryType, FinanceFrequency, FinanceItem } from "@finance-app/shared-types";

const VALID_FREQUENCIES = ["weekly", "biweekly", "monthly", "yearly"] as const;

function asEntryType(value: unknown): FinanceEntryType {
  if (value === "income" || value === "expense") return value;
  throw new Error(`Unexpected entry type from DB: ${value}`);
}

function asFrequency(value: unknown): FinanceFrequency {
  if (VALID_FREQUENCIES.includes(value as FinanceFrequency)) return value as FinanceFrequency;
  throw new Error(`Unexpected frequency from DB: ${value}`);
}

function mapFinanceItem(row: Record<string, unknown>): FinanceItem {
  return {
    id: String(row.id),
    name: String(row.name),
    categoryId: String(row.category_id),
    categoryName: String(row.category_name),
    amount: Number(row.amount),
    rawAmount: String(row.raw_amount),
    frequency: asFrequency(row.frequency),
  };
}

function mapFinanceEntry(row: Record<string, unknown>): FinanceEntry {
  return {
    ...mapFinanceItem(row),
    type: asEntryType(row.flow),
  };
}

export type ResolvedEntry = {
  id?: string;
  name: string;
  categoryId: string;
  categoryName: string;
  amount: number;
  rawAmount: string;
  frequency: FinanceFrequency;
};

export async function getFinanceEntries(userId: string, type?: FinanceEntryType): Promise<FinanceEntry[]> {
  const result = await pool.query(
    `SELECT e.id, e.flow, e.name, e.category_id, c.name AS category_name, e.amount, e.raw_amount, e.frequency
     FROM transactions e
     JOIN categories c ON c.id = e.category_id
     WHERE e.user_id = $1 AND e.source = 'manual' AND e.frequency IS NOT NULL
       AND ($2::text IS NULL OR e.flow = $2)
     ORDER BY e.created_at ASC`,
    [userId, type ?? null],
  );
  return result.rows.map(mapFinanceEntry);
}

export async function createFinanceEntry(
  userId: string,
  type: FinanceEntryType,
  entry: ResolvedEntry,
): Promise<FinanceItem> {
  const entryId = entry.id?.trim() || randomUUID();
  const result = await pool.query(
    `WITH ins AS (
       INSERT INTO transactions (id, user_id, source, flow, name, category_id, amount, raw_amount, frequency, date)
       VALUES ($1, $2, 'manual', $3, $4, $5, $6, $7, $8, CURRENT_DATE)
       RETURNING id, flow, name, category_id, amount, raw_amount, frequency
     )
     SELECT ins.id, ins.flow, ins.name, ins.category_id, c.name AS category_name, ins.amount, ins.raw_amount, ins.frequency
     FROM ins
     JOIN categories c ON c.id = ins.category_id`,
    [entryId, userId, type, entry.name, entry.categoryId, entry.amount, entry.rawAmount, entry.frequency],
  );
  return mapFinanceItem(result.rows[0]);
}

export async function replaceFinanceEntries(
  userId: string,
  type: FinanceEntryType,
  entries: ResolvedEntry[],
): Promise<FinanceItem[]> {
  const client = await pool.connect();
  try {
    await client.query("BEGIN");
    await client.query(
      `DELETE FROM transactions WHERE user_id = $1 AND source = 'manual' AND flow = $2 AND frequency IS NOT NULL`,
      [userId, type],
    );

    const saved: FinanceItem[] = [];
    for (const entry of entries) {
      const result = await client.query(
        `WITH ins AS (
           INSERT INTO transactions (id, user_id, source, flow, name, category_id, amount, raw_amount, frequency, date)
           VALUES ($1, $2, 'manual', $3, $4, $5, $6, $7, $8, CURRENT_DATE)
           RETURNING id, flow, name, category_id, amount, raw_amount, frequency
         )
         SELECT ins.id, ins.flow, ins.name, ins.category_id, c.name AS category_name, ins.amount, ins.raw_amount, ins.frequency
         FROM ins
         JOIN categories c ON c.id = ins.category_id`,
        [entry.id ?? randomUUID(), userId, type, entry.name, entry.categoryId, entry.amount, entry.rawAmount, entry.frequency],
      );
      saved.push(mapFinanceItem(result.rows[0]));
    }

    await client.query("COMMIT");
    return saved;
  } catch (error) {
    await client.query("ROLLBACK");
    throw error;
  } finally {
    client.release();
  }
}
