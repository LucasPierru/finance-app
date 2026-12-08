import { api } from './api';
import type { Goal, GoalCheckInBody, SaveGoalBody } from '@finance-app/shared-types';

export const httpGetGoals = (headers?: HeadersInit): Promise<Goal[] | null> =>
  api.get<Goal[]>('/v1/goals', { headers }).catch(() => null);

export const httpPostGoal = (body: SaveGoalBody): Promise<Goal> =>
  api.post('/v1/goals', body);

export const httpPutGoal = (id: string, body: SaveGoalBody): Promise<Goal> =>
  api.put(`/v1/goals/${id}`, body);

export const httpDeleteGoal = (id: string): Promise<void> =>
  api.delete(`/v1/goals/${id}`);

/** This month's answer to "did you put that money aside?". */
export const httpPutGoalCheckIn = (id: string, body: GoalCheckInBody): Promise<Goal> =>
  api.put(`/v1/goals/${id}/check-in`, body);
