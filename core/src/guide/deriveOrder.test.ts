import { describe, expect, it } from 'vitest';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';
import { deriveOrder } from './deriveOrder.js';

const section = (id: string, uses: string[] = [], role = SectionRole.CORE): Section => ({
  id,
  title: id,
  role,
  why: '',
  narrative: '',
  uses,
  ranges: [],
  checks: []
});

describe('deriveOrder', () => {
  it('puts used code first under definitions-first and users first under consumers-first', () => {
    const { order } = deriveOrder([
      section('handler', ['service']),
      section('service', ['store']),
      section('store')
    ]);
    expect(order.definitionsFirst).toEqual(['store', 'service', 'handler']);
    expect(order.consumersFirst).toEqual(['handler', 'service', 'store']);
  });

  it('sorts consumers-first on reversed edges, so unrelated sections keep the agent order', () => {
    const { order } = deriveOrder([
      section('first'),
      section('user', ['lib']),
      section('lib'),
      section('last')
    ]);
    expect(order.definitionsFirst).toEqual(['first', 'lib', 'user', 'last']);
    expect(order.consumersFirst).toEqual(['first', 'user', 'lib', 'last']);
  });

  it('puts context first and a tail section that uses only another tail section after it', () => {
    const { order } = deriveOrder([
      section('unit-tests', ['codemod'], SectionRole.TEST),
      section('model'),
      section('intro', ['background'], SectionRole.CONTEXT),
      section('codemod', [], SectionRole.MECHANICAL),
      section('view', ['model'], SectionRole.SUPPORTING),
      section('background', [], SectionRole.CONTEXT)
    ]);
    expect(order.definitionsFirst).toEqual([
      'background',
      'intro',
      'model',
      'view',
      'codemod',
      'unit-tests'
    ]);
    expect(order.consumersFirst).toEqual([
      'background',
      'intro',
      'view',
      'model',
      'codemod',
      'unit-tests'
    ]);
  });

  it('breaks tail ties by role rank, then index', () => {
    const { order } = deriveOrder([
      section('snapshots', [], SectionRole.GENERATED),
      section('format', [], SectionRole.MECHANICAL),
      section('unit', [], SectionRole.TEST),
      section('rename', [], SectionRole.MECHANICAL),
      section('e2e', [], SectionRole.TEST)
    ]);
    const tail = ['unit', 'e2e', 'format', 'rename', 'snapshots'];
    expect(order.definitionsFirst).toEqual(tail);
    expect(order.consumersFirst).toEqual(tail);
  });

  it('breaks body ties by index, not by id or role', () => {
    const { order } = deriveOrder([
      section('zeta', [], SectionRole.SUPPORTING),
      section('alpha'),
      section('mu', [], SectionRole.SUPPORTING)
    ]);
    expect(order.definitionsFirst).toEqual(['zeta', 'alpha', 'mu']);
    expect(order.consumersFirst).toEqual(['zeta', 'alpha', 'mu']);
  });

  it('breaks no cycle across bands and ignores edges into the head or from body to tail', () => {
    const { order, brokenEdges } = deriveOrder([
      section('impl', ['background', 'impl-test']),
      section('impl-test', ['impl'], SectionRole.TEST),
      section('background', ['impl'], SectionRole.CONTEXT)
    ]);
    expect(brokenEdges).toEqual([]);
    expect(order.definitionsFirst).toEqual(['background', 'impl', 'impl-test']);
    expect(order.consumersFirst).toEqual(['background', 'impl', 'impl-test']);
  });

  it('breaks the api/pool/conn cycle once and sorts both strategies over the same edges', () => {
    const { order, brokenEdges } = deriveOrder([
      section('api', ['pool']),
      section('pool', ['conn']),
      section('conn', ['pool'])
    ]);
    expect(brokenEdges).toEqual([{ from: 'pool', to: 'conn' }]);
    expect(order.definitionsFirst).toEqual(['pool', 'api', 'conn']);
    expect(order.consumersFirst).toEqual(['api', 'conn', 'pool']);
  });

  it('gives a total order with two disjoint cycles', () => {
    const { order, brokenEdges } = deriveOrder([
      section('a', ['b', 'c']),
      section('b', ['d']),
      section('c', ['a']),
      section('d', ['b'])
    ]);
    expect(brokenEdges).toEqual([
      { from: 'a', to: 'c' },
      { from: 'b', to: 'd' }
    ]);
    expect(order.definitionsFirst).toEqual(['b', 'a', 'c', 'd']);
    expect(order.consumersFirst).toEqual(['c', 'a', 'd', 'b']);
  });

  it('puts call sites before the singleton under consumers-first and after it under definitions-first', () => {
    const { order } = deriveOrder([
      section('singleton'),
      section('api-call-sites', ['singleton']),
      section('worker-call-sites', ['singleton'], SectionRole.SUPPORTING),
      section('why-a-singleton', [], SectionRole.CONTEXT),
      section('singleton-tests', ['singleton'], SectionRole.TEST)
    ]);
    expect(order.consumersFirst).toEqual([
      'why-a-singleton',
      'api-call-sites',
      'worker-call-sites',
      'singleton',
      'singleton-tests'
    ]);
    expect(order.definitionsFirst).toEqual([
      'why-a-singleton',
      'singleton',
      'singleton-tests',
      'api-call-sites',
      'worker-call-sites'
    ]);
  });

  it('places each tail section after the last section it uses, tests before mechanical', () => {
    const { order } = deriveOrder([
      section('docs', [], SectionRole.CONTEXT),
      section('zod-bounds'),
      section('process-entry-bounds', ['zod-bounds']),
      section('merge-key-functions'),
      section('objectid-key', [], SectionRole.SUPPORTING),
      section('config-callers', ['objectid-key', 'merge-key-functions'], SectionRole.MECHANICAL),
      section('episode-scope-set', [], SectionRole.SUPPORTING),
      section('parser-linear'),
      section('fdx-doctype'),
      section('bounds-tests', ['zod-bounds', 'process-entry-bounds'], SectionRole.TEST),
      section('merge-tests', ['merge-key-functions', 'objectid-key'], SectionRole.TEST),
      section('parser-tests', ['parser-linear', 'fdx-doctype'], SectionRole.TEST)
    ]);
    expect(order.definitionsFirst).toEqual([
      'docs',
      'zod-bounds',
      'process-entry-bounds',
      'bounds-tests',
      'merge-key-functions',
      'objectid-key',
      'merge-tests',
      'config-callers',
      'episode-scope-set',
      'parser-linear',
      'fdx-doctype',
      'parser-tests'
    ]);
    expect(order.consumersFirst).toEqual([
      'docs',
      'process-entry-bounds',
      'zod-bounds',
      'bounds-tests',
      'merge-key-functions',
      'objectid-key',
      'merge-tests',
      'config-callers',
      'episode-scope-set',
      'parser-linear',
      'fdx-doctype',
      'parser-tests'
    ]);
  });

  it('puts a tail section that uses nothing last', () => {
    const { order } = deriveOrder([
      section('lint', [], SectionRole.MECHANICAL),
      section('parser'),
      section('printer'),
      section('parser-tests', ['parser'], SectionRole.TEST)
    ]);
    expect(order.definitionsFirst).toEqual(['parser', 'parser-tests', 'printer', 'lint']);
    expect(order.consumersFirst).toEqual(['parser', 'parser-tests', 'printer', 'lint']);
  });

  it('puts a test that uses a mechanical section after it', () => {
    const { order } = deriveOrder([
      section('model'),
      section('view'),
      section('codemod-tests', ['codemod'], SectionRole.TEST),
      section('codemod', ['model'], SectionRole.MECHANICAL)
    ]);
    expect(order.definitionsFirst).toEqual(['model', 'codemod', 'codemod-tests', 'view']);
    expect(order.consumersFirst).toEqual(['model', 'codemod', 'codemod-tests', 'view']);
  });

  it('keeps a tail section and its own users together ahead of a later one at the same point', () => {
    const { order } = deriveOrder([
      section('model'),
      section('view'),
      section('snapshot', ['model'], SectionRole.GENERATED),
      section('codemod', ['model'], SectionRole.MECHANICAL),
      section('codemod-tests', ['codemod'], SectionRole.TEST)
    ]);
    const expected = ['model', 'codemod', 'codemod-tests', 'snapshot', 'view'];
    expect(order.definitionsFirst).toEqual(expected);
    expect(order.consumersFirst).toEqual(expected);
  });

  it('puts a tail section that uses only a head section last', () => {
    const { order } = deriveOrder([
      section('background', [], SectionRole.CONTEXT),
      section('docs-snapshot', ['background'], SectionRole.GENERATED),
      section('impl'),
      section('other'),
      section('impl-tests', ['impl'], SectionRole.TEST)
    ]);
    const expected = ['background', 'impl', 'impl-tests', 'other', 'docs-snapshot'];
    expect(order.definitionsFirst).toEqual(expected);
    expect(order.consumersFirst).toEqual(expected);
  });
});
