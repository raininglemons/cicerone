import { z } from 'zod';
import { Fragment } from './Fragment.js';

export const FragmentSet = z.strictObject({
  changeHead: z.string().regex(/^[0-9a-f]{40}$/),
  fragments: z.array(Fragment)
});
export type FragmentSet = z.infer<typeof FragmentSet>;
