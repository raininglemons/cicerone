import { z } from 'zod';

export enum MergeMethod {
  MERGE = 'merge',
  SQUASH = 'squash',
  REBASE = 'rebase'
}
export const MergeMethodSchema = z.enum(MergeMethod);
