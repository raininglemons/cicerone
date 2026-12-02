import { z } from 'zod';
import { LineSpan } from './LineSpan.js';
import { NoteOrigin } from './NoteOrigin.js';

export enum ReviewVerdict {
  APPROVE = 'approve',
  REQUEST_CHANGES = 'request-changes',
  COMMENT = 'comment'
}

export const ReviewVerdictSchema = z.enum(ReviewVerdict);

export const DraftComment = z.strictObject({
  id: z.string().regex(/^[A-Za-z0-9_-]{1,64}$/),
  sectionId: z.string().min(1),
  lines: z.array(LineSpan).max(2),
  origin: NoteOrigin.nullable(),
  quoted: z.boolean().default(false),
  body: z.string().min(1).max(65536),
  at: z.iso.datetime()
});
export type DraftComment = z.infer<typeof DraftComment>;

export const ReviewDraft = z.strictObject({
  changeHead: z.string().regex(/^[0-9a-f]{40}$/),
  verdict: ReviewVerdictSchema.nullable(),
  body: z.string(),
  comments: z.array(DraftComment)
});
export type ReviewDraft = z.infer<typeof ReviewDraft>;
