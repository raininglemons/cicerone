import { expect, it } from 'vitest';
import { ChecksState } from '../../schema/HomeData.js';
import { checksOf } from './policies.js';
import type { AzPolicy } from './policies.js';

const BUILD = { id: '0609b952-1397-4640-95ec-e00a01b2c241', displayName: 'Build' };
const STATUS = { id: 'cbdc66da-9728-4af8-aada-9a5a32e4a226', displayName: 'Status' };
const REVIEWERS = {
  id: 'fa4e907d-c16b-4a4c-9dfa-4906e5d171dd',
  displayName: 'Minimum number of reviewers'
};
const STRATEGY = {
  id: 'fa4e907d-c16b-4a4c-9dfa-4916e5d171ab',
  displayName: 'Require a merge strategy'
};

const policy = (type: AzPolicy['configuration']['type'], status: string, isEnabled = true) => ({
  status,
  configuration: { isEnabled, isBlocking: true, type, settings: {} }
});

it.each([
  [[policy(BUILD, 'approved'), policy(STATUS, 'rejected')], ChecksState.FAILING],
  [[policy(BUILD, 'broken'), policy(BUILD, 'running')], ChecksState.FAILING],
  [[policy(BUILD, 'approved'), policy(BUILD, 'queued')], ChecksState.PENDING],
  [
    [policy(BUILD, 'approved'), policy(REVIEWERS, 'rejected'), policy(STRATEGY, 'rejected')],
    ChecksState.PASSED
  ],
  [[policy(BUILD, 'rejected', false), policy(BUILD, 'approved')], ChecksState.PASSED],
  [[policy(REVIEWERS, 'queued')], null],
  [[policy(BUILD, 'notApplicable')], null]
])('reads checks from build and status policies only (%#)', (policies, checks) => {
  expect(checksOf(policies)).toBe(checks);
});
