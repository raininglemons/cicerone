import { expect, it } from 'vitest';
import { ListProblemCode } from '../../schema/HomeData.js';
import { classifyAzFailure } from './classifyAzFailure.js';

it.each([
  [
    'ERROR: Before you can run Azure DevOps commands, you need to run the login command(az login if using AAD/MSA identity else az devops login if using PAT token) to setup credentials.',
    ListProblemCode.SIGNED_OUT
  ],
  ["ERROR: Please run 'az login' to setup account.", ListProblemCode.SIGNED_OUT],
  ['ERROR: TF400733: The request has been throttled', ListProblemCode.RATE_LIMITED],
  [
    "ERROR: HTTPSConnectionPool(host='dev.azure.com', port=443): Max retries exceeded with url",
    ListProblemCode.OFFLINE
  ],
  ['ERROR: TF401180: The requested pull request was not found.', ListProblemCode.NOT_FOUND],
  [
    'ERROR: TF401019: The Git repository with name or identifier x does not exist or you do not have permissions for the operation you are attempting.',
    ListProblemCode.NOT_FOUND
  ],
  ['ERROR: TF401027: You need the Git permission', ListProblemCode.FAILED]
])('classifies %s', (stderr, code) => {
  expect(classifyAzFailure(stderr)).toBe(code);
});
