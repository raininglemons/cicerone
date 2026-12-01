import { z } from 'zod';
import { Config } from './Config.js';

export const ConfigReport = z.strictObject({
  path: z.string().min(1),
  config: Config
});
export type ConfigReport = z.infer<typeof ConfigReport>;
