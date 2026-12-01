import { z } from 'zod';

export const ReadMark = z.strictObject({ read: z.boolean(), at: z.iso.datetime() });
export type ReadMark = z.infer<typeof ReadMark>;

export const ReadState = z.record(z.string(), ReadMark);
export type ReadState = z.infer<typeof ReadState>;
