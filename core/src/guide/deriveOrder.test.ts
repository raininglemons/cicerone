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

  it('pins context first and the tail last, sorting both definitions-first under either strategy', () => {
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

  it('ignores edges across bands', () => {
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
      'api-call-sites',
      'worker-call-sites',
      'singleton-tests'
    ]);
  });
});
