import { z } from 'zod';
import { Config } from './Config.js';

export const ConfigProblem = z.strictObject({
  key: z.string().min(1),
  message: z.string().min(1)
});
export type ConfigProblem = z.infer<typeof ConfigProblem>;

export const ConfigLimits = z.strictObject({
  instructions: z.int().positive(),
  readingOrders: z.int().positive(),
  orderName: z.int().positive(),
  orderPrompt: z.int().positive()
});
export type ConfigLimits = z.infer<typeof ConfigLimits>;

// problems is filled only by a refused --set; the config is then what the file still holds
export const ConfigReport = z.strictObject({
  path: z.string().min(1),
  config: Config,
  limits: ConfigLimits,
  problems: z.array(ConfigProblem).default([])
});
export type ConfigReport = z.infer<typeof ConfigReport>;
