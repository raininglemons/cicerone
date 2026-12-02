import { z } from 'zod';

export const QUESTION_MAX = 16000;

export const AskRequest = z.strictObject({ question: z.string().min(1).max(QUESTION_MAX) });
export type AskRequest = z.infer<typeof AskRequest>;
