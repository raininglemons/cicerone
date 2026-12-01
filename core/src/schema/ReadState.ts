import { z } from 'zod';

export const ReadMark = z.strictObject({ read: z.boolean(), at: z.iso.datetime() });
export type ReadMark = z.infer<typeof ReadMark>;

// Keyed by changed-line key, so a tick outlives regrouping; fragment and section ticks are derived.
export const ReadState = z.record(z.string(), ReadMark);
export type ReadState = z.infer<typeof ReadState>;
