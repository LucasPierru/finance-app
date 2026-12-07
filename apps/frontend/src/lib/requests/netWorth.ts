import { api } from './api';
import type { ManualAsset, ManualAssetBody, NetWorth } from '@finance-app/shared-types';

export type NetWorthRange = 'month' | 'year' | 'all';

export const httpGetNetWorth = (range: NetWorthRange, headers?: HeadersInit): Promise<NetWorth | null> =>
  api.get<NetWorth>(`/v1/net-worth?range=${range}`, { headers }).catch(() => null);

export const httpPostAsset = (body: ManualAssetBody): Promise<ManualAsset> => api.post('/v1/assets', body);

export const httpPutAsset = (id: string, body: ManualAssetBody): Promise<ManualAsset> =>
  api.put(`/v1/assets/${id}`, body);

export const httpDeleteAsset = (id: string): Promise<void> => api.delete(`/v1/assets/${id}`);
