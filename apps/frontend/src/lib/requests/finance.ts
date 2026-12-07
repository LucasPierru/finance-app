import { api } from './api';
import type { CreateCategoryBody, CreateEntryBody, FinanceCategory, FinanceEntryItem, FinanceState, InvestmentSettings } from '@finance-app/shared-types';

export const httpGetFinanceCategories = (headers?: HeadersInit): Promise<FinanceCategory[] | null> =>
  api.get<FinanceCategory[]>('/v1/transactions/categories', { headers }).catch(() => null);

export const httpGetFinanceState = <T = FinanceState>(headers?: HeadersInit): Promise<T | null> =>
  api.get<T>('/v1/user/finance', { headers }).catch(() => null);

export const httpGetFinanceEntries = (headers?: HeadersInit): Promise<unknown> =>
  api.get('/v1/transactions/entries', { headers }).catch(() => null);

export const httpPutFinanceRevenues = (items: FinanceEntryItem[]): Promise<void> =>
  api.put('/v1/transactions/revenues', items);

export const httpPutFinanceCosts = (items: FinanceEntryItem[]): Promise<void> =>
  api.put('/v1/transactions/costs', items);

export const httpPutFinanceSettings = (settings: InvestmentSettings): Promise<void> =>
  api.put('/v1/settings', settings);

export const httpPostFinanceEntry = <T = unknown>(body: CreateEntryBody): Promise<T> =>
  api.post('/v1/transactions/entries', body);

export const httpPostCategory = (body: CreateCategoryBody): Promise<FinanceCategory> =>
  api.post('/v1/transactions/categories', body);
