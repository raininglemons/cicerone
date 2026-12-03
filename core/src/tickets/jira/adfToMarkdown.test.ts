import { describe, expect, it } from 'vitest';
import { adfToMarkdown } from './adfToMarkdown.js';

type Mark = { type: string; attrs?: Record<string, unknown> };

const node = (type: string, attrs: Record<string, unknown> = {}, ...content: unknown[]) => ({
  type,
  attrs,
  content
});
const leaf = (type: string, attrs: Record<string, unknown>) => ({ type, attrs });
const t = (text: string, ...marks: Mark[]) => ({ type: 'text', text, marks });
const p = (...content: unknown[]) => node('paragraph', {}, ...content);
const li = (...content: unknown[]) => node('listItem', {}, ...content);
const cell = (...content: unknown[]) => node('tableCell', {}, ...content);
const code: Mark = { type: 'code' };
const link: Mark = { type: 'link', attrs: { href: 'https://docs.example.com/pool' } };

const doc = node(
  'doc',
  { version: 1 },
  node('heading', { level: 2 }, t('Connection pooling')),
  node('heading', { level: 3 }),
  p(
    t('Callers '),
    t('must not', { type: 'strong' }, { type: 'textColor', attrs: { color: '#ff0000' } }),
    t(' close the'),
    t(' Pool', code),
    t(', nor call '),
    t('end`now', code),
    t('; see'),
    t(' the ', link),
    t('acquire()', link, code),
    t(' docs', link),
    t('.', { type: 'em' }),
    leaf('hardBreak', {}),
    leaf('mention', { id: 'acct-5f1e', text: '@Sam Rivera', accessLevel: '' }),
    t(' '),
    leaf('emoji', { shortName: ':thumbsup:', text: '👍' }),
    t(' '),
    leaf('emoji', { shortName: ':wave:' }),
    t(' '),
    leaf('inlineCard', { url: 'https://tracker.example.com/browse/HAY-9' }),
    t(' '),
    leaf('status', { text: 'In review', color: 'blue' }),
    t(' by '),
    leaf('date', { timestamp: '1767225600000' })
  ),
  p(),
  node(
    'bulletList',
    {},
    li(
      p(t('Open one pool per process')),
      node(
        'bulletList',
        {},
        li(p(t('Reuse it from every caller'))),
        li(p(t('Close it at shutdown')))
      )
    ),
    li(p(t('Log each acquire')))
  ),
  node(
    'orderedList',
    { order: 9 },
    li(p(t('Start the service')), node('orderedList', {}, li(p(t('Build'))), li(p(t('Boot'))))),
    li(p(t('Run the smoke test')), p(t('Expect no leaks')))
  ),
  node(
    'taskList',
    {},
    node('taskItem', { state: 'DONE', localId: 'a' }, t('Write the migration')),
    node('taskItem', { state: 'TODO', localId: 'b' }, t('Remove the old pool')),
    node('taskList', {}, node('taskItem', { state: 'TODO' }, t('Delete its tests')))
  ),
  node(
    'table',
    { layout: 'default' },
    node(
      'tableRow',
      {},
      node('tableHeader', {}, p(t('Case', { type: 'strong' }))),
      node('tableHeader', { colwidth: [200] }, p(t('Expected')))
    ),
    node(
      'tableRow',
      {},
      cell(p(t('Two callers'))),
      cell(
        node(
          'orderedList',
          { order: 1 },
          li(p(t('One pool'))),
          li(p(t('Shared')), node('bulletList', {}, li(p(t('nested')))))
        )
      )
    ),
    node(
      'tableRow',
      {},
      node('tableCell', { colspan: 2 }, p(t('Both pass | none leak'))),
      cell(p(t('merged')))
    ),
    node(
      'tableRow',
      {},
      cell(p(t('Code'))),
      cell(
        node('codeBlock', { language: 'ts' }, t('let a = 1;\n\nlet b = `x`;')),
        p(t('line one'), leaf('hardBreak', {}), t('line two'))
      )
    ),
    node('tableRow', {}, cell(p(t('Extra'))), cell(p()), cell(p(t('third'))))
  ),
  node('table', {}, node('tableRow', {}, cell(p(t('Retry'))), cell(p(t('3'))))),
  node('codeBlock', { language: 'ts' }, t("const fence = '```';")),
  node('blockquote', {}, p(t('Quoted line')), p(t('Second'))),
  leaf('rule', {}),
  leaf('blockCard', { url: 'https://wiki.example.com/pooling' }),
  leaf('embedCard', { layout: 'wide' }),
  node(
    'mediaSingle',
    { layout: 'center' },
    leaf('media', { alt: 'pool.png', id: 'media-id-1', collection: 'uploads', type: 'file' }),
    node('caption', {}, t('Pool diagram'))
  ),
  node(
    'mediaGroup',
    {},
    leaf('media', { id: 'media-id-2', collection: 'uploads', type: 'file' }),
    leaf('media', { alt: 'trace.log', id: 'media-id-3', type: 'file' })
  ),
  p(t('See '), leaf('mediaInline', { alt: 'notes.txt', id: 'media-id-4' })),
  node('panel', { panelType: 'info' }, p(t('Inside a panel'))),
  node(
    'expand',
    { title: 'Acceptance criteria' },
    node('nestedExpand', { title: 'Edge cases' }, p(t('Hidden detail')))
  ),
  node('expand', { title: '  ' }, p(t('Untitled detail'))),
  { type: 'placeholder', text: 'Type here' },
  leaf('extension', { extensionKey: 'macro' }),
  42,
  'stray'
);

const markdown = [
  '## Connection pooling',
  'Callers must not close the `Pool`, nor call ``end`now``; see [the `acquire()` docs](https://docs.example.com/pool).\n' +
    '@Sam Rivera 👍 :wave: <https://tracker.example.com/browse/HAY-9> [In review] by 2026-01-01',
  '- Open one pool per process\n  - Reuse it from every caller\n  - Close it at shutdown\n- Log each acquire',
  '9. Start the service\n   1. Build\n   2. Boot\n10. Run the smoke test\n    Expect no leaks',
  '- [x] Write the migration\n- [ ] Remove the old pool\n      - [ ] Delete its tests',
  [
    '| Case | Expected |  |',
    '| --- | --- | --- |',
    '| Two callers | 1. One pool<br>2. Shared<br>- nested |  |',
    '| Both pass \\| none leak |  | merged |',
    '| Code | `let a = 1;`<br>``let b = `x`;``<br>line one<br>line two |  |',
    '| Extra |  | third |'
  ].join('\n'),
  '|  |  |\n| --- | --- |\n| Retry | 3 |',
  "````ts\nconst fence = '```';\n````",
  '> Quoted line\n>\n> Second',
  '---',
  '<https://wiki.example.com/pooling>',
  '[image: pool.png] Pool diagram',
  '[attachment] [attachment: trace.log]',
  'See [attachment: notes.txt]',
  'Inside a panel',
  'Acceptance criteria',
  'Edge cases',
  'Hidden detail',
  'Untitled detail',
  'Type here'
].join('\n\n');

describe('adfToMarkdown', () => {
  it('renders every node kind, keeping only code and link marks and no ids', () => {
    expect(adfToMarkdown(doc)).toBe(markdown);
  });

  it.each([
    ['null', null],
    ['a string', 'plain text'],
    ['a number', 42],
    ['an array', [p(t('not a doc'))]],
    ['an object without a type', { content: [p(t('x'))] }],
    ['a doc without content', { type: 'doc' }],
    ['an empty doc', node('doc', { version: 1 })],
    [
      'a doc of empty blocks',
      node('doc', {}, p(), node('heading', { level: 1 }), node('bulletList'))
    ]
  ])('renders %s as nothing', (_name, input) => {
    expect(adfToMarkdown(input)).toBe('');
  });
});
